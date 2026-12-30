//! Combine physical scans with managed resources and assignment visibility.
mod config;
pub(crate) mod harnesses;
pub mod links;
mod locations;
mod skills;

use crate::{Catalog, State, catalog::roots::follows, deploy::Owned};
use anyhow::{Result, ensure};
pub(crate) use config::{container, plugin_paths, read_bytes, read_up_to};
pub use config::{parse_config, parse_text, read_text};
pub use harnesses::{harnesses, readers, skill_folders};
pub use links::read_settings;
use locations::Scope;
pub use locations::home_readers;
use serde::Serialize;
use serde_json::Value;
pub(crate) use skills::declared_name;
use skills::description;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::OnceLock,
};

/// Why a file or folder isn't read, for the scan's warnings.
pub(crate) const LINKED: &str = "linked, so RigRune neither reads nor changes it";

#[derive(Serialize, Clone)]
pub struct Resource {
    pub id: String,
    pub name: String,
    pub kind: &'static str,
    pub path: PathBuf,
    pub links: Vec<PathBuf>,
    pub locations: BTreeMap<String, Vec<&'static str>>,
    pub readers: Vec<&'static str>,
    pub scope: String,
    pub description: String,
    #[serde(skip)]
    pub server: Option<Value>,
    #[serde(skip)]
    pub hook: Option<crate::hooks::Hook>,
}

#[derive(Default, Serialize)]
pub struct Inventory {
    pub items: Vec<Resource>,
    // Permission rules use the declared name even when its folder differs.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub declared_names: BTreeMap<String, String>,
    pub warnings: Vec<String>,
    /// Settings files that are links, with the file each leads to.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub linked: BTreeMap<PathBuf, PathBuf>,
    /// Entries of shared MCP servers, with the ID of the server each uses.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub shared: BTreeMap<String, String>,
    /// The full path that each MCP server starts from, where no such program
    /// is on this computer.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub missing: BTreeMap<String, String>,
    /// The harness of each settings file with MCP servers.
    #[serde(skip)]
    pub settings: BTreeMap<PathBuf, &'static str>,
    #[serde(skip)]
    pub imports: crate::compat::Imports,
    /// Skill permission rules from each harness's own settings.
    #[serde(skip)]
    pub skill_rules: Vec<(&'static str, crate::compat::Rules)>,
    /// Usual places of folders that only their own harness still finds.
    #[serde(skip)]
    moved: Vec<String>,
    #[serde(skip)]
    pending_links: BTreeMap<PathBuf, skills::Link>,
    /// Where each ID is in `items`, once something looks for one.
    #[serde(skip)]
    places: OnceLock<HashMap<String, usize>>,
}

impl Resource {
    pub(crate) fn add_location(&mut self, location: &str, readers: &[&'static str]) {
        let names = self.locations.entry(location.to_owned()).or_default();
        for &reader in readers {
            if !names.contains(&reader) {
                names.push(reader);
            }
            if !self.readers.contains(&reader) {
                self.readers.push(reader);
            }
        }
    }
}

impl Inventory {
    pub fn find(&self, id: &str) -> Option<&Resource> {
        let places = self.places.get_or_init(|| {
            let items = self.items.iter().enumerate();
            items.map(|(at, item)| (item.id.clone(), at)).collect()
        });
        let item = places.get(id).and_then(|at| self.items.get(*at));
        item.filter(|item| item.id == id)
            // They can be from before the list changed.
            .or_else(|| self.items.iter().find(|item| item.id == id))
    }

    pub fn readers(&self, path: &str, project: bool) -> Vec<&'static str> {
        let mut names = readers(path, project);
        names.retain(|h| !self.imports.ignores(h, path) && (project || self.finds(path, h)));
        names
    }

    /// Whether a harness looks where this folder of Home is now.
    pub fn finds(&self, folder: &str, harness: &str) -> bool {
        let mut moved = self.moved.iter();
        moved.all(|key| !Path::new(folder).starts_with(key) || follows(key, harness))
    }

    /// Drop harnesses whose settings deny a skill by name, such as the rules
    /// the OpenCode and Kilo Code switches write.
    fn hide_denied(&mut self, catalog: &Catalog) {
        let local = catalog
            .projects
            .iter()
            .filter_map(|path| {
                let rules = crate::compat::project_rules(path);
                (!rules.is_empty()).then_some((path.to_str()?, rules))
            })
            .collect::<BTreeMap<_, _>>();
        if self.skill_rules.is_empty() && local.is_empty() {
            return;
        }
        for item in self.items.iter_mut().filter(|i| i.kind == "Skill") {
            let name = self.declared_names.get(&item.id).unwrap_or(&item.name);
            for (location, names) in &mut item.locations {
                names.retain(|h| {
                    let denied = local
                        .get(location.as_str())
                        .into_iter()
                        .flatten()
                        .chain(&self.skill_rules)
                        .filter(|(reader, _)| reader == h)
                        .find_map(|(_, rules)| crate::compat::decision(rules, name));
                    denied != Some(true)
                });
            }
            // Keep a reader in the aggregate if any location still permits it.
            item.readers
                .retain(|h| item.locations.values().any(|names| names.contains(h)));
        }
    }

    /// Add what is in a folder, or a warning about why it can't be read.
    fn look(&mut self, catalog: &Catalog, base: &Path, scope: Scope) {
        if let Err(e) = self.inspect(catalog, base, scope) {
            self.warnings.push(format!("{} · {e}", base.display()))
        }
    }

    pub fn single(item: Resource) -> Self {
        Self {
            items: vec![item],
            ..Default::default()
        }
    }
}

fn collect(home: &Path, catalog: &Catalog) -> Inventory {
    let mut inventory = Inventory {
        imports: crate::compat::Imports::load(home, catalog),
        skill_rules: crate::compat::skill_rules(home, catalog),
        moved: catalog.moved(home).map(|(key, _)| key.to_owned()).collect(),
        ..Default::default()
    };
    for root in catalog.roots.values() {
        if !crate::catalog::roots::available(root) {
            inventory.warnings.push(format!(
                "{} · custom root unavailable or linked",
                root.display()
            ));
        }
    }
    let mut roots = vec![(home, Scope::Home)];
    roots.extend(
        catalog
            .projects
            .iter()
            .map(|p| (p.as_path(), Scope::Project)),
    );
    for (base, scope) in roots {
        inventory.look(catalog, base, scope);
    }
    // A large library has over a thousand of these, and none needs another.
    let sources = catalog.sources.iter().collect::<Vec<_>>();
    let parts = sources.chunks(16).collect::<Vec<_>>();
    let found = crate::system::each(&parts, |sources| {
        let mut part = Inventory {
            imports: inventory.imports.clone(),
            moved: inventory.moved.clone(),
            ..Default::default()
        };
        for base in *sources {
            part.look(catalog, base, Scope::Source);
        }
        part
    });
    for part in found {
        inventory.items.extend(part.items);
        inventory.declared_names.extend(part.declared_names);
        inventory.warnings.extend(part.warnings);
        inventory.linked.extend(part.linked);
        inventory.pending_links.extend(part.pending_links);
    }
    // Several readers can report the same file.
    let mut seen = std::collections::BTreeSet::new();
    inventory.warnings.retain(|w| seen.insert(w.clone()));
    inventory.items.sort_by(|a, b| a.id.cmp(&b.id));
    inventory.items.dedup_by(|a, b| a.id == b.id);
    inventory.items.sort_by_cached_key(alphabetical);
    inventory
}

#[cfg(test)]
pub fn scan(home: &Path, catalog: &Catalog) -> Inventory {
    let mut inv = collect(home, catalog);
    inv.resolve_links(home, &catalog.sources);
    inv.hide_denied(catalog);
    inv
}

pub fn scan_state(home: &Path, state: &State) -> Inventory {
    let mut inv = collect(home, &state.catalog);
    // Hooks RigRune wrote read back as hooks of the file's own harness.
    // Keep only the bindings someone else wrote.
    for item in &mut inv.items {
        crate::mcp::shared::original(item, state);
        if item.hook.is_none() {
            continue;
        }
        let (Some(hook), Some(Owned::Patch { hooks: entries, .. } | Owned::Hooks { entries, .. })) =
            (&mut item.hook, state.owned.get(&item.path))
        else {
            continue;
        };
        let written =
            crate::hooks::commands(&entries.values().flatten().cloned().collect::<Vec<_>>());
        hook.bindings.retain(|b| !written.contains(&b.command));
        item.description = hook.describe();
    }
    let server = |i: &Resource, entries: &BTreeMap<String, String>| {
        entries
            .values()
            .any(|name| i.kind == "MCP" && name == &i.name)
    };
    // An updated import leaves its old folder on disk, where deployed links
    // lead until their next update. The library lists the new one.
    let claimed = state
        .assignments
        .iter()
        .flat_map(|a| a.claims.values().flatten())
        .collect::<BTreeSet<_>>();
    let superseded = state
        .owned
        .values()
        .filter_map(|receipt| match receipt {
            Owned::Link(source) => Some(source),
            _ => None,
        })
        .filter(|source| {
            !source
                .ancestors()
                .any(|at| state.catalog.sources.contains(at))
        })
        .collect::<HashSet<_>>();
    // Paths compare part by part, which adds up over thousands of resources.
    let owned = state.owned.iter().collect::<HashMap<_, _>>();
    // Someone installed a skill again that RigRune had moved to its library.
    let returned = |path: &Path| {
        !state.owned.contains_key(path)
            && std::fs::symlink_metadata(path.join("SKILL.md")).is_ok_and(|meta| meta.is_file())
    };
    let empty = |i: &Resource| i.hook.as_ref().is_some_and(|h| h.bindings.is_empty());
    inv.items.retain(|i| {
        (!state.managed.contains_key(&i.path) || returned(&i.path))
            && !empty(i)
            && (claimed.contains(&i.id) || !superseded.contains(&i.path))
            && match owned.get(&i.path) {
                // One that someone edited is theirs again.
                Some(
                    receipt @ (Owned::Patch { entries, .. }
                    | Owned::Native {
                        imports: entries, ..
                    }),
                ) => {
                    !server(i, entries)
                        || i.server
                            .as_ref()
                            .is_some_and(|s| crate::mcp::edited(receipt, &i.name, s))
                }
                Some(Owned::Hooks { .. }) | None => true,
                _ => false,
            }
    });
    for (path, receipt) in &state.owned {
        if let Owned::Native {
            entries, paused, ..
        } = receipt
        {
            for (id, name) in entries {
                if paused.contains(name) && !inv.items.iter().any(|r| &r.id == id) {
                    let h = inv.settings.get(path).copied();
                    let server = crate::mcp::paused(state, h, path, id, name);
                    // The others that use a shared server still do.
                    let description = match crate::mcp::shared::lookup(&state.sharing, id) {
                        Some(_) => "",
                        None => {
                            "Disabled in this file. Re-enable the collection to restore this entry."
                        }
                    };
                    inv.items.push(Resource {
                        links: vec![],
                        locations: BTreeMap::new(),
                        id: id.clone(),
                        name: name.clone(),
                        kind: "MCP",
                        path: path.clone(),
                        readers: vec!["Library"],
                        scope: "Paused".into(),
                        description: description.into(),
                        server: Some(server.unwrap_or_default()),
                        hook: None,
                    })
                }
            }
        }
    }
    for (original, path) in &state.managed {
        match read_text(&path.join("SKILL.md")) {
            Ok(text) => {
                let id = if returned(original) { path } else { original };
                let id = id.to_string_lossy().to_string();
                if let Some(alias) = declared_name(&text) {
                    inv.declared_names.insert(id.clone(), alias.to_owned());
                }
                inv.items.push(Resource {
                    links: vec![],
                    locations: BTreeMap::new(),
                    id,
                    name: original
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string(),
                    kind: "Skill",
                    path: path.clone(),
                    scope: "Managed".into(),
                    readers: vec!["Library"],
                    description: description(&text),
                    server: None,
                    hook: None,
                })
            }
            Err(_) => inv
                .warnings
                .push(format!("Missing managed skill · {}", path.display())),
        }
    }
    for item in inv.items.iter().filter(|item| item.kind == "MCP") {
        if let Some((server, _)) = crate::mcp::shared::group(&state.sharing, &item.id) {
            inv.shared.insert(item.id.clone(), server.clone());
        }
        if let Some(path) = item.server.as_ref().and_then(crate::mcp::missing) {
            inv.missing.insert(item.id.clone(), path.into());
        }
    }
    for item in &mut inv.items {
        if item.locations.is_empty() {
            item.locations
                .insert(item.scope.clone(), item.readers.clone());
        }
    }
    inv.resolve_links(home, &state.catalog.sources);
    add_assignment_readers(&mut inv, home, state);
    inv.hide_denied(&state.catalog);
    inv.items.sort_by_cached_key(alphabetical);
    inv
}

/// `.mcp.json` sorts under M, so a settings file doesn't start every list.
/// Agents and commands are shown without the ending of their file.
fn alphabetical(item: &Resource) -> String {
    let name = item.name.trim_start_matches('.').to_lowercase();
    match item.kind {
        "Agent" | "Command" => name.split('.').next().unwrap_or_default().into(),
        _ => name,
    }
}

fn add_assignment_readers(inv: &mut Inventory, home: &Path, state: &State) {
    // Pair each reader with its scope. A source assigned to two projects
    // can have a different set of consumers in each.
    let mut by_id = inv
        .items
        .iter_mut()
        .map(|r| (r.id.clone(), r))
        .collect::<HashMap<_, _>>();
    let supported = harnesses();
    for a in &state.assignments {
        let Some(h) = supported.iter().find(|h| h.name == a.target.harness) else {
            continue;
        };
        let location = a
            .target
            .project
            .as_deref()
            .and_then(Path::to_str)
            .unwrap_or("Home");
        let project = a.target.project.is_some();
        let folder = if project { h.project } else { h.user };
        let mut skill_readers = readers(folder, project);
        skill_readers.retain(|r| !inv.imports.ignores(r, folder));
        for (path, ids) in &a.claims {
            for id in ids {
                if let Some(item) = by_id.get_mut(id) {
                    let mut names = match item.kind {
                        "Skill" => skill_readers.clone(),
                        "MCP" => config::mcp_readers(h.name, project),
                        "Hook" => crate::hooks::file_readers(h.name, path, project),
                        crate::native::instructions::KIND => {
                            let root = a.target.project.as_deref().unwrap_or(home);
                            crate::native::instructions::readers(
                                &state.catalog,
                                root,
                                project,
                                path,
                            )
                        }
                        kind => crate::native::native_readers(
                            kind,
                            h.name,
                            project,
                            path.extension().is_some_and(|e| e == "md"),
                        ),
                    };
                    // Several tools share one instructions file. The first owns it.
                    let owner = match item.kind {
                        crate::native::instructions::KIND => {
                            names.first().copied().unwrap_or(h.name)
                        }
                        _ => h.name,
                    };
                    inv.imports.filter(owner, item.kind, project, &mut names);
                    names.retain(|h| state.catalog.reaches(home, path, h));
                    item.add_location(location, &names);
                }
            }
        }
    }
}

pub fn scan_source(path: &Path) -> Result<Inventory> {
    let mut inv = Inventory::default();
    inv.inspect(&Catalog::default(), path, Scope::Source)?;
    inv.resolve_links(path, &Default::default());
    ensure!(inv.warnings.is_empty(), "Source has scan warnings");
    Ok(inv)
}
