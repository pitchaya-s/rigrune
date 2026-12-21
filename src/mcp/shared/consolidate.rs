//! Several harness entries may point to one reviewed definition. Retain each
//! original resource ID so existing collections, exclusions and names survive.
use super::{Links, Mode, Registry, Shared, eligible, identity};
use crate::{
    State,
    inventory::{Inventory, Resource},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Clone, Serialize, Deserialize)]
pub struct Member {
    pub path: PathBuf,
    pub name: String,
    /// A native entry without a collection assignment must remain active
    /// when other assignments in its configuration file are disabled.
    pub standalone: Option<String>,
}

impl Member {
    pub fn inspect(item: &Resource, state: &State) -> Result<Self> {
        ensure!(
            crate::deploy::valid_name(&item.name),
            "Unsupported server name"
        );
        let claimed = state.assignments.iter().any(|a| {
            a.claims
                .get(&item.path)
                .is_some_and(|ids| ids.contains(&item.id))
        });
        let deployed = state
            .assignments
            .iter()
            .any(|a| a.claims.values().any(|ids| ids.contains(&item.id)));
        let standalone = if claimed {
            None
        } else if item.scope == "Source"
            || item.path.ends_with(".claude.json")
            || item.path.ends_with(".vscode/mcp.json")
        {
            ensure!(
                deployed,
                "This source has no managed deployments and its file is read-only in RigRune."
            );
            None
        } else {
            let reader = item.readers.first().context("Missing harness")?;
            Some(
                if *reader == "Copilot CLI" {
                    "GitHub Copilot"
                } else {
                    reader
                }
                .to_string(),
            )
        };
        Ok(Self {
            path: item.path.clone(),
            name: item.name.clone(),
            standalone,
        })
    }
}

/// An offline source folder must not hide the whole group or prevent
/// restoring its deployments. Only the MCP review sees these placeholders.
/// No command is reconstructed from a missing source.
pub fn include_missing(inv: &mut Inventory, registry: &Registry) {
    for (id, entry) in registry.values().flat_map(|s| &s.members) {
        if inv.items.iter().any(|r| &r.id == id) {
            continue;
        }
        inv.items.push(Resource {
            id: id.clone(),
            name: entry.name.clone(),
            kind: "MCP",
            path: entry.path.clone(),
            scope: "Missing".into(),
            links: vec![],
            locations: BTreeMap::new(),
            readers: vec![],
            description: String::new(),
            server: None,
            hook: None,
        });
    }
}

pub fn lookup<'a>(registry: &'a Registry, id: &str) -> Option<&'a Shared> {
    registry
        .get(id)
        .or_else(|| registry.values().find(|s| s.members.contains_key(id)))
}

pub fn source<'a>(inv: &'a Inventory, id: &str) -> Result<&'a Resource> {
    inv.items
        .iter()
        .find(|item| item.kind == "MCP" && item.id == id)
        .context("MCP server missing. Rescan first.")
}

/// A fresh scan on both preview and apply prevents a changed source from
/// joining a previously reviewed group, even when the names still match.
pub fn members(
    state: &State,
    inv: &Inventory,
    primary: &Resource,
    links: &Links,
    mode: Mode,
) -> Result<BTreeMap<String, Member>> {
    let previous = state.sharing.get(&primary.id);
    ensure!(
        previous.is_some() || lookup(&state.sharing, &primary.id).is_none(),
        "Manage this entry from its consolidated server"
    );
    let mut members = previous.map(|s| s.members.clone()).unwrap_or_default();
    let others = &links.add;
    for id in &links.remove {
        ensure!(
            mode != Mode::Dedicated && id != &primary.id && !others.contains(id),
            "Only other linked entries can be unlinked"
        );
        ensure!(
            members.remove(id).is_some(),
            "Entry is no longer linked. Refresh and review again."
        );
    }
    // A standalone primary still needs its wrapper and restoration receipt.
    // A managed primary can return to ordinary single-server sharing.
    if members.len() == 1
        && members
            .get(&primary.id)
            .is_some_and(|m| m.standalone.is_none())
    {
        members.clear();
    }
    if members.len() <= 1 && others.is_empty() {
        return Ok(members);
    }
    ensure!(
        others.is_empty() || mode != Mode::Dedicated,
        "Choose a shared mode to consolidate servers"
    );
    if mode == Mode::Dedicated {
        return Ok(members);
    }
    let definition = identity(&eligible(primary)?);
    if members.is_empty() {
        members.insert(primary.id.clone(), Member::inspect(primary, state)?);
    }
    for id in others {
        ensure!(
            !members.contains_key(id) && lookup(&state.sharing, id).is_none(),
            "Entry already belongs to a shared server"
        );
        let item = source(inv, id)?;
        members.insert(id.clone(), Member::inspect(item, state)?);
    }
    ensure!(
        (2..=64).contains(&members.len()),
        "Select between 2 and 64 matching entries"
    );
    for id in members.keys() {
        ensure!(
            identity(&eligible(source(inv, id)?)?) == definition,
            "Server commands or arguments differ. Refresh and review the matches."
        );
    }
    Ok(members)
}
