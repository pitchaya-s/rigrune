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
    /// The harness of an entry in its own settings, which connects to the
    /// shared server without a deployment. It stays active when other
    /// assignments in its configuration file are disabled.
    pub standalone: Option<String>,
}

impl Member {
    pub fn inspect(item: &Resource, state: &State) -> Result<Self> {
        let claimed = state.assignments.iter().any(|a| {
            a.claims
                .get(&item.path)
                .is_some_and(|ids| ids.contains(&item.id))
        });
        // The library's own copy stays as it is. Its deployments connect, and
        // so does an entry that is turned off once it's deployed again.
        let standalone = if claimed || matches!(&*item.scope, "Source" | "Paused") {
            None
        } else {
            let reader = item.readers.first().context("Missing harness")?;
            Some(reader.to_string())
        };
        Ok(Self {
            path: item.path.clone(),
            name: item.name.clone(),
            standalone,
        })
    }

    /// Whether this entry still starts a server of its own, because it was
    /// shared before its deployment went, or by a version of RigRune that
    /// only changed deployments.
    pub fn apart(&self, item: &Resource, state: &State) -> bool {
        self.standalone.is_none()
            && item.scope != "Missing"
            && Self::inspect(item, state).is_ok_and(|now| now.standalone.is_some())
    }
}

/// The entries of a shared server that don't connect to it.
pub fn apart<'a>(
    state: &State,
    inv: &'a Inventory,
    id: &'a String,
    shared: &'a Shared,
) -> Vec<&'a String> {
    let ids = std::iter::once(id).chain(shared.members.keys().filter(|member| *member != id));
    ids.filter(|id| {
        let Ok(item) = source(inv, id) else {
            return false;
        };
        match shared.members.get(*id) {
            Some(member) => member.apart(item, state),
            None => {
                item.scope != "Missing"
                    && Member::inspect(item, state).is_ok_and(|m| m.standalone.is_some())
            }
        }
    })
    .collect()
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

/// The shared server that an entry belongs to, with the ID it goes by.
pub fn group<'a>(registry: &'a Registry, id: &str) -> Option<(&'a String, &'a Shared)> {
    registry
        .get_key_value(id)
        .or_else(|| registry.iter().find(|(_, s)| s.members.contains_key(id)))
}

pub fn lookup<'a>(registry: &'a Registry, id: &str) -> Option<&'a Shared> {
    group(registry, id).map(|(_, shared)| shared)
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
    if mode == Mode::Dedicated {
        ensure!(
            others.is_empty(),
            "Choose a shared mode to consolidate servers"
        );
        return Ok(members);
    }
    if !members.contains_key(&primary.id) && primary.scope != "Missing" {
        members.insert(primary.id.clone(), Member::inspect(primary, state)?);
    }
    for id in others {
        // A server that is shared on its own brings its entries along.
        let group = state.sharing.get(id);
        ensure!(
            !members.contains_key(id) && (group.is_some() || lookup(&state.sharing, id).is_none()),
            "Entry already belongs to a shared server"
        );
        members.insert(id.clone(), Member::inspect(source(inv, id)?, state)?);
        if let Some(group) = group {
            members.extend(group.members.clone());
        }
    }
    for (id, member) in &mut members {
        if let Ok(item) = source(inv, id)
            && member.apart(item, state)
        {
            *member = Member::inspect(item, state)?;
        }
    }
    if members.len() <= 1 {
        // Only an entry in a harness's settings has a command to give back.
        members.retain(|_, member| member.standalone.is_some());
        return Ok(members);
    }
    ensure!(
        members.len() <= 64,
        "One server can stand in for up to 64 entries. Select fewer matches"
    );
    let definition = identity(&eligible(primary)?);
    for id in members.keys() {
        ensure!(
            identity(&eligible(source(inv, id)?)?) == definition,
            "Server commands or arguments differ. Refresh and review the matches."
        );
    }
    Ok(members)
}
