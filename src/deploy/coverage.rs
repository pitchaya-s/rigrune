//! Skills a harness already reads from another harness's folder. Several
//! harnesses read `.agents/skills` or `.claude/skills` as well as their own
//! folder, so a second copy would load the same skill twice.
use super::{Assignment, Owned, Target};
use crate::{
    Catalog,
    catalog::Memberships,
    inventory::{Inventory, Resource, harnesses, links},
};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

/// The folder most harnesses read.
pub(super) const AGENTS: &str = ".agents/skills";

/// Skill folders other harnesses write that this target's harness also reads,
/// each with the harness that writes it. Home folders reach every project.
pub(crate) fn shared_folders(
    catalog: &Catalog,
    home: &Path,
    inv: &Inventory,
    target: &Target,
) -> Vec<(PathBuf, &'static str)> {
    let all = harnesses();
    let Some(own) = all.iter().find(|h| h.name == target.harness) else {
        return vec![];
    };
    let folder = |base: &Path, project: bool, rel: &str| {
        links::folder(catalog, &catalog.resolve_path(base, project, rel))
    };
    let base = target.project.as_deref();
    let own_folder = match base {
        Some(base) => folder(base, true, own.project),
        None => folder(home, false, own.user),
    };
    let mut folders: Vec<(PathBuf, &'static str)> = vec![];
    // A harness's own home folder is the Home destination, not another writer.
    let others = all.iter().filter(|h| h.name != own.name);
    let others = others.map(|h| (h.user, h.project, h.name));
    // Nobody's own, and people and installers put skills there.
    for (user, project, by) in others.chain([(AGENTS, AGENTS, AGENTS)]) {
        let mut reached = vec![];
        if inv.readers(user, false).contains(&own.name) {
            reached.push(folder(home, false, user));
        }
        if let Some(base) = base
            && inv.readers(project, true).contains(&own.name)
        {
            reached.push(folder(base, true, project));
        }
        for path in reached {
            if path != own_folder && !folders.iter().any(|(f, _)| *f == path) {
                folders.push((path, by));
            }
        }
    }
    folders
}

/// Where the harness already reads this skill: its source, a link someone
/// made, or another assignment's copy. RigRune's own links count through
/// their assignments, so a staged removal is seen.
pub(crate) fn provider(
    catalog: &Catalog,
    folders: &[(PathBuf, &'static str)],
    owned: &BTreeMap<PathBuf, Owned>,
    others: &[Assignment],
    target: &Target,
    item: &Resource,
) -> Option<(&'static str, PathBuf)> {
    if item.kind != "Skill" || folders.is_empty() {
        return None;
    }
    let links = item.links.iter().filter(|l| !owned.contains_key(*l));
    // Early versions deployed to `.agents/skills`. Those move out on an update.
    let leaving = |path: &Path| {
        let mut agents = folders.iter().filter(|(_, by)| *by == AGENTS);
        agents.any(|(f, _)| path.parent() == Some(f))
    };
    let claimed = others
        .iter()
        .filter(|a| a.target != *target)
        .flat_map(|a| &a.claims)
        .filter(|(path, ids)| ids.contains(&item.id) && !leaving(path))
        .map(|(path, _)| path);
    // Not every harness loads a link that leads out of the project.
    let skips = target.project.as_deref().filter(|base| {
        let leaves = !item.path.starts_with(base);
        links::unread(&target.harness, item.kind, true, leaves).is_some()
    });
    let skipped = |path: &Path| {
        let linked = match owned.get(path) {
            Some(receipt) => matches!(receipt, Owned::Link(_)),
            None if path.is_symlink() => true,
            None => !catalog.copies(true, false),
        };
        linked && skips.is_some_and(|base| path.starts_with(base))
    };
    // One that is on its way to the library is no longer there to be read.
    let itself = (item.scope != "Managed").then_some(&item.path);
    itself
        .into_iter()
        .chain(links.chain(claimed).filter(|path| !skipped(path)))
        .find_map(|path| {
            let parent = path.parent()?;
            let (_, by) = folders.iter().find(|(f, _)| f == parent)?;
            Some((*by, path.clone()))
        })
}

/// Skill IDs each assignment reads from another harness's folder right now.
pub(crate) fn provided(
    catalog: &Catalog,
    home: &Path,
    inv: &Inventory,
    resolved: &Memberships,
    owned: &BTreeMap<PathBuf, Owned>,
    assignments: &[Assignment],
    assignment: &Assignment,
) -> BTreeMap<String, &'static str> {
    let folders = shared_folders(catalog, home, inv, &assignment.target);
    let excluded = assignment.exclusions(catalog);
    resolved
        .get(&assignment.target.group)
        .into_iter()
        .flat_map(|members| members.keys())
        .filter(|id| !excluded.contains(*id))
        .filter_map(|id| {
            let item = inv.items.iter().find(|i| &i.id == id)?;
            let (by, _) = provider(
                catalog,
                &folders,
                owned,
                assignments,
                &assignment.target,
                item,
            )?;
            Some((id.clone(), by))
        })
        .collect()
}

/// Review notes for other assignments whose skills change source because of
/// this one. Targets reviewed in the same batch are planned on their own.
#[allow(clippy::too_many_arguments)]
pub(crate) fn effects(
    catalog: &Catalog,
    home: &Path,
    inv: &Inventory,
    resolved: &Memberships,
    owned: &BTreeMap<PathBuf, Owned>,
    before: &[Assignment],
    after: &[Assignment],
    reviewed: &[&Target],
) -> Vec<String> {
    let mut notes = vec![];
    for other in after.iter().filter(|a| !reviewed.contains(&&a.target)) {
        let was = provided(catalog, home, inv, resolved, owned, before, other);
        let now = provided(catalog, home, inv, resolved, owned, after, other);
        if was == now {
            continue;
        }
        let place = other
            .target
            .project
            .as_deref()
            .map_or("Home".into(), |p| p.display().to_string());
        let claimed = |id: &String| other.claims.values().any(|ids| ids.contains(id));
        let name = |id: &String| {
            inv.items
                .iter()
                .find(|i| &i.id == id)
                .map_or(id.clone(), |i| i.name.clone())
        };
        for id in was
            .keys()
            .filter(|id| !now.contains_key(*id) && !claimed(id))
        {
            notes.push(format!(
                "Loses skill · {} at {place} no longer reads {}. Update that deployment to give it a copy",
                other.target.harness,
                name(id)
            ));
        }
        for (id, by) in now
            .iter()
            .filter(|(id, _)| !was.contains_key(*id) && claimed(id))
        {
            notes.push(format!(
                "Duplicate skill · {} at {place} also reads {} from {by}. Update that deployment to remove its copy",
                other.target.harness,
                name(id)
            ));
        }
    }
    notes
}
