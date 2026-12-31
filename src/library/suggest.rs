//! Suggest what suits each project and what suits any of them, and say what
//! collections take up in a session.
use super::{
    Library, accounts,
    activity::weight::{self, Off},
    projects,
    storage::LockedLibrary,
};
use crate::{
    Catalog, State,
    deploy::Assignment,
    inventory::{Inventory, Resource, harnesses, parse_config, read_settings},
    stack::{self, Fit, Found, Here, Level, Shelf},
};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::{Path, PathBuf},
};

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

    /// The ones to deploy to in this project, or in Home.
    fn at(&self, state: &State, folder: Option<&Path>) -> Vec<&'static str> {
        let all = || state.assignments.iter();
        let here = all().filter(|a| a.target.project.as_deref() == folder);
        let here = here.map(|a| a.target.harness.as_str());
        let here = here.collect::<BTreeSet<_>>();
        let signs = SIGNS.iter().filter(|(_, signs)| {
            let mut signs = signs.iter();
            signs.any(|sign| folder.is_some_and(|folder| folder.join(sign).exists()))
        });
        let worked = self.worked.iter();
        let worked = worked.filter(|(_, all)| folder.is_some_and(|folder| all.contains(folder)));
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
        let elsewhere = all().map(|a| a.target.harness.as_str());
        let elsewhere = elsewhere.collect::<BTreeSet<_>>();
        let used = pick(&|name| elsewhere.contains(name));
        if used.is_empty() {
            self.ready.clone()
        } else {
            used
        }
    }
}

/// About how many tokens each resource takes in the harnesses that list it.
type Tokens = BTreeMap<String, BTreeMap<&'static str, u64>>;

/// Weigh resources as if every harness had them.
fn weigh(home: &Path, catalog: &Catalog, inv: &Inventory, ids: &BTreeSet<&str>) -> Tokens {
    let items = inv.items.iter().filter(|item| ids.contains(&*item.id));
    let items = items.collect::<Vec<_>>();
    let off = Off::read(home, catalog);
    let every = harnesses().into_iter().map(|h| h.name).collect::<Vec<_>>();
    let tokens = crate::system::each(&items, |item| {
        let text = weight::text(item);
        let fields = weight::fields(item, &text);
        let deployed = Resource {
            path: home.join(".agents/skills").join(&item.name),
            readers: every.clone(),
            ..(*item).clone()
        };
        let tokens = weight::tokens(home, &deployed, &text, &fields, &off);
        (item.id.clone(), tokens)
    });
    tokens.into_iter().collect()
}

/// What loads in a project, also from Home.
fn loads<'a>(all: &'a [Assignment], folder: Option<&Path>) -> impl Iterator<Item = &'a Assignment> {
    all.iter().filter(move |a| {
        let place = a.target.project.as_deref();
        place.is_none() || place == folder
    })
}

impl Library {
    /// Read projects, and find what the library has for them and what public
    /// projects like them choose. This takes a moment, so the library is only
    /// locked to scan it.
    pub(super) fn suggest(&self, folders: Option<Vec<PathBuf>>, level: Level) -> Result<Value> {
        let (inv, state) = {
            let state = LockedLibrary::open(&self.root)?.state;
            (self.look(&state), state)
        };
        let allowed = self.preferences(None)?["suggestions:update"] != false;
        let wait = stack::refresh(&self.root, allowed);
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
        let members = catalog.resolve(&inv, home)?;
        // Which resources each deployment has.
        let holds = |a: &Assignment| {
            let without = a.excluded.clone().unwrap_or_default();
            let all = members.get(&a.target.group).into_iter();
            let all = all.flat_map(BTreeMap::keys).map(String::as_str);
            all.filter(move |id| !without.contains(*id))
        };
        let here = |folder: Option<&Path>| {
            let groups = loads(&state.assignments, folder);
            let at = |place: &str| folder.is_some_and(|folder| Path::new(place) == folder);
            let there = inv.items.iter().filter(|item| {
                let mut places = item.locations.keys();
                places.any(|place| place == "Home" || at(place))
            });
            let mut elsewhere = HashMap::new();
            for a in &state.assignments {
                if let Some(other) = a.target.project.as_deref()
                    && Some(other) != folder
                {
                    elsewhere.extend(holds(a).map(|id| (id, other)));
                }
            }
            // With most of a collection there, someone left out the rest.
            let without = loads(&state.assignments, folder).filter_map(|a| {
                let left = a.excluded.as_ref()?;
                (holds(a).count() >= left.len()).then_some(left)
            });
            Here {
                without: without.flatten().map(String::as_str).collect(),
                groups: groups.map(|a| a.target.group.as_str()).collect(),
                names: there.map(|item| (item.kind, &*item.name)).collect(),
                elsewhere,
            }
        };
        let found = crate::system::each(&folders, |folder| {
            let stack = stack::read(folder);
            let found = shelf.suit(&stack, &members, &here(Some(folder)), level);
            (stack, found)
        });
        let everywhere = shelf.everywhere(&here(None), level);
        let ids = |fit: &Fit| {
            let all = members.get(fit.group).into_iter().flat_map(BTreeMap::keys);
            let all = all.map(String::as_str);
            let fits = |id: &&str| fit.only.as_ref().is_none_or(|only| only.contains(id));
            all.filter(fits).collect::<Vec<_>>()
        };
        let all = found.iter().map(|(_, found)| found).chain([&everywhere]);
        let all = all.flat_map(|found| &found.fits);
        let all = all.flat_map(ids).collect::<BTreeSet<_>>();
        let tokens = weigh(home, catalog, &inv, &all);
        let kinds = inv.items.iter().map(|item| (item.id.as_str(), item.kind));
        let kinds = kinds.collect::<HashMap<_, _>>();
        let harnesses = Harnesses::new(home, catalog);
        // Those that have most of it in a project already, or from Home.
        let have = |ids: &[&str], folder: Option<&Path>| {
            let mut found = BTreeMap::<_, BTreeSet<&str>>::new();
            for a in loads(&state.assignments, folder) {
                let some = found.entry(a.target.harness.as_str()).or_default();
                some.extend(holds(a).filter(|id| ids.contains(id)));
            }
            found.retain(|_, some| !some.is_empty() && some.len() * 2 >= ids.len());
            found.into_keys().collect::<BTreeSet<_>>()
        };
        let collection = |fit: &Fit, folder: Option<&Path>| {
            let ids = ids(fit);
            let mut counts = BTreeMap::<_, usize>::new();
            let mut total = BTreeMap::<_, u64>::new();
            for id in &ids {
                *counts.entry(kinds.get(id)).or_default() += 1;
                for (harness, n) in tokens.get(*id).into_iter().flatten() {
                    *total.entry(harness).or_default() += n;
                }
            }
            let counts = counts.into_iter().filter_map(|(kind, n)| Some((*kind?, n)));
            json!({
                "group": fit.group,
                "reasons": fit.reasons,
                "only": fit.only,
                "picks": fit.picks,
                "of": members.get(fit.group).map_or(0, BTreeMap::len),
                "kinds": counts.collect::<BTreeMap<_, _>>(),
                "tokens": total,
                "have": have(&ids, folder),
            })
        };
        let place = |folder: Option<&Path>, found: &Found| {
            let rows = |fits: &[Fit]| {
                let rows = fits.iter().map(|fit| collection(fit, folder));
                rows.collect::<Vec<_>>()
            };
            json!({
                "harnesses": harnesses.at(&state, folder),
                "best": found.best,
                "collections": rows(&found.fits),
                "absent": found.absent,
                "missing": found.missing,
            })
        };
        let rows = folders.iter().zip(&found).map(|(folder, (stack, found))| {
            // The same package can stand for "TanStack" and "TanStack Query".
            let names = stack.techs.iter().filter(|tech| {
                let mut others = stack.techs.iter();
                !others.any(|other| {
                    let rest = other.name.strip_prefix(tech.name);
                    let same = (&other.what, &other.file) == (&tech.what, &tech.file);
                    same && rest.is_some_and(|rest| rest.starts_with(' '))
                })
            });
            let names = names.map(|tech| tech.name);
            let mut seen = BTreeSet::new();
            let mut row = place(Some(folder), found);
            row["folder"] = json!(folder);
            row["known"] = json!(catalog.projects.contains(folder));
            row["technologies"] = names.filter(|name| seen.insert(*name)).collect();
            row
        });
        let installed = accounts::TOOLS.iter();
        let installed = installed.filter(|(_, binary)| accounts::binary(home, binary).is_some());
        if !self.stays {
            wait();
        }
        Ok(json!({
            "version": state.version,
            "level": level,
            // Those that can look for more.
            "installed": installed.map(|(name, _)| *name).collect::<Vec<_>>(),
            "projects": rows.collect::<Vec<_>>(),
            "everywhere": place(None, &everywhere),
        }))
    }

    /// The tokens of everything in some collections, by resource and harness.
    pub(super) fn weigh(&self, groups: &BTreeSet<String>) -> Result<Value> {
        let (inv, state) = {
            let state = LockedLibrary::open(&self.root)?.state;
            (self.look(&state), state)
        };
        let members = state.catalog.resolve(&inv, &self.home)?;
        let ids = groups.iter().filter_map(|group| members.get(group));
        let ids = ids.flat_map(BTreeMap::keys).map(String::as_str);
        let tokens = weigh(&self.home, &state.catalog, &inv, &ids.collect());
        Ok(json!({ "version": state.version, "tokens": tokens }))
    }
}

/// A folder that can be a project.
pub(super) fn place(home: &Path, folder: &Path) -> Result<PathBuf> {
    ensure!(folder.is_dir(), "There is no folder {}", folder.display());
    let real = folder.canonicalize()?;
    ensure!(
        real != home && real != Path::new("/"),
        "Choose the folder of a project"
    );
    Ok(real)
}
