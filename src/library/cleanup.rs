//! Keep skills only where they are used. Several harnesses read the same
//! folders, so a skill that one of them uses loads in all of them. This moves
//! it into the library and deploys it to the harnesses that should have it.
use super::Session;
use crate::{
    State, Target,
    catalog::Labels,
    deploy::{
        self, Action, Assignment, Existing, Operation, Owned, Plan,
        batch::{self, Selection},
        coverage, files,
    },
    inventory::{Inventory, Resource, harnesses, links},
    native,
};
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

/// Harnesses to keep each skill in, by resource ID.
type Keep = BTreeMap<String, BTreeSet<String>>;

/// The folder that `npx skills` installs into.
const SHARED: &str = ".agents/skills";

struct Move {
    id: String,
    name: String,
    from: PathBuf,
    shelf: PathBuf,
    digest: String,
    /// Links to it in the folders of harnesses, and what each one says.
    links: BTreeMap<PathBuf, PathBuf>,
}

fn listed(names: &[&str]) -> String {
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => names.concat(),
    }
}

/// Where a harness keeps its own skills in Home.
fn folder(home: &Path, state: &State, rel: &str) -> PathBuf {
    links::folder(&state.catalog, &state.catalog.at_home(home, rel))
}

/// Why this skill can't move into the library, or how it would.
fn movable(
    home: &Path,
    root: &Path,
    state: &State,
    inv: &Inventory,
    item: &Resource,
    keep: &BTreeSet<String>,
) -> Result<Move, String> {
    let from = &item.path;
    if item.scope != "Home" {
        return Err("only skills in Home can move".into());
    }
    if from.canonicalize().ok().as_ref() != Some(from) || state.owned.contains_key(from) {
        return Err("it's a link or a copy of something else".into());
    }
    let catalog = &state.catalog;
    let source = catalog.sources.iter().find(|s| from.starts_with(s));
    if let Some(source) = source {
        return Err(format!("it belongs to the folder {}", source.display()));
    }
    if !native::delete::separate(inv, state, from) {
        return Err("its folder has other resources in it".into());
    }
    for h in harnesses().iter().filter(|h| keep.contains(h.name)) {
        if Some(folder(home, state, h.user).as_path()) == from.parent() {
            return Err(format!("it's in {}'s own folder already", h.name));
        }
    }
    let homes = crate::inventory::skill_folders(false)
        .into_iter()
        .map(|(rel, _)| folder(home, state, rel))
        .collect::<BTreeSet<_>>();
    let mut links = BTreeMap::new();
    for link in &item.links {
        // One in a linked folder is the skill itself, by another path.
        if state.owned.contains_key(link) || !link.is_symlink() {
            continue;
        }
        if !link.parent().is_some_and(|parent| homes.contains(parent)) {
            return Err(format!("{} links to it", link.display()));
        }
        let to = fs::read_link(link).map_err(|e| e.to_string())?;
        links.insert(link.clone(), to);
    }
    let digest = deploy::copy_digest(from, true).map_err(|e| e.to_string())?;
    let key = deploy::hash(from.as_os_str().as_encoded_bytes());
    let name = from.file_name().unwrap_or_default();
    let mut version = digest[..16].to_owned();
    // It can have been here before, and History may still have that one.
    let shelf = loop {
        let shelf = root.join("skills").join(&key).join(&version).join(name);
        if fs::symlink_metadata(&shelf).is_err() {
            break shelf;
        }
        version.push('+');
    };
    Ok(Move {
        id: item.id.clone(),
        name: item.name.clone(),
        from: from.clone(),
        shelf,
        digest,
        links,
    })
}

/// The deployments that change, with the skills that come and go.
fn rows(
    home: &Path,
    state: &State,
    inv: &Inventory,
    group: &str,
    moves: &[Move],
    keep: &Keep,
) -> Result<Vec<Selection>> {
    let mut rows = vec![];
    let moving = moves.iter().map(|m| &m.id).collect::<BTreeSet<_>>();
    let existing = moves
        .iter()
        .map(|m| (m.id.clone(), Existing::Keep))
        .collect::<BTreeMap<_, _>>();
    let wanted = moving.iter().filter_map(|id| keep.get(*id)).flatten();
    for harness in wanted.collect::<BTreeSet<_>>() {
        let target = Target {
            group: group.into(),
            harness: harness.clone(),
            project: None,
        };
        let now = state.assignments.iter().find(|a| a.target == target);
        let mut exclude = match now {
            Some(a) => a.exclusions(&state.catalog),
            None => state.catalog.members(group).cloned().collect(),
        };
        for id in &moving {
            match keep[*id].contains(harness) {
                true => exclude.remove(*id),
                false => exclude.insert((*id).clone()),
            };
        }
        rows.push(Selection {
            target,
            action: now.map_or(Action::Enable, |_| Action::Refresh),
            adopt: false,
            exclude: Some(exclude),
            existing: existing.clone(),
        });
    }
    // Another collection may count on a harness reading the shared folder.
    let resolved = state.catalog.resolve(inv, home)?;
    let reads = |a: &Assignment| {
        let all = &state.assignments;
        let read = coverage::provided(&state.catalog, home, inv, &resolved, &state.owned, all, a);
        read.keys().any(|id| moving.contains(id))
    };
    for a in state.assignments.iter().filter(|a| reads(a)) {
        if !rows.iter().any(|row| row.target == a.target) {
            rows.push(Selection {
                target: a.target.clone(),
                action: Action::Refresh,
                adopt: false,
                exclude: None,
                existing: existing.clone(),
            });
        }
    }
    Ok(rows)
}

/// The library as it is once the skills have moved. Their files are still at
/// the old place while this is planned.
fn moved(mut inv: Inventory, moves: &[Move]) -> Inventory {
    for item in &mut inv.items {
        if moves.iter().any(|m| m.id == item.id) {
            item.scope = "Managed".into();
            item.readers = vec!["Library"];
            item.locations = [("Managed".to_owned(), vec!["Library"])].into();
            item.links.clear();
        }
    }
    inv
}

/// Make the links that a plan leads to the old place lead to the new one.
fn lead(op: &mut Operation, moves: &[Move]) {
    match op {
        Operation::Replace(_, next) => lead(next, moves),
        Operation::Link(_, source) => {
            if let Some(m) = moves.iter().find(|m| m.from == *source) {
                source.clone_from(&m.shelf);
            }
        }
        _ => (),
    }
}

/// `npx skills update` would install a skill again that it still lists.
fn untrack(home: &Path, moves: &[Move]) -> Result<Option<(PathBuf, String, String)>> {
    // The environment only speaks for the person's own Home.
    let own = std::env::var_os("HOME").is_some_and(|dir| Path::new(&dir) == home);
    let state = std::env::var_os("XDG_STATE_HOME").filter(|_| own);
    let state = state.map(PathBuf::from);
    let file = match state.filter(|dir| dir.is_absolute()) {
        Some(dir) => dir.join("skills/.skill-lock.json"),
        None => home.join(".agents/.skill-lock.json"),
    };
    let Ok(text) = crate::inventory::read_settings(&file) else {
        return Ok(None);
    };
    let Ok(doc) = serde_json::from_str::<Value>(&text) else {
        return Ok(None);
    };
    let shared = home.join(SHARED);
    let moving = moves.iter().filter(|m| m.from.parent() == Some(&shared));
    let moving = moving
        .map(|m| m.name.to_lowercase())
        .collect::<BTreeSet<_>>();
    // It names the folder after the skill, with a dash for other characters.
    let folder = |key: &str| {
        let plain = |c: char| c.is_ascii_alphanumeric() || "._".contains(c);
        let parts = key.split(|c| !plain(c)).filter(|part| !part.is_empty());
        let name = parts.collect::<Vec<_>>().join("-").to_lowercase();
        name.trim_matches(['.', '-']).to_owned()
    };
    let keys = doc["skills"].as_object().into_iter().flatten();
    let keys = keys
        .map(|(key, _)| key.as_str())
        .filter(|key| moving.contains(&key.to_lowercase()) || moving.contains(&folder(key)))
        .map(|key| vec!["skills", key])
        .collect::<Vec<_>>();
    if keys.is_empty() {
        return Ok(None);
    }
    let body = native::delete::remove_keys(&file, &text, &keys)?;
    Ok(Some((file, text, body)))
}

/// Move the skills of `keep` and deploy them. `state` gets their collection.
fn plan(
    home: &Path,
    root: &Path,
    state: &mut State,
    inv: Inventory,
    now: u64,
    keep: &Keep,
    group: &str,
) -> Result<Plan> {
    ensure!(!keep.is_empty(), "Select skills to clean up");
    for name in keep.values().flatten() {
        ensure!(
            harnesses().iter().any(|h| h.name == name),
            "Unknown harness {name}"
        );
    }
    let mut moves = vec![];
    let mut left = vec![];
    for (id, harnesses) in keep {
        let item = inv.items.iter().find(|item| item.id == *id);
        let item = item.context("Resource unavailable. Rescan before cleaning up.")?;
        ensure!(item.kind == "Skill", "{} isn't a skill", item.name);
        match movable(home, root, state, &inv, item, harnesses) {
            Ok(m) => moves.push(m),
            Err(reason) => left.push(format!("Left out · {} · {reason}", item.name)),
        }
    }
    let kept = |m: &&Move| !keep[&m.id].is_empty();
    let mut relabeled = BTreeMap::new();
    let mut grouped = BTreeSet::new();
    if moves.iter().any(|m| kept(&m)) {
        let before = state.catalog.groups.clone();
        state.catalog.add_group(group);
        grouped = &state.catalog.groups - &before;
        for m in moves.iter().filter(kept) {
            let labels = &mut state.catalog.labels;
            relabeled.insert(m.id.clone(), labels.get(&m.id).cloned());
            let own: &mut Labels = labels.entry(m.id.clone()).or_default();
            own.groups.insert(group.into());
        }
    }
    let rows = rows(home, state, &inv, group, &moves, keep)?;
    let inv = moved(inv, &moves);
    let mut plan = if rows.is_empty() {
        let mut plan = Plan {
            next: state.assignments.clone(),
            ..Default::default()
        };
        crate::compat::sync(home, state, &inv, &mut plan)?;
        plan
    } else {
        batch::plan(home, state, &inv, &rows, now)?
    };
    for op in &mut plan.operations {
        lead(op, &moves);
    }
    let mut first = vec![];
    let mut changes = left;
    if moves.is_empty() {
        plan.blocked
            .push("Nothing to move into the library.".into());
    }
    for m in &moves {
        let to = keep[&m.id].iter().map(String::as_str).collect::<Vec<_>>();
        changes.push(match to.is_empty() {
            true => format!(
                "Move to library · {}. No harness loads it",
                m.from.display()
            ),
            false => format!(
                "Move to library · {}. {} keep{} it",
                m.from.display(),
                listed(&to),
                if to.len() == 1 { "s" } else { "" }
            ),
        });
        if state.managed.contains_key(&m.from) {
            changes.push(format!(
                "Replace in library · the {} that moved there before",
                m.name
            ));
        }
        first.push(Operation::Shelve {
            path: m.from.clone(),
            shelf: m.shelf.clone(),
            digest: m.digest.clone(),
        });
    }
    let planned =
        |plan: &Plan, path: &Path| plan.operations.iter().any(|o| o.destination() == path);
    for m in &moves {
        for (link, to) in &m.links {
            if !planned(&plan, link) {
                changes.push(format!("Remove link · {}", link.display()));
                first.push(Operation::Unlink(link.clone(), to.clone()));
            }
        }
        // What other collections deployed from here follows it.
        for (path, receipt) in &state.owned {
            let Owned::Link(to) = receipt else { continue };
            if links::leads_to(path, to) == m.from && !planned(&plan, path) {
                changes.push(format!("Change link · {} → the library", path.display()));
                let next = Operation::Link(path.clone(), m.shelf.clone());
                first.push(Operation::Replace(receipt.clone(), Box::new(next)));
            }
        }
    }
    let mut tracked = None;
    if let Some((file, text, body)) = untrack(home, &moves)? {
        changes.push(format!(
            "Stop updating · npx skills no longer lists these in {}",
            file.display()
        ));
        let expected = deploy::hash(&text);
        tracked = Some(expected.clone());
        first.push(Operation::Write {
            path: file,
            expected: Some(expected),
            body: Some(body),
            after: None,
        });
    }
    for folder in first
        .iter()
        .filter_map(files::read_only)
        .collect::<BTreeSet<_>>()
    {
        plan.blocked.push(format!(
            "{} is read-only. Change its permissions, then review again.",
            folder.display()
        ));
    }
    changes.append(&mut plan.changes);
    // Nothing could follow these links again.
    let followed = |line: &String| {
        let mut links = moves.iter().flat_map(|m| m.links.keys());
        line.starts_with("Replace link")
            && links.any(|link| line.contains(&format!(" · {}. ", link.display())))
    };
    changes.retain(|line| !followed(line));
    for line in &mut changes {
        for m in &moves {
            // The library's folders have long names that say nothing.
            if let Some(start) = line.strip_suffix(&format!(" → {}", m.from.display())) {
                *line = format!("{start} → the library");
            }
        }
    }
    first.append(&mut plan.operations);
    plan.operations = first;
    plan.changes = changes;
    plan.relabeled = relabeled;
    plan.grouped = grouped;
    let digests = moves.iter().map(|m| (&m.id, &m.digest, &m.links));
    plan.review = deploy::hash(serde_json::to_vec(&(
        "cleanup",
        &plan.review,
        keep,
        group,
        digests.collect::<Vec<_>>(),
        tracked,
        &plan.changes,
        &plan.blocked,
    ))?);
    Ok(plan)
}

impl Session<'_> {
    pub(super) fn cleanup(
        &mut self,
        version: u64,
        keep: &Keep,
        group: &str,
        review: Option<String>,
    ) -> Result<Value> {
        ensure!(
            version == self.store.state.version,
            "Library changed. Review this machine again."
        );
        let title = match (keep.first_key_value(), keep.len()) {
            (Some((id, to)), 1) if to.is_empty() => {
                format!("Move {} to the library", self.resource_name(id))
            }
            (Some((id, _)), 1) => format!("Keep {} only where it's used", self.resource_name(id)),
            (_, n) if keep.values().all(BTreeSet::is_empty) => {
                format!("Move {n} skills to the library")
            }
            (_, n) => format!("Keep {n} skills only where they are used"),
        };
        let (inv, now) = (self.scan(), self.now);
        let (home, root) = (&self.library.home, &self.library.root);
        let plan = plan(home, root, &mut self.store.state, inv, now, keep, group)?;
        self.review_or_apply(plan, review, title)
    }
}
