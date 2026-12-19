//! A shared server is a reviewed snapshot. Harness configs contain an opaque
//! reference to it, never an executable supplied by a connecting client.
mod router;
mod runtime;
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
}
pub type Registry = BTreeMap<String, Shared>;

fn eligible(item: &Resource) -> Result<Value> {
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

pub fn list(inv: &Inventory, state: &State) -> Value {
    let mut rows = vec![];
    for item in inv.items.iter().filter(|i| i.kind == "MCP") {
        let setting = state.sharing.get(&item.id);
        let checked = eligible(item);
        let targets = state
            .assignments
            .iter()
            .filter(|a| a.claims.values().any(|ids| ids.contains(&item.id)))
            .map(|a| &a.target)
            .collect::<Vec<_>>();
        rows.push(json!({
            "id":item.id,"name":item.name,"path":item.path,"scope":item.scope,
            "mode":setting.map_or(Mode::Dedicated,|s|s.mode),
            "idle":setting.map_or(300,|s|s.idle),
            "program":checked.as_ref().ok().map(|d|&d["command"]),
            "changed":setting.is_some_and(|s|checked.as_ref().is_ok_and(|d|d!=&s.definition)),
            "reason":checked.err().map(|e|e.to_string()),
            "targets":targets
        }));
    }
    json!(rows)
}

/// Preserve the original approved command on scans of adopted native files.
pub fn original(item: &mut Resource, state: &State) {
    if let Some(s) = state.sharing.get(&item.id)
        && let Some(crate::deploy::Owned::Native { entries, .. }) = state.owned.get(&item.path)
        && entries.contains_key(&item.id)
        && crate::deploy::matches_receipt(&item.path, &state.owned[&item.path])
        && state.assignments.iter().any(|a| {
            a.claims
                .get(&item.path)
                .is_some_and(|ids| ids.contains(&item.id))
        })
    {
        item.server = Some(s.definition.clone());
    }
}

impl Shared {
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
    pub change: Option<&'a str>,
}
impl Render<'_> {
    pub fn server(&self, item: &Resource, h: &str) -> Result<Value> {
        if let Some(s) = self.registry.get(&item.id) {
            ensure!(
                eligible(item)? == s.definition,
                "Shared command changed. Review it in MCP servers."
            );
            s.wrapper(h)
        } else if let Some(definition) = self.restore
            && self.change == Some(&item.id)
        {
            // Switching back never installs an unreviewed edit from the source.
            convert(h, definition)
        } else {
            convert(h, &canonical(item)?)
        }
    }
}

pub fn plan(state: &State, inv: &Inventory, id: &str, mode: Mode, idle: u64) -> Result<Plan> {
    let item = inv
        .items
        .iter()
        .find(|i| i.id == id && i.kind == "MCP")
        .context("MCP server missing. Rescan first.")?;
    ensure!(
        (1..=86400).contains(&idle),
        "Use an idle timeout of 1 to 86400 seconds"
    );
    let mut registry = state.sharing.clone();
    let mut changes = vec![format!(
        "{} · {mode:?} · {}",
        item.name,
        item.path.display()
    )];
    if mode == Mode::Dedicated {
        ensure!(registry.remove(id).is_some(), "Already dedicated");
    } else {
        let definition = eligible(item)?;
        changes.push("Review the command and arguments in the source file. Shared servers inherit a limited environment and run with your account’s file access.".into());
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
            },
        );
    }
    let render = Render {
        inventory: inv,
        registry: &registry,
        change: Some(id),
        restore: state.sharing.get(id).map(|s| &s.definition),
    };
    let mut operations = vec![];
    let mut blocked = vec![];
    let mut fingerprints = vec![];
    let mut seen = BTreeSet::new();
    for a in &state.assignments {
        for (path, ids) in &a.claims {
            if !ids.contains(id) || !seen.insert(path) {
                continue;
            }
            let receipt = state
                .owned
                .get(path)
                .context("Missing deployment receipt")?;
            ensure!(
                path.canonicalize()? == *path && crate::deploy::matches_receipt(path, receipt),
                "Configuration changed outside RigRune · {}",
                path.display()
            );
            let claims = state
                .assignments
                .iter()
                .filter_map(|other| other.claims.get(path))
                .flatten()
                .collect();
            match super::reconcile(path, &a.target.harness, Some(receipt), claims, &render) {
                Ok(change) => {
                    changes.push(change.message);
                    fingerprints.extend(change.fingerprints);
                    operations.extend(change.op);
                }
                Err(e) => blocked.push(format!("{} · {e}", path.display())),
            }
        }
    }
    if seen.is_empty() {
        changes.push("No active deployments. This mode applies when you deploy the server.".into());
    }
    if item.scope != "Source" && !seen.contains(&item.path) {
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
