//! Settle what happens to files, skills and servers that sit at a destination
//! before RigRune deploys there. Identical copies are taken over. Anything
//! else waits for a choice, because overwriting someone's edits is the worst
//! thing a deployment could do. A replaced copy moves into the journal, so
//! History can put it back.
use super::{
    Owned, Planner, Target,
    difference::{self, Difference},
    files::{MAX_BYTES, MAX_FILES},
    files::{matches_receipt, skill_fingerprint},
    hash,
};
use crate::inventory::{Resource, read_text};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

/// A reviewed answer for one resource whose place is taken.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Existing {
    Keep,
    Replace,
}

/// Answers by conflict key.
pub type Choices = BTreeMap<String, Existing>;

/// Something different is already where a resource should go.
#[derive(Clone, Serialize)]
pub struct Conflict {
    pub target: Target,
    /// Names this conflict in the answers. A resource can meet both a file
    /// already there and a namesake, and each needs its own answer.
    pub key: String,
    pub id: String,
    pub name: String,
    pub kind: &'static str,
    pub path: PathBuf,
    /// The resource already there, when the library lists it.
    pub existing: Option<String>,
    /// `existing` isn't there yet. The same collection would put it there.
    pub both: bool,
    /// Why it can only be kept.
    pub locked: Option<String>,
    /// The matching line in the plan's blocked list.
    pub message: String,
    /// What a replacement would change.
    pub files: Vec<Difference>,
}

/// Relative paths, contents and the executable bit. Other permissions differ
/// between copies made with another umask and don't change a skill.
pub(super) fn skill_files(root: &Path) -> Result<BTreeMap<PathBuf, (bool, String)>> {
    let mut files = BTreeMap::new();
    let mut pending = vec![root.to_owned()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let (path, kind) = (entry.path(), entry.file_type()?);
            if kind.is_dir() {
                pending.push(path);
                continue;
            }
            ensure!(
                kind.is_file() && files.len() < MAX_FILES,
                "Review linked or special files"
            );
            let meta = entry.metadata()?;
            ensure!(meta.len() <= MAX_BYTES as u64, "File exceeds 256 MB");
            files.insert(
                path.strip_prefix(root)?.to_owned(),
                (
                    meta.permissions().mode() & 0o111 != 0,
                    hash(fs::read(&path)?),
                ),
            );
        }
    }
    Ok(files)
}

/// One value per distinct content, so equal copies share it.
pub fn content_key(item: &Resource) -> Result<String> {
    if let Some(server) = &item.server {
        return Ok(hash(server_key(item, server).to_string()));
    }
    // It can be one of many in its file, and its scripts are in a folder beside it.
    if let Some(hook) = &item.hook {
        let own = (hook.bindings.iter()).any(|b| b.command.contains(crate::hooks::PLUGIN_ROOT));
        let scripts = own.then(|| skill_files(&item.path.with_extension("")).or(Err(&item.path)));
        return Ok(hash(format!("{:?}{scripts:?}", hook.bindings)));
    }
    Ok(hash(serde_json::to_vec(&if item.kind == "Skill" {
        skill_files(&item.path)?
    } else {
        BTreeMap::from([(PathBuf::new(), (false, hash(read_text(&item.path)?)))])
    })?))
}

fn rival_key(item: &Resource, rival: &Resource) -> String {
    format!("{} instead of {}", item.id, rival.id)
}

fn also_there(path: &Path) -> String {
    format!(
        "the collection also includes the one in {}, which stays",
        path.display()
    )
}

/// What a server entry starts or connects to, without the settings only its
/// harness reads.
fn server_key(item: &Resource, server: &serde_json::Value) -> serde_json::Value {
    crate::mcp::canonical(item)
        .or_else(|_| crate::mcp::launch(server).map(|(config, _)| config))
        .unwrap_or_else(|_| server.clone())
}

impl Planner<'_> {
    /// Why this harness can't take a kind of resource here.
    pub(super) fn no_place(&self, kind: &str) -> String {
        let kind = kind.to_lowercase();
        let plural = if kind.ends_with('s') { "" } else { "s" };
        let scope = if self.project {
            "in projects"
        } else {
            "at Home"
        };
        format!("{} keeps no {kind}{plural} {scope}", self.harness)
    }

    /// Leave one resource out of this destination and say why. The rest of
    /// the collection still deploys.
    pub(super) fn leave_out(
        &mut self,
        item: &Resource,
        reason: &str,
        exclusions: &mut BTreeSet<String>,
    ) -> Option<PathBuf> {
        if self.active.contains(&item.id) {
            // Skipping a deployed resource would uninstall it.
            self.plan.blocked.push(format!("{} · {reason}", item.name));
        } else {
            exclusions.insert(item.id.clone());
            self.plan
                .changes
                .push(format!("Left out · {} · {reason}", item.name));
        }
        None
    }

    /// Whether another deployment reads this resource where it is now.
    fn in_use(&self, id: &str) -> bool {
        self.state
            .assignments
            .iter()
            .chain(self.others)
            .any(|a| a.claims.values().any(|ids| ids.contains(id)))
            || self.state.sharing.contains_key(id)
            || self
                .state
                .sharing
                .values()
                .any(|s| s.members.contains_key(id))
    }

    fn conflict(
        &mut self,
        item: &Resource,
        path: &Path,
        existing: Option<&Resource>,
        locked: Option<String>,
        both: bool,
        files: Vec<Difference>,
    ) {
        let message = if both {
            format!(
                "Two versions of {} would go to {}. Choose one.",
                item.name,
                path.display()
            )
        } else {
            format!(
                "A different {} is already in {}. Keep it or replace it.",
                item.name,
                path.display()
            )
        };
        self.plan.blocked.push(message.clone());
        self.plan.conflicts.push(Conflict {
            target: self.target.clone(),
            key: match existing.filter(|_| both) {
                Some(rival) => rival_key(item, rival),
                None => item.id.clone(),
            },
            id: item.id.clone(),
            name: item.name.clone(),
            kind: item.kind,
            path: path.to_owned(),
            existing: existing.map(|i| i.id.clone()),
            both,
            locked,
            message,
            files,
        });
    }

    /// The files a replacement at `path` would change. An unreadable side
    /// has nothing to compare.
    fn replacement(&self, item: &Resource, path: &Path) -> Vec<Difference> {
        let Ok(real) = path.canonicalize() else {
            return vec![];
        };
        if item.kind == "Skill" {
            return difference::skills(&real, &item.path).unwrap_or_default();
        }
        let after = match self.translations.get(path) {
            Some((_, translation)) => Ok(translation.body.clone()),
            None => read_text(&item.path),
        };
        match (read_text(&real), after) {
            (Ok(before), Ok(after)) => difference::texts(before, after),
            _ => vec![],
        }
    }

    /// Leave out a second copy, which takes nothing away from anyone.
    fn redundant(&mut self, item: &Resource, line: String, exclusions: &mut BTreeSet<String>) {
        if self.active.contains(&item.id) {
            self.leave_out(
                item,
                "the same as another copy in this collection",
                exclusions,
            );
        } else {
            exclusions.insert(item.id.clone());
            self.plan.changes.push(line);
        }
    }

    fn keep(&mut self, item: &Resource, path: &Path, exclusions: &mut BTreeSet<String>) {
        exclusions.insert(item.id.clone());
        // Giving up something deployed here is reported with its file.
        if !self.active.contains(&item.id) {
            self.plan
                .changes
                .push(format!("Keep existing · {}", path.display()));
        }
    }

    /// Whether this resource takes `path` over from `rival`, a resource of
    /// the same collection that goes to the same place.
    pub(super) fn settle_rival(
        &mut self,
        item: &Resource,
        rival: &Resource,
        path: &Path,
        exclusions: &mut BTreeSet<String>,
    ) -> bool {
        let same = content_key(rival).is_ok_and(|key| content_key(item).is_ok_and(|k| k == key));
        let use_other = format!("this uses the one from {}", rival.path.display());
        if same {
            let line = format!(
                "Same copy · {} from {} matches the one from {}, so one is enough",
                item.name,
                item.path.display(),
                rival.path.display()
            );
            self.redundant(item, line, exclusions);
            return false;
        }
        match self.choices.get(&rival_key(item, rival)) {
            Some(Existing::Replace) => {
                exclusions.insert(rival.id.clone());
                self.plan.changes.push(format!(
                    "Left out · {} from {} · this uses the one from {}",
                    rival.name,
                    rival.path.display(),
                    item.path.display()
                ));
                self.replacing.remove(path);
                self.plan.merged.retain(|_, new| new != &rival.id);
                true
            }
            Some(Existing::Keep) => {
                exclusions.insert(item.id.clone());
                self.plan.changes.push(format!(
                    "Left out · {} from {} · {use_other}",
                    item.name,
                    item.path.display()
                ));
                false
            }
            None => {
                let files = difference::resources(rival, item).unwrap_or_default();
                self.conflict(item, path, Some(rival), None, true, files);
                false
            }
        }
    }

    /// Whether to claim `path` for this file or skill.
    pub(super) fn settle(
        &mut self,
        item: &Resource,
        path: &Path,
        exclusions: &mut BTreeSet<String>,
    ) -> Result<bool> {
        let parent = path.parent().context("Invalid destination")?;
        let receipt = self.state.owned.get(path);
        let receipt = receipt.or_else(|| self.moved_along(path));
        if path == item.path
            || match receipt {
                // Anything else was edited or replaced since it was deployed.
                Some(receipt) => matches_receipt(path, receipt),
                None => item.links.iter().any(|link| link == path),
            }
            // A folder that can't be used is refused later, with the reason.
            || parent.canonicalize().ok().as_deref() != Some(parent)
        {
            return Ok(true);
        }
        let Ok(meta) = fs::symlink_metadata(path) else {
            return Ok(true);
        };
        let linked = meta.is_symlink();
        let inventory = self.inventory;
        let there = inventory.items.iter().find(|i| {
            if linked {
                i.links.iter().any(|link| link == path)
            } else {
                i.path == path && i.server.is_none() && i.hook.is_none()
            }
        });
        if let Some(there) = there
            && !linked
            && self.members.contains(&there.id)
        {
            let same = content_key(there).is_ok_and(|k| content_key(item).is_ok_and(|i| i == k));
            if same {
                let line = format!(
                    "Already there · {} is the same in {}",
                    item.name,
                    path.display()
                );
                self.redundant(item, line, exclusions);
            } else {
                self.leave_out(item, &also_there(path), exclusions);
            }
            return Ok(false);
        }
        let current = if linked {
            fs::read_link(path).map(Owned::Link).map_err(Into::into)
        } else if item.kind == "Skill" {
            skill_fingerprint(path).map(|digest| Owned::Copy {
                digest,
                skill: true,
            })
        } else {
            read_text(path).map(|text| Owned::Document(hash(text)))
        };
        let same = if let Some((_, translation)) = self.translations.get(path) {
            read_text(path).is_ok_and(|text| text == translation.body)
        } else if item.kind == "Skill" {
            path.canonicalize()
                .map_err(Into::into)
                .and_then(|real| skill_files(&real))
                .is_ok_and(|files| skill_files(&item.path).is_ok_and(|own| own == files))
        } else {
            read_text(path)
                .is_ok_and(|text| read_text(&item.path).is_ok_and(|source| source == text))
        };
        let locked = match &current {
            Err(e) => Some(format!("RigRune can't back it up: {e}")),
            // Replacing a link leaves the resource it points to alone.
            Ok(_) if !linked && there.is_some_and(|i| self.in_use(&i.id)) => {
                Some("Another deployment uses it as its source.".to_owned())
            }
            Ok(_) if item.path.starts_with(path) => {
                Some("The version being deployed is inside it.".to_owned())
            }
            Ok(_) => None,
        };
        let choice = self.choices.get(&item.id).copied();
        let current = match (current, locked) {
            (Ok(current), None) if same || choice == Some(Existing::Replace) => current,
            (_, locked) => {
                if same {
                    exclusions.insert(item.id.clone());
                    self.plan.changes.push(format!(
                        "Already there · {} is identical and stays in place",
                        path.display()
                    ));
                } else if choice == Some(Existing::Keep) {
                    self.keep(item, path, exclusions);
                } else {
                    let files = self.replacement(item, path);
                    self.conflict(item, path, there, locked, false, files);
                }
                return Ok(false);
            }
        };
        if !linked && let Some(old) = there {
            self.plan.merged.insert(old.id.clone(), item.id.clone());
        }
        self.fingerprint.push(hash(serde_json::to_vec(&current)?));
        self.replacing.insert(path.to_owned(), (current, same));
        Ok(true)
    }

    /// Whether to add this server to `document`.
    pub(super) fn settle_server(
        &mut self,
        item: &Resource,
        server: &serde_json::Value,
        document: &Path,
        exclusions: &mut BTreeSet<String>,
    ) -> bool {
        let inventory = self.inventory;
        let Some(there) = inventory.items.iter().find(|i| {
            i.kind == "MCP" && i.path == document && i.name == item.name && i.id != item.id
        }) else {
            return true;
        };
        // RigRune put it there for a deployment that the same review removes.
        let ours = |id: &String| {
            id.rsplit_once('#')
                .is_some_and(|(_, name)| name == item.name)
        };
        if matches!(self.state.owned.get(document), Some(Owned::Patch { entries, .. }) if entries.keys().any(ours))
            && !self.others.iter().any(|a| {
                let claimed = a.claims.get(document).into_iter().flatten();
                a.target != self.target && claimed.into_iter().any(ours)
            })
            && !self.active.iter().any(ours)
        {
            return true;
        }
        let group = |id: &str| crate::mcp::shared::lookup(&self.state.sharing, id);
        let shared = group(&item.id);
        if let (Some(mine), Some(theirs)) = (shared, group(&there.id))
            && mine.key == theirs.key
            && theirs.standalone(&there.id)
        {
            exclusions.insert(item.id.clone());
            self.plan.changes.push(format!(
                "Already there · {} in {} uses the shared server",
                item.name,
                document.display()
            ));
            return false;
        }
        let shared = shared.is_some();
        // One that is turned off isn't in the file.
        let other = there.server.as_ref().filter(|_| there.scope != "Paused");
        let same = other.is_some_and(|other| server_key(there, other) == server_key(item, server));
        // Someone edited the entry this assignment put there.
        if same && !shared && !self.active.contains(&item.id) {
            exclusions.insert(item.id.clone());
            self.plan.changes.push(format!(
                "Already there · {} is the same in {}",
                item.name,
                document.display()
            ));
            return false;
        }
        // Never ask about a server that can't be copied here anyway.
        if !shared && crate::mcp::translate(self.harness, item).is_err() {
            return true;
        }
        if self.members.contains(&there.id) {
            self.leave_out(item, &also_there(document), exclusions);
            return false;
        }
        let locked = self
            .in_use(&there.id)
            .then(|| "Another deployment uses it as its source.".to_owned());
        // The connection starts what this entry starts now.
        let switch = (same && shared && locked.is_none()).then_some(&Existing::Replace);
        match self.choices.get(&item.id).or(switch) {
            Some(Existing::Keep) => {
                exclusions.insert(item.id.clone());
                if !self.active.contains(&item.id) {
                    self.plan.changes.push(format!(
                        "Keep existing · {} in {}",
                        item.name,
                        document.display()
                    ));
                }
                false
            }
            Some(Existing::Replace) if locked.is_none() => {
                let after = if self.active.contains(&item.id) {
                    "stays in History"
                } else {
                    "comes back when you remove this deployment"
                };
                self.plan.changes.push(format!(
                    "Replace · {} in {}. The current entry {after}",
                    item.name,
                    document.display()
                ));
                self.plan.merged.insert(there.id.clone(), item.id.clone());
                let taken = self.plan.taken.entry(document.to_owned()).or_default();
                taken.insert(item.name.clone());
                self.replacing_servers
                    .entry(document.to_owned())
                    .or_default()
                    .push(there);
                true
            }
            _ => {
                let files = difference::resources(there, item).unwrap_or_default();
                self.conflict(item, document, Some(there), locked, false, files);
                false
            }
        }
    }
}
