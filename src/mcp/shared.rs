//! A shared server is a reviewed snapshot. Harness configs contain an opaque
//! reference to it, never an executable supplied by a connecting client.
mod catalog;
mod consolidate;
mod diagnostics;
mod router;
mod runtime;

pub use catalog::list;
use consolidate::Member;
pub use consolidate::lookup;
pub use diagnostics::Probe;
pub(crate) use runtime::{connect, instances, restart, worker};

use super::{canonical, definition::convert};
use crate::{
    State,
    deploy::{Plan, hash},
    inventory::{Inventory, Resource},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Dedicated,
    Project,
    Global,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Shared {
    pub mode: Mode,
    pub idle: u64,
    pub key: String,
    pub definition: Value,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub members: BTreeMap<String, Member>,
}
pub type Registry = BTreeMap<String, Shared>;

fn eligible(item: &Resource) -> Result<Value> {
    ensure!(
        item.scope != "Missing",
        "Source unavailable. Restore it or switch to Dedicated."
    );
    let definition = canonical(item)?;
    let program = definition["command"]
        .as_str()
        .context("Only local stdio servers can be shared")?;
    ensure!(program != "rigrune", "Cannot share RigRune itself");
    ensure!(
        !definition.to_string().contains("${"),
        "Dynamic arguments require dedicated mode"
    );
    Ok(definition)
}

/// Preserve the original approved command on scans of adopted native files.
pub fn original(item: &mut Resource, state: &State) {
    if item.kind == "MCP"
        && let Some(s) = lookup(&state.sharing, &item.id)
        && let Some(crate::deploy::Owned::Native { entries, .. }) = state.owned.get(&item.path)
        && (entries.contains_key(&item.id) || s.standalone(&item.id))
        && crate::deploy::matches_receipt(&item.path, &state.owned[&item.path])
        && (s.standalone(&item.id)
            || state.assignments.iter().any(|a| {
                a.claims
                    .get(&item.path)
                    .is_some_and(|ids| ids.contains(&item.id))
            }))
    {
        item.server = Some(s.definition.clone());
    }
}

impl Shared {
    pub fn standalone(&self, id: &str) -> bool {
        self.members
            .get(id)
            .is_some_and(|member| member.standalone.is_some())
    }

    pub(super) fn wrapper(&self, h: &str) -> Result<Value> {
        let exe = std::env::current_exe()?;
        convert(
            h,
            &json!({"command":exe,"args":["mcp","connect",&self.key,"--client",h]}),
        )
    }
}

/// Only the entry under review can replace a previously approved import.
pub struct Render<'a> {
    pub inventory: &'a Inventory,
    pub registry: &'a Registry,
    pub restore: Option<&'a Value>,
    pub change: Option<&'a BTreeSet<String>>,
}
impl Render<'_> {
    pub fn direct<'a>(
        &'a self,
        path: &'a std::path::Path,
    ) -> impl Iterator<Item = (&'a str, &'a Member, &'a Shared)> {
        self.registry
            .values()
            .flat_map(|s| s.members.iter().map(move |(id, m)| (id.as_str(), m, s)))
            .filter(move |(_, m, _)| m.path == path && m.standalone.is_some())
    }
    pub fn changing(&self, id: &str) -> bool {
        self.change.is_some_and(|ids| ids.contains(id))
    }
    pub fn server(&self, item: &Resource, h: &str) -> Result<Value> {
        if let Some(s) = lookup(self.registry, &item.id) {
            ensure!(
                eligible(item)? == s.definition,
                "Shared command changed. Review it in MCP servers."
            );
            s.wrapper(h)
        } else if let Some(definition) = self.restore
            && self.changing(&item.id)
        {
            // Switching back never installs an unreviewed edit from the source.
            convert(h, definition)
        } else {
            convert(h, &canonical(item)?)
        }
    }
}

pub fn plan(
    state: &State,
    mut inventory: Inventory,
    id: &str,
    mode: Mode,
    idle: u64,
    others: &BTreeSet<String>,
) -> Result<Plan> {
    consolidate::include_missing(&mut inventory, &state.sharing);
    let inv = &inventory;
    let item = consolidate::source(inv, id)?;
    let members = consolidate::members(state, inv, item, others, mode)?;
    let mut ids: BTreeSet<_> = members.keys().cloned().collect();
    ids.insert(id.to_owned());
    let mut paths = BTreeMap::new();
    for member in members.values() {
        if let Some(h) = &member.standalone {
            paths.insert(member.path.clone(), h.clone());
        }
    }
    ensure!(
        (1..=86400).contains(&idle),
        "Use an idle timeout of 1 to 86400 seconds"
    );
    let mut registry = state.sharing.clone();
    let mut changes = if members.is_empty() {
        vec![format!(
            "{} · {mode:?} · {}",
            item.name,
            item.path.display()
        )]
    } else {
        let count = members.len();
        let title = match mode {
            Mode::Dedicated => format!("Separate {count} entries and restore their commands"),
            Mode::Project => format!("Share {count} entries per project"),
            Mode::Global => format!("Share {count} entries across all projects"),
        };
        vec![title]
    };
    for member in members.values() {
        let action = if member.standalone.is_some() {
            "Native entry"
        } else {
            "Managed deployments"
        };
        changes.push(format!(
            "{action} · {} · {}",
            member.name,
            member.path.display()
        ));
    }
    if mode == Mode::Dedicated {
        ensure!(registry.remove(id).is_some(), "Already dedicated");
    } else {
        let definition = eligible(item)?;
        changes.push(
            "Check the command and arguments in each source file. Shared servers run with your file access and a limited environment.".into(),
        );
        let key = hash(serde_json::to_vec(&(id, mode, idle, &definition))?);
        changes.push(format!(
            "Share {} · tools only · stop after {idle}s idle",
            definition["command"].as_str().unwrap()
        ));
        registry.insert(
            id.into(),
            Shared {
                mode,
                idle,
                key,
                definition,
                members,
            },
        );
    }
    let render = Render {
        inventory: inv,
        registry: &registry,
        change: Some(&ids),
        restore: state.sharing.get(id).map(|s| &s.definition),
    };
    let mut operations = vec![];
    let mut blocked = vec![];
    let mut fingerprints = vec![];
    for assignment in &state.assignments {
        for (path, claims) in &assignment.claims {
            if !claims.is_disjoint(&ids) {
                ensure!(state.owned.contains_key(path), "Missing deployment receipt");
                paths.insert(path.clone(), assignment.target.harness.clone());
            }
        }
    }
    for (path, harness) in &paths {
        state.catalog.check_destination(path)?;
        let receipt = state.owned.get(path);
        ensure!(
            path.canonicalize()? == *path
                && receipt.is_none_or(|r| crate::deploy::matches_receipt(path, r)),
            "Configuration changed outside RigRune · {}",
            path.display()
        );
        let claims = state
            .assignments
            .iter()
            .filter_map(|a| a.claims.get(path))
            .flatten()
            .collect();
        match super::reconcile(path, harness, receipt, claims, &render) {
            Ok(change) => {
                changes.push(change.message);
                fingerprints.extend(change.fingerprints);
                operations.extend(change.op);
            }
            Err(e) => blocked.push(format!("{} · {e}", path.display())),
        }
    }
    if paths.is_empty() {
        changes.push("No active deployments. This mode applies when you deploy the server.".into());
    }
    if !matches!(item.scope.as_str(), "Source" | "Missing") && !paths.contains_key(&item.path) {
        changes.push("The original unmanaged entry stays dedicated.".into());
    }
    let review = hash(serde_json::to_vec(&(
        "mcp",
        state.version,
        id,
        mode,
        idle,
        &registry,
        &changes,
        &blocked,
        fingerprints,
    ))?);
    Ok(Plan {
        changes,
        blocked,
        operations,
        review,
        next: state.assignments.clone(),
        sharing: Some(registry),
    })
}
