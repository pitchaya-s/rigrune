//! Build the shared scan response, including warnings about owned files.
use super::{Session, projects};
use crate::{catalog::roots, deploy, inventory};
use anyhow::Result;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

impl Session<'_> {
    pub(super) fn snapshot(&self) -> Result<Value> {
        let state = &self.store.state;
        let mut inventory = self.scan();
        inventory.warnings.retain(|msg| {
            !state
                .owned
                .keys()
                .any(|d| msg.starts_with(&format!("{} · linked", d.display())))
        });
        inventory
            .warnings
            .extend(state.catalog.unread(&self.library.home, |name| {
                Some(std::env::var_os(name)?.into())
            }));
        // One notice about a missing project covers everything in it.
        let projects = state.catalog.projects.iter();
        let missing = projects.filter(|p| !p.exists()).collect::<Vec<_>>();
        let mut drifted = BTreeSet::new();
        for (path, receipt) in &state.owned {
            let known = format!("{} · ", path.display());
            if missing.iter().any(|p| path.starts_with(p))
                || inventory.warnings.iter().any(|w| w.starts_with(&known))
            {
                continue;
            }
            let problem = if std::fs::symlink_metadata(path).is_err() {
                "deployed here, but no longer there"
            } else if !path.exists() {
                "links to a resource that is gone"
            } else if !deploy::matches_receipt(path, receipt) {
                "changed since it was deployed"
            } else {
                if let Some(program) = crate::mcp::lost_program(path, receipt) {
                    inventory.warnings.push(format!(
                        "{known}starts RigRune from {program}, which is gone. Update the deployment, or review the shared server again"
                    ));
                }
                continue;
            };
            inventory.warnings.push(known + problem);
            drifted.insert(path);
        }
        // Copy status belongs to the current scan, not the persisted assignment.
        let mut assignments = serde_json::to_value(&state.assignments)?;
        let mut sources = deploy::outdated::Sources::new(&inventory, &state.sharing);
        let memberships = state.catalog.resolve(&inventory, &self.library.home)?;
        for (i, assignment) in state.assignments.iter().enumerate() {
            // Skills this harness reads from another harness's folder now.
            let provided = deploy::coverage::provided(
                &state.catalog,
                &self.library.home,
                &inventory,
                &memberships,
                &state.owned,
                &state.assignments,
                assignment,
            );
            if !provided.is_empty() {
                assignments[i]["provided"] = json!(provided);
            }
            // Nothing can be updated in a folder that is gone.
            if let Some(project) = &assignment.target.project
                && missing.contains(&project)
            {
                continue;
            }
            // What this deployment holds copies of, and what changed at its
            // source since. Live links change along with their source.
            let mut copies = Vec::new();
            let mut updates = BTreeSet::new();
            for (path, ids) in &assignment.claims {
                let Some(receipt) = state.owned.get(path) else {
                    continue;
                };
                if matches!(receipt, deploy::Owned::Copy { .. }) {
                    copies.extend(ids);
                }
                updates.extend(sources.outdated(path, &assignment.target.harness, receipt, ids));
            }
            if !copies.is_empty() {
                assignments[i]["copies"] = json!(copies);
            }
            if !updates.is_empty() {
                assignments[i]["updates"] = json!(updates);
            }
            // Files that were edited or deleted here. An update puts them back
            // or asks which version to keep.
            let changed = assignment
                .claims
                .keys()
                .filter(|path| drifted.contains(path))
                .collect::<Vec<_>>();
            if !changed.is_empty() {
                assignments[i]["changed"] = json!(changed);
            }
            // Skills left in a folder the harness no longer uses. An update
            // moves them.
            let moved = moved_skills(self.library.home.as_path(), state, &inventory, assignment);
            if !moved.is_empty() {
                assignments[i]["moved"] = json!(moved);
            }
        }
        // Share the CLI display order without changing how discovery resolves files.
        let mut harnesses = inventory::harnesses();
        harnesses.sort_by_key(|h| {
            super::accounts::TOOLS
                .iter()
                .position(|(name, _)| *name == h.name)
                .unwrap_or(usize::MAX)
        });
        let imports = state
            .imported
            .iter()
            .filter(|(path, _)| state.catalog.sources.contains(*path))
            .map(|(path, item)| {
                json!({
                    "path": path,
                    "group": item.group,
                    "paths": item.paths,
                    "origin": item.origin,
                })
            })
            .collect::<Vec<_>>();
        let suggested = projects::suggested(&self.library.home, &state.catalog);
        let v = variants(&inventory);
        // These hold nearly all of the reply in a large library.
        let (members, items, catalog) = std::thread::scope(|scope| {
            let members = scope.spawn(|| serde_json::to_value(&memberships));
            let items = scope.spawn(|| serde_json::to_value(&inventory));
            let catalog = serde_json::to_value(&state.catalog);
            (members.join().unwrap(), items.join().unwrap(), catalog)
        });
        let mut reply = json!({
            "version": state.version,
            "now": self.now,
            "history": state.journal.summary(),
            "imports": imports,
            "assignments": assignments,
            "harnesses": harnesses,
            "rootChoices": roots::CHOICES,
            "rootReaders": inventory::home_readers(&inventory),
            "skillSources": skill_sources(&inventory),
            "compat": crate::compat::switches(&self.library.home, state, &inventory),
            "home": self.library.home,
            "variants": v,
            "missingProjects": missing,
            "guide": self.guide(),
            "profiles": super::profiles::list(state, &memberships),
            "projectFiles": crate::package::project::known(state, suggested.iter()),
            "suggestedProjects": suggested,
        });
        reply["memberships"] = members?;
        reply["inventory"] = items?;
        reply["catalog"] = catalog?;
        Ok(reply)
    }
}

/// Content keys for resources that share a name, so the library can tell
/// identical copies from different versions.
fn variants(inv: &inventory::Inventory) -> Value {
    let mut names = BTreeMap::<_, Vec<&inventory::Resource>>::new();
    for item in &inv.items {
        if matches!(
            item.kind,
            "Skill" | "MCP" | "Agent" | "Rule" | "Command" | "Hook"
        ) {
            let name = item.name.to_lowercase().replace(['-', '_', '.', ' '], "");
            names.entry((item.kind, name)).or_default().push(item);
        }
    }
    let items = names
        .into_values()
        .filter(|items| items.len() > 1)
        .flatten()
        .filter(|item| item.hook.is_none())
        .collect::<Vec<_>>();
    let keys = crate::system::each(&items, |item| deploy::content_key(item).ok());
    let keys = items.iter().zip(keys);
    keys.filter_map(|(item, key)| Some((item.id.clone(), json!(key?))))
        .collect::<serde_json::Map<_, _>>()
        .into()
}

fn moved_skills(
    home: &std::path::Path,
    state: &crate::State,
    inv: &inventory::Inventory,
    assignment: &deploy::Assignment,
) -> Vec<String> {
    let target = &assignment.target;
    let Some(h) = inventory::harnesses()
        .into_iter()
        .find(|h| h.name == target.harness)
    else {
        return vec![];
    };
    let root = match target.project.as_deref() {
        Some(base) => state.catalog.resolve_path(base, true, h.project),
        None => state.catalog.resolve_path(home, false, h.user),
    };
    let root = inventory::links::folder(&state.catalog, &root);
    let skill = |id: &String| inv.items.iter().any(|i| &i.id == id && i.kind == "Skill");
    assignment
        .claims
        .iter()
        .filter(|(path, ids)| path.parent() != Some(root.as_path()) && ids.iter().any(skill))
        .flat_map(|(_, ids)| ids.iter().filter(|id| skill(id)).cloned())
        .collect()
}

/// For each harness, the harnesses whose skill folders it also reads, at
/// home and in a project. A project also reads every home folder.
fn skill_sources(inv: &inventory::Inventory) -> Value {
    let all = inventory::harnesses();
    let sources = |reader: &str, project: bool| {
        all.iter()
            .filter(|h| h.name != reader)
            .filter(|h| {
                let folder = if project { h.project } else { h.user };
                inv.readers(folder, project).contains(&reader)
            })
            .map(|h| h.name)
            .collect::<Vec<_>>()
    };
    all.iter()
        .map(|h| {
            (
                h.name.to_string(),
                json!({ "home": sources(h.name, false), "project": sources(h.name, true) }),
            )
        })
        .collect::<serde_json::Map<_, _>>()
        .into()
}
