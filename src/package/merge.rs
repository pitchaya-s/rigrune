//! Add a reviewed snapshot of a collection to an independent library.
//! Reuse identical local items, preserve local memberships and never infer removal.
use crate::{
    State,
    deploy::hash,
    inventory::{Inventory, Resource},
    package::{self, Package},
};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::{collections::BTreeSet, path::Path};

pub fn merge(
    root: &Path,
    state: &mut State,
    inv: &Inventory,
    group: String,
    mut pack: Package,
    review: Option<String>,
) -> Result<Option<Value>> {
    let digest = pack.check()?;
    ensure!(
        group.len() <= 180 && group.split('/').all(|s| !s.is_empty() && s.trim() == s),
        "Choose a collection name"
    );
    let mut reuse = Vec::new();
    let mut changes = Vec::new();
    let mut blocked = Vec::new();
    let entries = pack
        .skills
        .keys()
        .map(|n| ("Skill", n.clone()))
        .chain(pack.servers.keys().map(|n| ("MCP", n.clone())))
        .chain(pack.agents.keys().map(|n| ("Agent", n.clone())))
        .chain(pack.commands.keys().map(|n| ("Command", n.clone())))
        .chain(
            pack.hooks
                .keys()
                .map(|n| ("Hook", n.trim_end_matches(".json").to_owned())),
        )
        .collect::<Vec<_>>();
    for (kind, name) in entries {
        let key = format!("{kind}:{name}");
        let existing = inv
            .items
            .iter()
            .filter(|r| r.kind == kind && r.name == name)
            .collect::<Vec<_>>();
        let matches = |item: &&Resource| {
            let one = Inventory::single((*item).clone());
            Package::export(&BTreeSet::from([item.id.clone()]), &one, &state.catalog).is_ok_and(
                |local| match kind {
                    "Skill" => local.skills.get(&name) == pack.skills.get(&name),
                    "Agent" => local.agents.get(&name) == pack.agents.get(&name),
                    "Command" => local.commands.get(&name) == pack.commands.get(&name),
                    "Hook" => {
                        let file = format!("{name}.json");
                        local.hooks.get(&file) == pack.hooks.get(&file)
                            && hook_files(&local, &name) == hook_files(&pack, &name)
                    }
                    _ => local.servers.get(&name) == pack.servers.get(&name),
                },
            )
        };
        match existing.iter().copied().find(matches) {
            None if existing.is_empty() => changes.push(format!("Import {key}")),
            None => blocked.push(format!(
                "{key} differs or cannot be compared with {}. Review the versions separately.",
                existing
                    .iter()
                    .map(|item| item.path.display().to_string())
                    .collect::<Vec<_>>()
                    .join(" and ")
            )),
            Some(item) => {
                if state
                    .catalog
                    .recipes
                    .get(&group)
                    .is_some_and(|recipe| recipe.omit.contains(&item.id))
                {
                    blocked.push(format!("{key} is excluded from {group}"));
                    continue;
                }
                changes.push(format!("Reuse {key} · {}", item.path.display()));
                reuse.push((item.id.clone(), pack.tags.remove(&key).unwrap_or_default()));
                match kind {
                    "Skill" => pack.skills.remove(&name).is_some(),
                    "Agent" => pack.agents.remove(&name).is_some(),
                    "Command" => pack.commands.remove(&name).is_some(),
                    "Hook" => {
                        let prefix = format!("{name}/");
                        pack.hook_files.retain(|path, _| !path.starts_with(&prefix));
                        pack.hooks.remove(&format!("{name}.json")).is_some()
                    }
                    _ => pack.servers.remove(&name).is_some(),
                };
            }
        }
    }
    let id = hash(serde_json::to_vec(&(
        "merge",
        root,
        state.version,
        &group,
        digest,
        &changes,
        &reuse,
        &blocked,
    ))?);
    let Some(review) = review else {
        return Ok(Some(
            json!({"review":id,"changes":changes,"blocked":blocked}),
        ));
    };
    ensure!(
        review == id && blocked.is_empty(),
        "Collection changed or has conflicts. Review the merge again."
    );
    if !pack.skills.is_empty()
        || !pack.servers.is_empty()
        || !pack.agents.is_empty()
        || !pack.commands.is_empty()
        || !pack.hooks.is_empty()
    {
        // The subset is a local snapshot. It cannot follow repository updates.
        pack.origin = None;
        pack.paths.clear();
        package::record(root, &pack, &group, state)?;
    }
    state.catalog.add_group(&group);
    for (id, tags) in reuse {
        let meta = state.catalog.labels.entry(id).or_default();
        meta.groups.insert(group.clone());
        meta.tags.extend(tags);
    }
    Ok(None)
}

/// A hook's scripts in a collection.
fn hook_files<'a>(pack: &'a Package, name: &str) -> Vec<(&'a String, &'a String)> {
    let prefix = format!("{name}/");
    pack.hook_files
        .iter()
        .filter(|(path, _)| path.starts_with(&prefix))
        .collect()
}
