//! Build the shared scan response, including warnings about owned files.
use super::{
    Session,
    known::{Before, Found},
    projects,
};
use crate::{
    Catalog,
    catalog::{Memberships, roots},
    deploy, inventory,
};
use anyhow::Result;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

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
        let inventory = Arc::new(inventory);
        let memberships = state.catalog.resolve(&inventory, &self.library.home)?;
        // These hold nearly all of the reply in a large library.
        let (rest, same, members, items, catalog) = std::thread::scope(|scope| {
            let same = scope.spawn(|| variants(&inventory, &state.sharing));
            let members = scope.spawn(|| serde_json::to_value(&memberships));
            let items = scope.spawn(|| serde_json::to_value(&*inventory));
            let catalog = scope.spawn(|| serde_json::to_value(&state.catalog));
            let rest = self.rest(&inventory, &memberships);
            let (same, members) = (same.join().unwrap(), members.join().unwrap());
            (
                rest,
                same,
                members,
                items.join().unwrap(),
                catalog.join().unwrap(),
            )
        });
        let (mut reply, warnings) = rest?;
        reply["variants"] = same.0;
        reply["copies"] = json!(same.1);
        reply["imports"] = self.imports();
        reply["memberships"] = members?;
        reply["catalog"] = catalog?;
        reply["inventory"] = items?;
        if let Some(all) = reply["inventory"]["warnings"].as_array_mut() {
            all.extend(warnings.into_iter().map(Value::from));
        }
        self.remember(Found {
            inventory,
            memberships: Arc::new(memberships),
        });
        Ok(reply)
    }

    /// The answer to a change of the catalog, for someone who has the library
    /// from before it. Nothing else on this computer is looked at again.
    pub(super) fn changes(&mut self, mut before: Before) -> Result<Value> {
        let Found {
            inventory,
            memberships: old,
        } = before.found;
        let catalog = &mut self.store.state.catalog;
        let new = catalog.resolve(&inventory, &self.library.home)?;
        let mut large = json!({ "catalog": before.catalog.difference(catalog)? });
        if let Some(members) = crate::patch::fields(&old, &new)? {
            large["memberships"] = members;
        }
        let (mut reply, _) = self.rest(&inventory, &new)?;
        if before.renames {
            reply["imports"] = self.imports();
        }
        reply["difference"] = large;
        self.remember(Found {
            inventory,
            memberships: Arc::new(new),
        });
        // Freeing all of this takes a while, and nobody has to wait for it.
        std::thread::spawn(move || drop((before.catalog, old)));
        Ok(reply)
    }

    fn imports(&self) -> Value {
        let state = &self.store.state;
        let kept = state.imported.iter();
        kept.filter(|(path, _)| state.catalog.sources.contains(*path))
            .map(|(path, item)| {
                json!({
                    "path": path,
                    "group": item.group,
                    "paths": item.paths,
                    "origin": item.origin,
                })
            })
            .collect()
    }

    /// Everything but the resources and their labels, and warnings about what
    /// RigRune deployed.
    fn rest(
        &self,
        inventory: &inventory::Inventory,
        memberships: &Memberships,
    ) -> Result<(Value, Vec<String>)> {
        let state = &self.store.state;
        let mut warnings = Vec::new();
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
                    warnings.push(format!(
                        "{known}starts RigRune from {program}, which is gone. Update the deployment, or review the shared server again"
                    ));
                }
                continue;
            };
            warnings.push(known + problem);
            drifted.insert(path);
        }
        // Copy status belongs to the current scan, not the persisted assignment.
        let mut assignments = serde_json::to_value(&state.assignments)?;
        let mut sources = deploy::outdated::Sources::new(inventory, &state.sharing);
        for (i, assignment) in state.assignments.iter().enumerate() {
            // Skills this harness reads from another harness's folder now.
            let provided = deploy::coverage::provided(
                &state.catalog,
                &self.library.home,
                inventory,
                memberships,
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
                updates.extend(sources.outdated(path, &assignment.target, receipt, ids));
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
            let moved = moved_skills(self.library.home.as_path(), state, inventory, assignment);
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
        let suggested = projects::suggested(&self.library.home, &state.catalog);
        let reply = json!({
            "version": state.version,
            "now": self.now,
            "history": state.journal.summary(),
            "assignments": assignments,
            "harnesses": harnesses,
            "rootChoices": roots::CHOICES,
            "rootReaders": inventory::home_readers(inventory),
            "skillSources": skill_sources(inventory, &state.catalog),
            "compat": crate::compat::switches(&self.library.home, state, inventory),
            "home": self.library.home,
            "missingProjects": missing,
            "guide": self.guide(),
            "profiles": super::profiles::list(state, memberships),
            "projectFiles": crate::package::project::known(state, suggested.iter()),
            "suggestedProjects": suggested,
        });
        Ok((reply, warnings))
    }
}

/// Content keys for resources that share a name, so the library can tell
/// other versions apart. Also the groups of copies, whatever their names.
fn variants(
    inv: &inventory::Inventory,
    sharing: &crate::mcp::shared::Registry,
) -> (Value, Vec<Vec<String>>) {
    let kinds = ["Skill", "MCP", "Agent", "Rule", "Command", "Hook"];
    // Reading every file takes too long. Copies have the same description.
    let mut names = BTreeMap::<_, Vec<_>>::new();
    let mut summaries = BTreeMap::<_, Vec<_>>::new();
    for item in inv.items.iter().filter(|i| kinds.contains(&i.kind)) {
        let name = item.name.to_lowercase().replace(['-', '_', '.', ' '], "");
        names.entry((item.kind, name)).or_default().push(item);
        match item.kind {
            // These are in memory already.
            "MCP" | "Hook" => summaries.entry((item.kind, "")).or_default().push(item),
            _ if item.description.is_empty() => {}
            kind => (summaries.entry((kind, &*item.description)).or_default()).push(item),
        }
    }
    fn several<'a, K>(
        groups: &BTreeMap<K, Vec<&'a inventory::Resource>>,
    ) -> BTreeMap<&'a String, &'a inventory::Resource> {
        let groups = groups.values().filter(|items| items.len() > 1);
        groups.flatten().map(|item| (&item.id, *item)).collect()
    }
    let named = several(&names);
    let mut items = several(&summaries);
    items.extend(&named);
    let items = items.into_values().collect::<Vec<_>>();
    let keys = crate::system::each(&items, |item| deploy::content_key(item).ok());
    let mut variants = serde_json::Map::new();
    let mut same = BTreeMap::<_, Vec<String>>::new();
    for (item, key) in items.into_iter().zip(keys) {
        let Some(key) = key else { continue };
        // Every harness needs its own entry for a remote server, and entries
        // that share a local one or are turned off are no copies any more.
        let needed = item.kind == "MCP"
            && (item.scope == "Paused"
                || crate::mcp::shared::lookup(sharing, &item.id).is_some()
                || item.scope != "Source"
                    && !(item.server.as_ref()).is_some_and(|s| s.get("command").is_some()));
        if !needed {
            same.entry((item.kind, key.clone()))
                .or_default()
                .push(item.id.clone());
        }
        if named.contains_key(&item.id) {
            variants.insert(item.id.clone(), json!(key));
        }
    }
    let copies = same.into_values().filter(|ids| ids.len() > 1);
    (variants.into(), copies.collect())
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
    let skill = |id: &String| inv.find(id).is_some_and(|item| item.kind == "Skill");
    assignment
        .claims
        .iter()
        .filter(|(path, ids)| path.parent() != Some(root.as_path()) && ids.iter().any(skill))
        .flat_map(|(_, ids)| ids.iter().filter(|id| skill(id)).cloned())
        .collect()
}

/// For each harness, the harnesses whose skill folders it also reads, at
/// home and in a project. A project also reads every home folder.
fn skill_sources(inv: &inventory::Inventory, catalog: &Catalog) -> Value {
    let all = inventory::harnesses();
    let sources = |reader: &str, project: bool| {
        // What another harness has in a project is a link that leads out.
        let links = project && !catalog.copies(true, false);
        let skips = links && inventory::links::unread(reader, "Skill", true, true).is_some();
        all.iter()
            .filter(|h| h.name != reader && !skips)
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
