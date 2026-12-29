//! A shared server is a reviewed snapshot. Harness configs contain an opaque
//! reference to it, never an executable supplied by a connecting client.
mod catalog;
mod consolidate;
mod diagnostics;
mod router;
mod runtime;
mod store;
mod trial;

pub use catalog::list;
use consolidate::Member;
pub use consolidate::{group, lookup};
pub use diagnostics::Probe;
pub(crate) use diagnostics::which;
pub(crate) use store::{load as load_configs, save as save_configs};
pub use trial::{Added, Trial, retry};

pub fn config_path(root: &std::path::Path, s: &Shared) -> std::path::PathBuf {
    store::folder(root).join(format!("{}.json", s.digest))
}
pub(crate) use runtime::{connect, instances, restart, worker};

pub(super) use super::definition::convert;
use super::definition::{identity, launch};
use crate::{
    State,
    deploy::{Plan, hash},
    inventory::{Inventory, Resource},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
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
    /// Older libraries kept the command here. It moves to a private file.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub definition: Value,
    /// The digest of the private config file the server starts from.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub digest: String,
    /// The config file's text, read when the library opens.
    #[serde(skip)]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub members: BTreeMap<String, Member>,
}
pub type Registry = BTreeMap<String, Shared>;

/// Follow servers whose resource ID changed. Harness entries use `key`, which
/// stays the same.
pub fn rekey(registry: &mut Registry, ids: &crate::deploy::Ids) {
    crate::deploy::renamed_keys(registry, ids);
    for shared in registry.values_mut() {
        crate::deploy::renamed_keys(&mut shared.members, ids);
        for (id, member) in &mut shared.members {
            if let Some((path, _)) = id.strip_prefix("mcp:").and_then(|id| id.rsplit_once('#')) {
                member.path = path.into();
            }
        }
    }
}

/// The config a harness entry starts its server with.
fn eligible(item: &Resource) -> Result<Value> {
    ensure!(
        item.scope != "Missing",
        "Source unavailable. Restore it or switch to Dedicated."
    );
    Ok(launch(item.server.as_ref().context("No MCP definition")?)?.0)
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
        && let Ok(config) = s.config_for(item.server.as_ref())
    {
        item.server = Some(config);
    }
}

impl Shared {
    pub fn standalone(&self, id: &str) -> bool {
        self.members
            .get(id)
            .is_some_and(|member| member.standalone.is_some())
    }

    pub fn config(&self) -> Result<Value> {
        let text = self.text.as_deref().context(
            "The shared config file is missing or changed outside RigRune. Switch to Dedicated to restore the original entries",
        )?;
        Ok(serde_json::from_str(text)?)
    }

    /// The shared config with the names of the variables that an entry gets
    /// from its harness. Its other settings, such as a timeout, stay there.
    pub(super) fn config_for(&self, entry: Option<&Value>) -> Result<Value> {
        let mut config = self.config()?;
        if let Some(names) = entry.and_then(|entry| entry.get("env_vars")) {
            config["env_vars"] = names.clone();
        }
        Ok(config)
    }

    /// The harness entry that connects to this server. `keep` holds the
    /// entry's own harness settings, such as a timeout.
    pub(super) fn wrapper(&self, h: &str, keep: &Map<String, Value>) -> Result<Value> {
        let exe = crate::system::program()?;
        let mut entry = convert(
            h,
            &json!({"command":exe,"args":["mcp","connect",&self.key,"--client",h]}),
        )?;
        if let Some(map) = entry.as_object_mut() {
            for (k, v) in keep {
                map.entry(k.clone()).or_insert_with(|| v.clone());
            }
        }
        Ok(entry)
    }
}

/// Only the entry under review can replace a previously approved import.
pub struct Render<'a> {
    pub inventory: &'a Inventory,
    pub registry: &'a Registry,
    /// The shared config of a server switching back to dedicated.
    pub restore: Option<Value>,
    pub change: Option<&'a BTreeSet<String>>,
    /// Servers of the deployment under review. If someone removed one by
    /// hand, this review may write it again.
    pub renewing: BTreeSet<String>,
    /// Entries to take out of the file before adding the deployed ones.
    pub replacing: Vec<&'a Resource>,
    /// Entries that earlier deployments took out of the file, by name.
    pub originals: Option<&'a BTreeMap<String, crate::deploy::replaced::Backup>>,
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
            s.config()?;
            s.wrapper(h, &Map::new())
        } else if let Some(config) = &self.restore
            && self.changing(&item.id)
        {
            // Switching back installs the reviewed shared config, not an
            // unreviewed edit from the source.
            convert(h, config)
        } else {
            super::translate(h, item)
        }
    }
}

#[derive(Default)]
pub struct Links {
    pub add: BTreeSet<String>,
    pub remove: BTreeSet<String>,
}

pub fn plan(
    state: &State,
    mut inventory: Inventory,
    id: &str,
    mode: Mode,
    idle: u64,
    links: &Links,
    edited: Option<&str>,
) -> Result<Plan> {
    consolidate::include_missing(&mut inventory, &state.sharing);
    let inv = &inventory;
    let item = consolidate::source(inv, id)?;
    let members = consolidate::members(state, inv, item, links, mode)?;
    let mut ids: BTreeSet<_> = members.keys().cloned().collect();
    ids.insert(id.to_owned());
    // Reconcile removed entries too, so their native files are restored
    // from receipts and their managed destinations stop using the wrapper.
    ids.extend(links.remove.iter().cloned());
    let removed = links
        .remove
        .iter()
        .map(|other| &state.sharing[id].members[other]);
    let mut paths = BTreeMap::new();
    for member in members.values().chain(removed.clone()) {
        if let Some(h) = &member.standalone {
            paths.insert(member.path.clone(), h.clone());
        }
    }
    ensure!(
        (1..=86400).contains(&idle),
        "Use an idle timeout of 1 to 86400 seconds"
    );
    let mut registry = state.sharing.clone();
    registry.retain(|id, _| !links.add.contains(id));
    let what = match members.len() {
        0 | 1 => item.name.clone(),
        count => format!("{count} entries"),
    };
    let mut changes = vec![match mode {
        Mode::Dedicated if members.len() > 1 => {
            format!("Separate {what} and restore their commands")
        }
        Mode::Dedicated => format!("Stop sharing {what}"),
        Mode::Project => format!("Share {what} per project"),
        Mode::Global => format!("Share {what} across all projects"),
    }];
    for member in removed {
        changes.push(format!(
            "Unlink · {} in {}",
            member.name,
            member.path.display()
        ));
    }
    if !links.remove.is_empty() {
        changes.push("Unlinked native entries return to their original commands. Managed copies use the last shared config independently.".into());
    }
    let (mut projects, mut library) = (BTreeSet::new(), BTreeSet::new());
    for (id, member) in &members {
        let entry = consolidate::source(inv, id).ok();
        let action = match &member.standalone {
            Some(_) if mode == Mode::Dedicated => "Restore",
            Some(_) => "Connect",
            None if members.len() == 1 => continue,
            // Its file is in RigRune's own folder, so the name says more.
            None if entry.is_some_and(|item| item.scope == "Source") => {
                library.insert(&member.name);
                continue;
            }
            None if entry.is_some_and(|item| item.scope == "Paused") => "Stays off",
            None => "Managed deployments",
        };
        changes.push(format!(
            "{action} · {} in {}",
            member.name,
            member.path.display()
        ));
        if member.standalone.is_some() && entry.is_some_and(|item| item.scope == "Project") {
            projects.insert(&member.path);
        }
    }
    changes.extend(library.into_iter().map(|name| match mode {
        Mode::Dedicated => format!("Deployments of {name} from the library start their own copies"),
        _ => format!("Deployments of {name} from the library connect to the same server"),
    }));
    if mode != Mode::Dedicated {
        changes.extend(projects.into_iter().map(|path| {
            format!(
                "{} belongs to a project. The connection only works on this computer, so don't commit it",
                path.display()
            )
        }));
    }
    if mode == Mode::Dedicated {
        ensure!(
            edited.is_none(),
            "Share the server before editing its config"
        );
        let shared = registry.remove(id).context("Already dedicated")?;
        // A library definition can't hold values, and deployments would
        // otherwise copy them into every harness's settings.
        if item.scope == "Source"
            && let Ok(config) = shared.config()
            && eligible(item).is_ok_and(|source| identity(&source) == identity(&config))
        {
            let kept = ["env", "cwd"]
                .into_iter()
                .filter(|key| {
                    config.get(key).is_some()
                        && item.server.as_ref().and_then(|s| s.get(key)).is_none()
                })
                .collect::<Vec<_>>();
            ensure!(
                kept.is_empty(),
                "Only the shared config holds this server's {}. Take {} out of the config before switching to Dedicated",
                kept.join(" and "),
                if kept.len() == 1 { "it" } else { "them" }
            );
        }
        if members.values().any(|m| m.standalone.is_some()) {
            changes.push(
                "Entries in harness files return to the text they had before sharing.".into(),
            );
        }
    } else {
        let (text, notes) = build(state, inv, item, &links.add, edited)?;
        let config: Value = serde_json::from_str(&text)?;
        let digest = hash(&text);
        changes.push(
            "Read the command and arguments in each source file first. A shared server runs with your access to files and a limited environment".into(),
        );
        changes.extend(notes);
        let key = hash(serde_json::to_vec(&(id, mode, idle, &digest))?);
        changes.push(format!(
            "Share `{}`. Harnesses get its tools only, and it stops after {idle} seconds without use",
            config["command"].as_str().unwrap_or_default()
        ));
        registry.insert(
            id.into(),
            Shared {
                mode,
                idle,
                key,
                definition: Value::Null,
                digest,
                text: Some(text),
                members,
            },
        );
    }
    let render = Render {
        inventory: inv,
        registry: &registry,
        change: Some(&ids),
        restore: state.sharing.get(id).and_then(|s| s.config().ok()),
        renewing: BTreeSet::new(),
        replacing: vec![],
        originals: None,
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
        let claims = state
            .assignments
            .iter()
            .filter_map(|a| a.claims.get(path))
            .flatten()
            .collect();
        match super::reconcile(path, harness, receipt, claims, &render) {
            Ok(change) => {
                // The entries of this file are listed above.
                let listed = format!("Update MCP entries · {}", path.display());
                changes.extend(change.message.filter(|message| *message != listed));
                changes.extend(change.notes);
                fingerprints.extend(change.fingerprints);
                operations.extend(change.op);
            }
            Err(e) => blocked.push(format!("{} · {e}", path.display())),
        }
    }
    if paths.is_empty() {
        changes.push("No harness uses this server yet. This applies when you deploy it".into());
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
        ..Default::default()
    })
}

/// One config from the chosen entry and its matches. The chosen entry's
/// values win. Variables only one entry sets are added. An edited config
/// replaces all of it. Notes name variables but never show their values.
fn build(
    state: &State,
    inv: &Inventory,
    item: &Resource,
    others: &BTreeSet<String>,
    edited: Option<&str>,
) -> Result<(String, Vec<String>)> {
    let previous = state.sharing.get(&item.id);
    let mut notes = vec![];
    if let Some(text) = edited {
        store::parse(text)?;
        notes.push("Use the edited shared config".into());
        return Ok((text.to_owned(), notes));
    }
    let source = eligible(item);
    let mut config = match previous.map(Shared::config) {
        Some(Ok(mut config)) => {
            // Keep edits to the environment and folder. Follow a new command.
            if let Ok(source) = &source
                && identity(source) != identity(&config)
            {
                config["command"] = source["command"].clone();
                match source.get("args") {
                    Some(args) => config["args"] = args.clone(),
                    None => {
                        config.as_object_mut().unwrap().remove("args");
                    }
                }
                notes.push(format!(
                    "Use the source's new command `{}`",
                    source["command"].as_str().unwrap_or_default()
                ));
            }
            config
        }
        _ => source?,
    };
    for id in others {
        let other = consolidate::source(inv, id)?;
        // One that is shared already keeps its values in its own config.
        let theirs = match state.sharing.get(id).map(Shared::config) {
            Some(Ok(config)) => config,
            _ => eligible(other)?,
        };
        let place = format!("{} · {}", other.name, other.path.display());
        if let Some(vars) = theirs.get("env").and_then(Value::as_object) {
            let env = config
                .as_object_mut()
                .unwrap()
                .entry("env")
                .or_insert_with(|| json!({}));
            for (name, value) in vars {
                match env.get(name) {
                    None => {
                        env[name] = value.clone();
                        notes.push(format!("Add `{name}` from {place}"));
                    }
                    Some(own) if own != value => notes.push(format!(
                        "`{name}` differs in {place}. The shared config keeps the chosen entry's value"
                    )),
                    _ => {}
                }
            }
        }
        if theirs.get("cwd") != config.get("cwd") && theirs.get("cwd").is_some() {
            notes.push(format!(
                "The working folder differs in {place}. The shared config keeps the chosen entry's folder"
            ));
        }
    }
    let text = match previous.and_then(|p| p.text.as_ref()) {
        Some(text) if serde_json::from_str::<Value>(text).ok().as_ref() == Some(&config) => {
            text.clone()
        }
        _ => serde_json::to_string_pretty(&config)? + "\n",
    };
    if text.contains("${") {
        notes.push(
            "Shared servers don't expand `${...}` variables. Put the value in the shared config instead".into(),
        );
    }
    if config.get("env").is_some() {
        notes.push(
            "Environment values stay in a private file in RigRune's data folder, outside History"
                .into(),
        );
    }
    Ok((text, notes))
}
