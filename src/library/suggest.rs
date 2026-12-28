//! Suggest what in the library suits each project, and give a project a
//! collection of its own with what someone picked.
mod installs;

use super::{
    Library,
    activity::weight::{self, Off},
    projects,
    storage::LockedLibrary,
};
use crate::{
    Catalog, State,
    catalog::renamed,
    deploy::{Ids, Plan, hash, renamed_keys},
    inventory::{self, Inventory, Resource, harnesses, parse_config, read_settings},
    package::directories,
    stack::{self, Candidate, FOLDER, Here, Shelf},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::{Path, PathBuf},
};

/// What a project got through suggestions, so that only what it starts to use
/// later is suggested again.
#[derive(Clone, Serialize, Deserialize, Default)]
pub(crate) struct Suited {
    pub group: String,
    /// The technologies that someone saw suggestions for.
    pub seen: BTreeSet<String>,
    /// The technology that each resource was for, by its ID.
    pub items: BTreeMap<String, String>,
}

pub(crate) type AllSuited = BTreeMap<PathBuf, Suited>;

/// What someone picked for a project.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Choice {
    pub folder: PathBuf,
    pub group: String,
    /// Resources to add, with the technology each is for.
    #[serde(default)]
    pub add: BTreeMap<String, String>,
    #[serde(default)]
    pub remove: BTreeSet<String>,
    #[serde(default)]
    pub seen: BTreeSet<String>,
}

pub(crate) fn rename(all: &mut AllSuited, from: &str, to: &str) {
    for suited in all.values_mut() {
        suited.group = renamed(&suited.group, from, to);
    }
}

pub(crate) fn rekey(all: &mut AllSuited, ids: &Ids) {
    for suited in all.values_mut() {
        renamed_keys(&mut suited.items, ids);
    }
}

/// Forget projects and collections that are gone.
pub(super) fn prune(all: &mut AllSuited, catalog: &Catalog) {
    all.retain(|folder, suited| {
        catalog.projects.contains(folder) && catalog.groups.contains(&suited.group)
    });
}

/// Files and folders that say which harness people use in a project.
const SIGNS: [(&str, &[&str]); 9] = [
    ("Codex", &[".codex"]),
    ("Claude Code", &[".claude", "CLAUDE.md", ".mcp.json"]),
    (
        "OpenCode",
        &[".opencode", "opencode.json", "opencode.jsonc"],
    ),
    ("Kiro", &[".kiro"]),
    (
        "GitHub Copilot",
        &[
            ".github/copilot-instructions.md",
            ".github/instructions",
            ".github/skills",
            ".github/agents",
        ],
    ),
    ("Kilo Code", &[".kilo", ".kilocode"]),
    ("Gemini CLI", &[".gemini", "GEMINI.md"]),
    ("Cursor", &[".cursor", ".cursorrules"]),
    ("Grok", &[".grok"]),
];

/// The harnesses that people use, in the order they are listed.
struct Harnesses {
    ready: Vec<&'static str>,
    /// Folders that each one keeps a record of.
    worked: Vec<(&'static str, BTreeSet<PathBuf>)>,
}

impl Harnesses {
    fn new(home: &Path, catalog: &Catalog) -> Self {
        let names = harnesses().into_iter().map(|h| h.name);
        let ready = names.filter(|name| crate::permissions::ready(home, catalog, name));
        let claude = parse_config(&catalog.at_home(home, ".claude.json")).unwrap_or_default();
        let claude = claude["projects"].as_object().into_iter().flatten();
        let codex = catalog.resolve_path(home, false, ".codex/config.toml");
        let codex = read_settings(&codex).unwrap_or_default();
        let codex = toml::from_str::<toml::Table>(&codex).unwrap_or_default();
        let codex = codex.get("projects").and_then(toml::Value::as_table);
        let codex = codex.into_iter().flatten();
        Self {
            ready: ready.collect(),
            worked: vec![
                ("Claude Code", claude.map(|(path, _)| path.into()).collect()),
                ("Codex", codex.map(|(path, _)| path.into()).collect()),
            ],
        }
    }

    /// The ones to deploy to in this project.
    fn at(&self, state: &State, folder: &Path) -> Vec<&'static str> {
        let deployed = |project: Option<&Path>| {
            let all = state.assignments.iter();
            let here = all.filter(|a| project.is_none() || a.target.project.as_deref() == project);
            let names = here.map(|a| a.target.harness.as_str());
            names.collect::<BTreeSet<_>>()
        };
        let here = deployed(Some(folder));
        let signs = SIGNS.iter().filter(|(_, signs)| {
            let mut signs = signs.iter();
            signs.any(|sign| folder.join(sign).exists())
        });
        let worked = self.worked.iter().filter(|(_, all)| all.contains(folder));
        let mut used = signs.map(|(name, _)| *name).collect::<BTreeSet<_>>();
        used.extend(worked.map(|(name, _)| *name));
        let pick = |names: &dyn Fn(&str) -> bool| {
            let ready = self.ready.iter().filter(|name| names(name));
            ready.copied().collect::<Vec<_>>()
        };
        if !here.is_empty() {
            let all = harnesses().into_iter().map(|h| h.name);
            return all.filter(|name| here.contains(name)).collect();
        }
        let used = pick(&|name| used.contains(name));
        if !used.is_empty() {
            return used;
        }
        let elsewhere = deployed(None);
        let used = pick(&|name| elsewhere.contains(name));
        if used.is_empty() {
            self.ready.clone()
        } else {
            used
        }
    }
}

/// Who reads a resource of each kind and name, by where it is.
struct Readers<'a>(HashMap<(&'static str, String), Vec<Read<'a>>>);
/// A location and the harnesses that read it.
type Read<'a> = (&'a str, &'a [&'static str]);

impl<'a> Readers<'a> {
    fn new(inv: &'a Inventory) -> Self {
        let mut all = HashMap::<_, Vec<_>>::new();
        for item in &inv.items {
            for (place, names) in &item.locations {
                if !matches!(place.as_str(), "Source" | "Managed" | "Paused") {
                    let key = (item.kind, item.name.to_lowercase());
                    all.entry(key).or_default().push((&**place, &**names));
                }
            }
        }
        Self(all)
    }

    fn of(&self, item: &Resource, folder: &str) -> BTreeSet<&'static str> {
        let places = self.0.get(&(item.kind, item.name.to_lowercase()));
        let places = places.into_iter().flatten();
        let places = places.filter(|(place, _)| *place == "Home" || *place == folder);
        places.flat_map(|(_, names)| *names).copied().collect()
    }
}

/// A folder's name as a collection can have it.
fn plain(folder: &Path) -> String {
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    let name = name.chars().filter(|c| !c.is_control()).take(60);
    let name = name.collect::<String>();
    match name.trim() {
        "" => "Project".into(),
        name => name.into(),
    }
}

/// The collection for each project: the one it has, or a new name.
fn groups(state: &State, folders: &[PathBuf]) -> Vec<String> {
    let has = |group: &String| state.catalog.groups.contains(group);
    let mut names = vec![];
    for folder in folders {
        let own = state.suited.get(folder).map(|suited| &suited.group);
        let file = state.setups.get(folder).map(|setup| &setup.group);
        if let Some(group) = own.or(file).filter(|group| has(group)) {
            names.push(group.clone());
            continue;
        }
        let taken = |name: &String| {
            let mut others = state.suited.iter();
            names.contains(name)
                || others
                    .any(|(path, suited)| suited.group == *name && path != folder && path.exists())
        };
        let name = format!("{FOLDER}/{}", plain(folder));
        let above = folder.parent().map(plain).unwrap_or_default();
        let longer = format!("{name} ({above})");
        let mut found = if taken(&name) { longer.clone() } else { name };
        let mut n = 2;
        while taken(&found) {
            found = format!("{longer} {n}");
            n += 1;
        }
        names.push(found);
    }
    names
}

/// What the report says about one resource.
fn shown(
    one: &Candidate,
    tokens: &BTreeMap<&'static str, u64>,
    have: &BTreeSet<&'static str>,
) -> Value {
    json!({
        "id": one.item.id,
        "kind": one.item.kind,
        "name": one.item.name,
        "description": directories::clip(&one.item.description, 240),
        "collection": one.group,
        "from": one.repo,
        "installs": (one.installs > 0).then_some(one.installs),
        "tokens": tokens,
        "have": have,
    })
}

impl Library {
    /// Read projects and compare them with the library. This takes a moment,
    /// so the library is only locked to scan it.
    pub(super) fn suggest(&self, folders: Option<Vec<PathBuf>>, online: bool) -> Result<Value> {
        let (inv, state) = {
            let state = LockedLibrary::open(&self.root)?.state;
            (inventory::scan_state(&self.home, &state), state)
        };
        let (home, catalog) = (&self.home, &state.catalog);
        let folders = match folders {
            Some(folders) => {
                let real = folders.iter().map(|folder| place(home, folder));
                real.collect::<Result<Vec<_>>>()?
            }
            None => {
                let known = catalog.projects.iter().filter(|path| path.is_dir());
                let mut all = known.cloned().collect::<Vec<_>>();
                all.extend(projects::suggested(home, catalog));
                all
            }
        };
        let shelf = Shelf::new(catalog, &inv);
        let stacks = crate::system::each(&folders, |folder| stack::read(folder));
        let found = crate::system::each(&stacks, |stack| shelf.about(stack));
        let allowed = self.preferences(None)?["discover:skills.sh"] != false;
        let names = found.iter().flat_map(|found| stack::contested(found));
        let (popular, waiting) = installs::look(&self.root, names, online && allowed);
        let harnesses = Harnesses::new(home, catalog);
        let readers = Readers::new(&inv);
        let members = catalog.resolve(&inv, home)?;
        let groups = groups(&state, &folders);
        // The same ones come up in many projects. Each is read once.
        let all = found.iter().flatten().map(|one| (&one.item.id, one.item));
        let mut all = all.collect::<BTreeMap<_, _>>();
        let by_id = inv.items.iter().map(|item| (&item.id, item));
        let by_id = by_id.collect::<HashMap<_, _>>();
        for group in &groups {
            let ids = members.get(group).into_iter().flat_map(BTreeMap::keys);
            all.extend(ids.filter_map(|id| by_id.get(id).map(|item| (&item.id, *item))));
        }
        let all = all.into_iter().collect::<Vec<_>>();
        let off = Off::read(home, catalog);
        let every = harnesses_names();
        let tokens = crate::system::each(&all, |(id, item)| {
            let text = weight::text(item);
            let fields = weight::fields(item, &text);
            let deployed = Resource {
                path: home.join(".agents/skills").join(&item.name),
                readers: every.clone(),
                ..(*item).clone()
            };
            let tokens = weight::tokens(home, &deployed, &text, &fields, &off);
            ((*id).clone(), tokens)
        });
        let tokens = tokens.into_iter().collect::<HashMap<_, _>>();

        let mut offers = vec![];
        for ((folder, group), (stack, found)) in
            (folders.iter().zip(&groups)).zip(stacks.iter().zip(found))
        {
            let used = harnesses.at(&state, folder);
            let at = folder.display().to_string();
            let own = members.get(group);
            let suited = state.suited.get(folder).filter(|s| s.group == *group);
            let here = Here {
                own: &|item| own.is_some_and(|own| own.contains_key(&item.id)),
                loads: &|item| {
                    let have = readers.of(item, &at);
                    !used.is_empty() && used.iter().all(|name| have.contains(name))
                },
                // Only a person starts these in Claude Code.
                manual: &|item| {
                    item.kind == "Skill" && !tokens[&item.id].contains_key("Claude Code")
                },
                asked: &|term| suited.is_some_and(|suited| suited.seen.contains(term)),
            };
            let chosen = stack::choose(stack, found, &popular, &here);
            offers.push((used.clone(), chosen));
        }

        let mut rows = vec![];
        for (at, (used, offers)) in offers.iter().enumerate() {
            let (folder, group) = (&folders[at], &groups[at]);
            let place = folder.display().to_string();
            let suited = state.suited.get(folder).filter(|s| s.group == *group);
            let technologies = offers.iter().map(|offer| {
                let items = offer.items.iter().map(|one| {
                    let have = readers.of(one.item, &place);
                    shown(one, &tokens[&one.item.id], &have)
                });
                json!({
                    "name": offer.tech,
                    "term": offer.term,
                    "what": offer.what,
                    "file": offer.file,
                    "pick": offer.pick.map(|at| &offer.items[at].item.id),
                    "seen": suited.is_some_and(|suited| suited.seen.contains(&offer.term)),
                    "items": items.collect::<Vec<_>>(),
                })
            });
            let members = members.get(group).into_iter().flatten();
            let members = members.filter_map(|(id, why)| {
                let item = by_id.get(id)?;
                let term = suited.and_then(|suited| suited.items.get(id));
                let gone = term.filter(|term| !offers.iter().any(|offer| offer.term == **term));
                Some(json!({
                    "id": id,
                    "kind": item.kind,
                    "name": item.name,
                    "description": directories::clip(&item.description, 240),
                    "tokens": tokens.get(id),
                    // Another collection or a filter brings the others in.
                    "own": why.contains("Direct"),
                    "gone": gone,
                }))
            });
            rows.push(json!({
                "folder": folder,
                "group": group,
                "exists": catalog.groups.contains(group),
                "known": catalog.projects.contains(folder),
                "reviewed": suited.is_some(),
                "harnesses": used,
                "technologies": technologies.collect::<Vec<_>>(),
                "members": members.collect::<Vec<_>>(),
            }));
        }
        Ok(json!({
            "version": state.version,
            "projects": rows,
            // Technologies that skills.sh can still say something about.
            "waiting": if allowed { waiting } else { 0 },
        }))
    }
}

fn harnesses_names() -> Vec<&'static str> {
    harnesses().into_iter().map(|h| h.name).collect()
}

/// A folder that can be a project.
fn place(home: &Path, folder: &Path) -> Result<PathBuf> {
    ensure!(folder.is_dir(), "There is no folder {}", folder.display());
    let real = folder.canonicalize()?;
    ensure!(
        real != home && real != Path::new("/"),
        "Choose the folder of a project"
    );
    Ok(real)
}

/// Give the projects their collections. This changes the state in memory, for
/// the plan to deploy them. Applying that plan saves it.
pub(super) fn arrange(
    home: &Path,
    state: &mut State,
    inv: &Inventory,
    choices: &[Choice],
) -> Result<Plan> {
    let mut plan = Plan::default();
    let before = state.catalog.groups.clone();
    let name = |id: &String| {
        let item = inv.items.iter().find(|item| item.id == *id);
        item.map(|item| item.name.clone())
    };
    for choice in choices {
        let folder = place(home, &choice.folder)?;
        ensure!(folder == choice.folder, "Use the project's real folder");
        let group = &choice.group;
        ensure!(
            group.len() <= 180 && group.split('/').all(|p| !p.is_empty() && p == p.trim()),
            "Use a name or Parent/Child"
        );
        let mut added = vec![];
        for id in choice.add.keys() {
            added.push(name(id).context("Resource unavailable. Look for suggestions again.")?);
        }
        let catalog = &mut state.catalog;
        catalog.add_group(group);
        catalog.projects.insert(folder.clone());
        for id in choice.add.keys().chain(&choice.remove) {
            let labels = catalog.labels.get(id).cloned();
            plan.relabeled.entry(id.clone()).or_insert(labels);
            let own = &mut catalog.labels.entry(id.clone()).or_default().groups;
            match choice.add.contains_key(id) {
                true => own.insert(group.clone()),
                false => own.remove(group),
            };
        }
        let suited = state.suited.get(&folder).cloned();
        plan.suited.insert(folder.clone(), suited.clone());
        let mut suited = suited.filter(|s| s.group == *group).unwrap_or_default();
        suited.group.clone_from(group);
        suited.seen.extend(choice.seen.iter().cloned());
        suited.items.retain(|id, _| !choice.remove.contains(id));
        suited.items.extend(choice.add.clone());
        state.suited.insert(folder, suited);
        let removed = choice.remove.iter().filter_map(name).collect::<Vec<_>>();
        for (mut names, change) in [(added, "gets"), (removed, "loses")] {
            names.sort_by_key(|name| name.to_lowercase());
            if !names.is_empty() {
                let names = names.join(", ");
                plan.changes
                    .push(format!("Collection · {group} {change} {names}"));
            }
        }
    }
    plan.grouped = &state.catalog.groups - &before;
    Ok(plan)
}

/// Put what `arrange` did in front of the plan that deploys it.
pub(super) fn join(first: Plan, mut plan: Plan, choices: &[Choice]) -> Result<Plan> {
    plan.changes.splice(..0, first.changes);
    plan.relabeled = first.relabeled;
    plan.grouped = first.grouped;
    plan.suited = first.suited;
    plan.review = hash(serde_json::to_vec(&("projects", &plan.review, choices))?);
    Ok(plan)
}

pub(super) fn title(state: &State, choices: &[Choice]) -> String {
    match choices {
        [one] => {
            let name = plain(&one.folder);
            match state.suited.contains_key(&one.folder) {
                true => format!("Update what {name} has"),
                false => format!("Set up {name}"),
            }
        }
        many => format!("Set up {} projects", many.len()),
    }
}
