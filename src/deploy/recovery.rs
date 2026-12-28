mod merge;

use crate::{
    State,
    catalog::{Labels, renamed},
    deploy::{
        Assignment, Ids, Operation, Owned, Plan, directory, files, hash, matches_receipt,
        renamed_keys,
        replaced::{Original, Replaced},
    },
    inventory::links,
    library::{persist, suggest::Suited},
};
use anyhow::{Context, Result, ensure};
use rustix::fs::{RenameFlags, fsync, renameat_with};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    path::{Path, PathBuf},
};

/// How many changes History lists and can undo, one after another.
const KEPT: usize = 100;

#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    device: u64,
    inode: u64,
    content: Owned,
}

impl Entry {
    fn read(path: &Path, content: Owned) -> Result<Self> {
        let info = fs::symlink_metadata(path)?;
        ensure!(
            matches_receipt(path, &content),
            "Changed before staging: {}",
            path.display()
        );
        Ok(Self {
            device: info.dev(),
            inode: info.ino(),
            content,
        })
    }
    fn matches(expected: Option<&Self>, path: &Path) -> bool {
        match fs::symlink_metadata(path) {
            Ok(info) => expected.is_some_and(|e| {
                info.dev() == e.device && info.ino() == e.inode && matches_receipt(path, &e.content)
            }),
            Err(err) => expected.is_none() && err.kind() == std::io::ErrorKind::NotFound,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Step {
    live: PathBuf,
    /// The link that led to `live`, which is how the rest of RigRune knows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    link: Option<PathBuf>,
    slot: PathBuf,
    before: Option<Entry>,
    after: Option<Entry>,
}
impl Step {
    fn name(&self) -> &PathBuf {
        self.link.as_ref().unwrap_or(&self.live)
    }
    /// Whether the link still leads to the file this step changed. The link is
    /// the file itself or a folder above it.
    fn leads(&self) -> bool {
        self.link.as_ref().is_none_or(|link| {
            let above = |link: &Path| {
                let folder = links::resolve(link.parent()?).ok()?;
                Some(folder.join(link.file_name()?))
            };
            links::resolve(link).is_ok_and(|real| real == self.live)
                || above(link).as_ref() == Some(&self.live)
        })
    }
    fn at(&self, after: bool) -> bool {
        let (live, slot) = if after {
            (&self.after, &self.before)
        } else {
            (&self.before, &self.after)
        };
        Entry::matches(live.as_ref(), &self.live) && Entry::matches(slot.as_ref(), &self.slot)
    }
    /// What this step wrote, for when something else writes there too.
    fn written(&self) -> PathBuf {
        self.slot.with_extension("after")
    }
    /// The step that takes only this change back, if the file has others by now.
    fn rebase(&self) -> Option<Self> {
        let intact = |entry: &Entry, path: &Path| matches_receipt(path, &entry.content);
        let Some(
            after @ Entry {
                content: Owned::Document(_),
                ..
            },
        ) = &self.after
        else {
            return None;
        };
        let written = self.written();
        let read = |path: &Path| crate::inventory::read_text(path).ok();
        let before = match &self.before {
            Some(before) => intact(before, &self.slot).then(|| read(&self.slot))??,
            None => String::new(),
        };
        let after = intact(after, &written).then(|| read(&written))??;
        let now = read(&self.live)?;
        let text = merge::undo(&self.live, &before, &after, &now)?;
        let slot = self.slot.with_extension("undo");
        fs::remove_file(&slot).ok();
        // A file that only existed for this change goes away.
        let empty = self.before.is_none() && merge::empty(&self.live, &text);
        let before = match empty {
            true => None,
            false => {
                let file = write_private(&slot, text.as_bytes()).ok()?;
                let mode = fs::metadata(&self.live).ok()?.permissions();
                file.set_permissions(mode).ok()?;
                file.sync_all().ok()?;
                Some(Entry::read(&slot, Owned::Document(hash(&text))).ok()?)
            }
        };
        Some(Self {
            live: self.live.clone(),
            link: self.link.clone(),
            slot,
            before,
            after: Some(Entry::read(&self.live, Owned::Document(hash(&now))).ok()?),
        })
    }
    fn transition(&self, forward: bool) -> Result<()> {
        let live = directory(self.live.parent().context("Invalid live destination")?)?;
        let slot = directory(self.slot.parent().context("Invalid backup path")?)?;
        let filename = self.live.file_name().context("Missing file name")?;
        let backup = self.slot.file_name().context("Missing backup name")?;
        ensure!(
            self.at(!forward),
            "Conflicting edit at {}",
            self.live.display()
        );
        let flags = if self.before.is_some() && self.after.is_some() {
            RenameFlags::EXCHANGE
        } else {
            RenameFlags::NOREPLACE
        };
        if forward == self.after.is_some() {
            renameat_with(&slot, backup, &live, filename, flags)?;
        } else {
            renameat_with(&live, filename, &slot, backup, flags)?;
        }
        fsync(&live)?;
        fsync(&slot)?;
        ensure!(
            self.at(forward),
            "Verification failed for {}",
            self.live.display()
        );
        Ok(())
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Record {
    id: String,
    title: String,
    steps: Vec<Step>,
    assignments: Vec<Assignment>,
    owned: BTreeMap<PathBuf, Owned>,
    managed: BTreeMap<PathBuf, PathBuf>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    deleted: BTreeMap<String, Labels>,
    /// Labels before and after a resource took over a replaced copy's labels.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    relabeled: BTreeMap<String, (Option<Labels>, Labels)>,
    /// Collections made for them.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    grouped: BTreeSet<String>,
    /// What projects had through suggestions before.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    suited: BTreeMap<PathBuf, Option<Suited>>,
    #[serde(default)]
    sharing: Option<crate::mcp::shared::Registry>,
    #[serde(default, skip_serializing_if = "Replaced::is_empty")]
    replaced: Replaced,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Journal {
    pending: Option<Record>,
    past: Vec<Record>,
    events: Vec<Value>,
}

impl Journal {
    /// Shared server configs that History can still restore.
    pub fn digests(&self) -> std::collections::BTreeSet<String> {
        self.pending
            .iter()
            .chain(&self.past)
            .filter_map(|r| r.sharing.as_ref())
            .flat_map(|r| r.values().map(|s| s.digest.clone()))
            .filter(|d| !d.is_empty())
            .collect()
    }
    /// What was at `path` when RigRune last started to manage it. Libraries
    /// from before 0.1.0-beta.1 kept no other record of it.
    pub(super) fn original(&self, path: &Path) -> Option<Original> {
        let step = self
            .past
            .iter()
            .rev()
            .filter(|record| !record.owned.contains_key(path))
            .flat_map(|record| &record.steps)
            .find(|step| step.name() == path && step.after.is_some())?;
        let content = step.before.as_ref()?.content.clone();
        // An adopted skill moved into the library instead.
        (!matches!(content, Owned::Folder(_))).then(|| Original {
            backup: Some(step.slot.clone()),
            content,
        })
    }
    /// Restoring an earlier operation finds the collection by its new name.
    pub fn rename(&mut self, from: &str, to: &str) {
        for record in self.pending.iter_mut().chain(&mut self.past) {
            for assignment in &mut record.assignments {
                let group = &mut assignment.target.group;
                *group = renamed(group, from, to);
            }
            let relabeled = record.relabeled.values_mut();
            for labels in record.deleted.values_mut().chain(
                relabeled.flat_map(|(before, after)| before.as_mut().into_iter().chain([after])),
            ) {
                labels.rename(from, to);
            }
            let grouped = record.grouped.iter();
            record.grouped = grouped.map(|g| renamed(g, from, to)).collect();
            for suited in record.suited.values_mut().flatten() {
                suited.group = renamed(&suited.group, from, to);
            }
        }
    }
    /// Restoring an earlier operation finds resources under their new IDs.
    pub fn rekey(&mut self, ids: &Ids) {
        for record in self.pending.iter_mut().chain(&mut self.past) {
            for assignment in &mut record.assignments {
                assignment.rekey(ids);
            }
            for receipt in record.owned.values_mut() {
                receipt.rekey(ids);
            }
            if let Some(sharing) = &mut record.sharing {
                crate::mcp::shared::rekey(sharing, ids);
            }
            renamed_keys(&mut record.deleted, ids);
            renamed_keys(&mut record.relabeled, ids);
            for suited in record.suited.values_mut().flatten() {
                renamed_keys(&mut suited.items, ids);
            }
        }
    }
    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }
    pub fn summary(&self) -> Value {
        let last = self.pending.as_ref().or_else(|| self.past.last());
        json!({"pending":self.pending(),"events":self.events,
            "restore":last.map(|r|json!({"id":r.id,"title":r.title,"paths":r.steps.iter().map(Step::name).collect::<Vec<_>>() }))})
    }
    pub fn outcome(&self, id: &str) -> Value {
        if self.pending.as_ref().is_some_and(|r| r.id == id) {
            return json!({"id":id,"status":"Interrupted"});
        }
        if let Some(event) = self.events.iter().find(|e| e["id"] == id) {
            return event.clone();
        }
        if self.past.iter().any(|r| r.id == id) {
            return json!({"id":id,"status":"Applied"});
        }
        json!({"id":id,"status":"Unknown"})
    }
    fn log(&mut self, id: &str, title: &str, status: &str) {
        let time = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        self.events.insert(
            0,
            json!({"id":id,"title":title,"status":status,"time":time}),
        );
        self.events.truncate(KEPT);
    }
}

pub fn restore(path: &Path, state: &mut State, id: &str) -> Result<()> {
    let journal = &mut state.journal;
    let interrupted = journal.pending.is_some();
    let mut record = journal
        .pending
        .as_ref()
        .or_else(|| journal.past.last())
        .context("Nothing to restore")?
        .clone();
    ensure!(
        id == record.id,
        "History changed. Refresh before restoring."
    );
    for s in &mut record.steps {
        if !interrupted
            && !s.at(true)
            && let Some(step) = s.rebase()
        {
            *s = step;
        }
        ensure!(
            s.leads(),
            "Restore blocked. {} leads to another file now",
            s.name().display()
        );
        ensure!(
            s.at(true) || (interrupted && s.at(false)),
            "Restore blocked. What this changed in {} is different by now",
            s.live.display()
        );
    }
    if !interrupted {
        journal.past.pop();
        journal.pending = Some(record.clone());
        persist(path, state)?;
    }
    for s in record.steps.iter().rev() {
        if !s.at(false) {
            s.transition(false)?
        }
    }
    for assignment in &record.assignments {
        state.catalog.groups.insert(assignment.target.group.clone());
        if let Some(project) = &assignment.target.project {
            state.catalog.projects.insert(project.clone());
        }
    }
    for (id, labels) in record.deleted {
        for group in &labels.groups {
            state.catalog.add_group(group);
        }
        state.catalog.labels.entry(id).or_insert(labels);
    }
    for (id, (before, after)) in record.relabeled {
        // Keep edits made since.
        if state.catalog.labels.get(&id) == Some(&after) {
            match before {
                Some(labels) => state.catalog.labels.insert(id, labels),
                None => state.catalog.labels.remove(&id),
            };
        }
    }
    // A folder goes after what was in it. One with other collections stays.
    for group in record.grouped.iter().rev() {
        let inside = format!("{group}/");
        let groups = &mut state.catalog.groups;
        if !groups.iter().any(|name| name.starts_with(&inside))
            && state.catalog.members(group).next().is_none()
        {
            state.catalog.groups.remove(group);
        }
    }
    for (folder, suited) in record.suited {
        match suited {
            Some(suited) => state.suited.insert(folder, suited),
            None => state.suited.remove(&folder),
        };
    }
    state.assignments = record.assignments;
    state.owned = record.owned;
    state.managed = record.managed;
    let made = std::mem::replace(&mut state.replaced, record.replaced);
    state.replaced.reuse(&made);
    if let Some(previous) = record.sharing {
        state.sharing = previous;
    }
    state.journal.pending = None;
    state.journal.log(&record.id, &record.title, "Restored");
    state.replaced.tidy();
    persist(path, state)
}

fn body_digest(path: &Path) -> Result<Option<Owned>> {
    if !path.try_exists()? {
        return Ok(None);
    }
    Ok(Some(Owned::Document(hash(crate::inventory::read_bytes(
        path,
    )?))))
}

fn write_private(path: &Path, bytes: &[u8]) -> Result<fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(file)
}

pub fn apply(
    path: &Path,
    state: &mut State,
    plan: Plan,
    review: &str,
    title: String,
) -> Result<()> {
    ensure!(plan.blocked.is_empty(), "Resolve blocked changes first");
    ensure!(review == plan.review, "Stale review. Preview again.");
    let root = path.parent().context("Library path missing")?;
    let backups = root.join("backups");
    directory(&backups)?;
    let area = tempfile::Builder::new()
        .prefix("run-")
        .tempdir_in(&backups)?;
    let mut record = Record {
        id: review.into(),
        title,
        steps: vec![],
        assignments: state.assignments.clone(),
        owned: state.owned.clone(),
        managed: state.managed.clone(),
        deleted: plan
            .deleted
            .iter()
            .filter_map(|id| {
                state
                    .catalog
                    .labels
                    .get(id)
                    .map(|l| (id.clone(), l.clone()))
            })
            .collect(),
        relabeled: BTreeMap::new(),
        grouped: plan.grouped,
        suited: plan.suited,
        sharing: plan.sharing.as_ref().map(|_| state.sharing.clone()),
        replaced: state.replaced.clone(),
    };
    let mut labels = state.catalog.labels.clone();
    for (old, new) in &plan.merged {
        let Some(from) = labels.remove(old) else {
            continue;
        };
        record.deleted.insert(old.clone(), from.clone());
        let into = labels.entry(new.clone()).or_default();
        into.groups.extend(from.groups);
        into.tags.extend(from.tags);
        into.favorite |= from.favorite;
        into.icon = into.icon.take().or(from.icon);
        into.icon_color = into.icon_color.take().or(from.icon_color);
    }
    for new in plan.merged.values() {
        let before = state.catalog.labels.get(new).cloned();
        if let Some(after) = labels.get(new)
            && before.as_ref() != Some(after)
        {
            record
                .relabeled
                .insert(new.clone(), (before, after.clone()));
        }
    }
    for (id, before) in plan.relabeled {
        if let Some(after) = labels.get(&id) {
            record.relabeled.insert(id, (before, after.clone()));
        }
    }
    let mut owned = state.owned.clone();
    let mut managed = state.managed.clone();
    let mut replaced = state.replaced.clone();
    // Skills this plan moves away. Nothing can link to them there again.
    let mut shelved = BTreeSet::new();
    for (index, op) in plan.operations.into_iter().enumerate() {
        let mut slot = area.path().join(index.to_string());
        let (taken, op) = match op {
            Operation::Replace(before, next) => (Some(before), *next),
            op => (None, op),
        };
        let (original, op) = match op {
            Operation::Rebase(text, next) => {
                let file = area.path().join(format!("{index}.original"));
                write_private(&file, text.as_bytes())?;
                (Some((file, hash(&text))), *next)
            }
            op => (None, op),
        };
        let (live, before, after) = match op {
            Operation::Replace(..) | Operation::Rebase(..) => {
                anyhow::bail!("Invalid replacement")
            }
            Operation::Remember(path, value) => {
                let current = match &value {
                    // Servers someone else changed stay as they are.
                    Owned::Patch { digest, .. } => {
                        crate::inventory::read_settings(&path).is_ok_and(|s| hash(s) == *digest)
                    }
                    value => matches_receipt(&path, value),
                };
                ensure!(current, "Changed since review: {}", path.display());
                if !owned.contains_key(&path)
                    && matches!(value, Owned::Copy { .. } | Owned::Document(_))
                {
                    let content = value.clone();
                    let original = Original {
                        backup: None,
                        content,
                    };
                    replaced.files.insert(path.clone(), original);
                }
                replaced.settle(&path, Some(&value));
                owned.insert(path, value);
                continue;
            }
            Operation::Forget(path) => {
                owned.remove(&path);
                replaced.files.remove(&path);
                replaced.settle(&path, None);
                continue;
            }
            Operation::Copy {
                path: live,
                source,
                digest,
                skill,
            } => {
                files::stage_copy(&source, &slot, skill, &digest)?;
                let receipt = Owned::Copy { digest, skill };
                // One that was deleted by hand leaves nothing to put back.
                let before = owned
                    .insert(live.clone(), receipt.clone())
                    .filter(|_| fs::symlink_metadata(&live).is_ok());
                (live, before, Some(receipt))
            }
            Operation::Link(live, source) => {
                symlink(&source, &slot)?;
                let receipt = Owned::Link(source);
                owned.insert(live.clone(), receipt.clone());
                (live, None, Some(receipt))
            }
            Operation::Write {
                path: live,
                expected,
                body,
                after,
            } => {
                if let Some(text) = body {
                    let file = write_private(&slot, text.as_bytes())?;
                    if expected.is_some() {
                        let real = plan.links.get(&live).unwrap_or(&live);
                        crate::mcp::writable(real)?;
                        file.set_permissions(fs::metadata(real)?.permissions())?;
                    } else if crate::package::executable(&live.to_string_lossy(), text.as_bytes()) {
                        // Instructions may run a skill's scripts directly.
                        file.set_permissions(fs::Permissions::from_mode(0o755))?;
                    }
                    file.sync_all()?;
                }
                if let (Some(names), Some(digest)) = (plan.taken.get(&live), &expected) {
                    let backup = (slot.clone(), digest.clone());
                    replaced.take(&live, names, state.owned.get(&live), &backup);
                }
                replaced.settle(&live, after.as_ref());
                let before = expected.map(Owned::Document);
                if let Some(mut value) = after {
                    if let Owned::Native { baseline, .. } = &mut value
                        && baseline.is_none()
                        && let Some(Owned::Document(digest)) = &before
                    {
                        *baseline = Some(original.unwrap_or((slot.clone(), digest.clone())))
                    }
                    owned.insert(live.clone(), value);
                } else {
                    owned.remove(&live);
                }
                let staged = body_digest(&slot)?;
                (live, before, staged)
            }
            Operation::Put {
                path: live,
                expected,
                body,
            } => {
                if let Some(bytes) = body {
                    let mode = if expected.is_some() {
                        crate::mcp::own_file(&live)?;
                        fs::metadata(&live)?.permissions()
                    } else if crate::package::executable(&live.to_string_lossy(), &bytes) {
                        fs::Permissions::from_mode(0o755)
                    } else {
                        fs::Permissions::from_mode(0o600)
                    };
                    let file = write_private(&slot, &bytes)?;
                    file.set_permissions(mode)?;
                    file.sync_all()?;
                }
                let staged = body_digest(&slot)?;
                (live, expected.map(Owned::Document), staged)
            }
            Operation::ArchiveSkill(live, digest) => {
                managed.retain(|_, at| *at != live);
                let before = Owned::Copy {
                    digest,
                    skill: true,
                };
                (live, Some(before), None)
            }
            Operation::Shelve {
                path: live,
                shelf,
                digest,
            } => {
                directory(shelf.parent().context("Invalid library path")?)?;
                ensure!(
                    fs::symlink_metadata(&shelf).is_err(),
                    "Library name conflict"
                );
                slot = shelf;
                managed.insert(live.clone(), slot.clone());
                shelved.insert(live.clone());
                let before = Owned::Copy {
                    digest,
                    skill: true,
                };
                (live, Some(before), None)
            }
            Operation::Unlink(live, source) => (live, Some(Owned::Link(source)), None),
            Operation::Remove(live) => {
                let before = owned.remove(&live).context("Ownership missing")?;
                replaced.files.remove(&live);
                (live, Some(before), None)
            }
            Operation::PutBack(live) => {
                let before = owned.remove(&live).context("Ownership missing")?;
                let original = replaced.files.remove(&live);
                let original = original.or_else(|| state.journal.original(&live));
                let Some(Original {
                    backup: Some(backup),
                    content,
                }) = original
                else {
                    anyhow::bail!("Nothing to put back at {}", live.display())
                };
                // The backup stays, since History may still need it.
                match &content {
                    Owned::Link(source) => symlink(source, &slot)?,
                    Owned::Copy {
                        digest,
                        skill: true,
                    } => files::stage_copy(&backup, &slot, true, digest)?,
                    _ => {
                        fs::copy(&backup, &slot)?;
                        fs::File::open(&slot)?.sync_all()?;
                    }
                }
                (live, Some(before), Some(content))
            }
            Operation::Adopt(live, digest) => {
                let name = live.file_name().context("Missing skill name")?;
                let shelf = root
                    .join("skills")
                    .join(hash(live.as_os_str().as_encoded_bytes()))
                    .join(area.path().file_name().unwrap());
                directory(&shelf)?;
                slot = shelf.join(name);
                ensure!(
                    fs::symlink_metadata(&slot).is_err(),
                    "Library name conflict"
                );
                symlink(&slot, &slot)?;
                let receipt = Owned::Link(slot.clone());
                managed.insert(live.clone(), slot.clone());
                owned.insert(live.clone(), receipt.clone());
                (live, Some(Owned::Folder(digest)), Some(receipt))
            }
        };
        // Remember what was there, unless RigRune had put it there.
        if let Some(content) = taken.as_ref().or(before.as_ref())
            && !matches!(content, Owned::Link(to) if shelved.contains(&links::leads_to(&live, to)))
            && match replaced.files.get(&live) {
                Some(original) => original.backup.is_none(),
                None => taken.is_some() && !state.owned.contains_key(&live),
            }
        {
            let original = Original {
                backup: Some(slot.clone()),
                content: content.clone(),
            };
            replaced.files.insert(live.clone(), original);
        }
        replaced.make_way(&live);
        // The review named this file. The link itself stays as it is.
        let (live, link) = match plan.links.get(&live) {
            Some(real) => (real.clone(), Some(live)),
            None => (live, None),
        };
        let parent = live.parent().context("Invalid destination")?;
        let parent_dir = fs::File::from(directory(parent)?);
        ensure!(
            parent_dir.metadata()?.dev() == fs::metadata(&backups)?.dev(),
            "Target and library must share a filesystem for atomic recovery"
        );
        let before = taken
            .or(before)
            .map(|value| Entry::read(&live, value))
            .transpose()?;
        let after = after.map(|value| Entry::read(&slot, value)).transpose()?;
        let step = Step {
            live,
            link,
            slot,
            before,
            after,
        };
        ensure!(
            step.leads() && step.at(false),
            "Destination changed since review"
        );
        if let Some(Entry {
            content: Owned::Document(_),
            ..
        }) = &step.after
            && merge::possible(&step.live)
        {
            fs::copy(&step.slot, step.written())?;
        }
        fsync(directory(step.slot.parent().unwrap())?)?;
        record.steps.push(step);
    }
    let _ = area.keep();
    state.journal.pending = Some(record.clone());
    persist(path, state)?;
    for step in &record.steps {
        step.transition(true).with_context(|| {
            format!(
                "Stopped at {}. Open History and restore before retrying",
                step.live.display()
            )
        })?;
    }
    state.owned = owned;
    state.managed = managed;
    for (harness, made) in plan.restricted {
        match made {
            Some(made) => _ = replaced.restricted.insert(harness, made),
            None => _ = replaced.restricted.remove(&harness),
        }
    }
    state.replaced = replaced;
    state.catalog.labels = labels;
    for id in plan.deleted {
        state.catalog.labels.remove(&id);
    }
    state.assignments = plan.next;
    if let Some(sharing) = plan.sharing {
        state.sharing = sharing;
    }
    state.journal.pending = None;
    state.journal.log(&record.id, &record.title, "Applied");
    state.replaced.tidy();
    let past = &mut state.journal.past;
    past.push(record);
    // Each one holds every deployment as it was, and every request reads them.
    past.drain(..past.len().saturating_sub(KEPT));
    persist(path, state)
}
