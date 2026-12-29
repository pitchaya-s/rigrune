//! Find what in the library is about the technologies of a project.
//!
//! A collection called "React" suits a project that uses React, all of it.
//! From "Vitest and Jest" or "Desktop apps" it's only what is about something
//! in the project. "react-native-expert" isn't about React.
use super::{
    reader::{self, Stack},
    words::{Vocabulary, common, general, named, soft, stand_in, term, words},
};
use crate::{
    Catalog,
    catalog::Memberships,
    inventory::{Inventory, Resource},
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    ops::Range,
};

/// The folder for the collections of projects. What is in one of them says
/// nothing about what a resource is for.
pub(crate) const FOLDER: &str = "Projects";
/// What a match has to reach when its collection has another name.
const ENOUGH: f32 = 0.7;
/// A collection goes in whole when this much of it fits.
const MOSTLY: f32 = 0.6;

/// What the name of a collection says it's about.
struct Label {
    /// Each part of a name like "FastAPI and Flask".
    parts: Vec<String>,
    /// Technologies somewhere in the name.
    names: Vec<String>,
    /// It has other words too, so it's about something narrower.
    more: bool,
}

struct Fact<'a> {
    item: &'a Resource,
    words: Vec<String>,
    /// Technologies in its name, with the words they take.
    names: Vec<(String, Range<usize>)>,
    /// The ones in its description.
    mentions: HashSet<String>,
    /// Its name without the words that only say it's a guide.
    own: String,
    /// Who made the repository it's from.
    owner: String,
    groups: Vec<&'a str>,
    /// It stands in for a service in tests, which isn't a guide to it.
    copy: bool,
}

/// The library, read once for any number of projects.
pub(crate) struct Shelf<'a> {
    facts: Vec<Fact<'a>>,
    /// By collection: what its own name says, then its folders' names.
    labels: HashMap<&'a str, Vec<Label>>,
    known: HashSet<String>,
}

/// How a resource is about a technology.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Way {
    /// It covers the technology.
    Guide,
    /// It's about this one together with another that the project uses.
    Both,
    /// It's about a part of it.
    Topic,
}

struct Candidate<'a> {
    id: &'a str,
    /// The technology, by the name to compare.
    term: String,
    /// The collections it's in, the one that says what it's for first.
    groups: Vec<&'a str>,
    way: Way,
    score: f32,
}

/// A technology that a project uses, with the word that says so and the file
/// it's in.
#[derive(Clone, Serialize, PartialEq, Debug)]
pub(crate) struct Reason {
    pub name: String,
    pub what: String,
    pub file: String,
    #[serde(skip)]
    weight: f32,
}

/// A collection that suits a project.
#[derive(Debug)]
pub(crate) struct Fit<'a> {
    pub group: &'a str,
    /// The ones that matter most come first.
    pub reasons: Vec<Reason>,
    /// What fits, when the rest is about something else.
    pub only: Option<BTreeSet<&'a str>>,
}

#[derive(Default)]
struct Match<'a> {
    /// The technologies it's for.
    names: Vec<String>,
    /// Others that something in it is a guide to.
    guides: Vec<String>,
    only: Option<BTreeSet<&'a str>>,
}

/// What the library has for a project.
pub(crate) struct Found<'a> {
    /// The most important ones first.
    pub fits: Vec<Fit<'a>>,
    /// Technologies that nothing in the library is about.
    pub missing: Vec<Reason>,
}

fn label(name: &str, vocabulary: &Vocabulary) -> Label {
    // Who made them says nothing about what they are for.
    let plain = name.split(" by ").next().unwrap_or(name);
    let parts = plain.replace(" and ", ",").replace(" with ", ",");
    let parts = parts.split([',', '&']).map(str::trim);
    let parts = parts.filter(|part| !part.is_empty()).map(named).collect();
    let words = words(name);
    let names = vocabulary.find(&words);
    let taken = |i: usize| names.iter().any(|(_, range)| range.contains(&i));
    let left = words.iter().enumerate();
    let more = left
        .filter(|(i, word)| !taken(*i) && !general(word))
        .count()
        > 0;
    Label {
        parts,
        names: names.into_iter().map(|(name, _)| name).collect(),
        more,
    }
}

impl Label {
    /// The technologies that all of the collection is for, when the project
    /// uses every one of them.
    fn whole(&self, project: &Project) -> Vec<String> {
        let all = |names: &[String]| names.iter().all(|name| project.has(name));
        if all(&self.parts) {
            self.parts.clone()
        } else if !self.more && all(&self.names) {
            self.names.clone()
        } else {
            vec![]
        }
    }
}

impl<'a> Shelf<'a> {
    pub fn new(catalog: &'a Catalog, inventory: &'a Inventory) -> Self {
        let mut vocabulary = Vocabulary::default();
        for name in reader::known() {
            vocabulary.add(name);
        }
        // Written as two words, these are the same thing.
        let longer =
            "Drizzle ORM, Jupyter Notebook, Jupyter Notebooks, Neon DB, Convex DB, shadcn UI";
        for name in longer.split(", ") {
            vocabulary.add(name);
        }
        let known = reader::known().map(named).collect();
        let own = |name: &&String| {
            let rest = name.strip_prefix(FOLDER);
            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        };
        let groups = catalog.groups.iter().filter(|name| !own(name));
        let groups = groups.collect::<Vec<_>>();
        for name in &groups {
            let leaf = name.rsplit('/').next().unwrap_or(name);
            let leaf = leaf.split(" by ").next().unwrap_or(leaf);
            for part in leaf.replace(" and ", ",").split([',', '&']) {
                vocabulary.add(part);
            }
        }
        let labels = groups.iter().map(|name| {
            let parts = name.rsplit('/').map(|part| label(part, &vocabulary));
            (name.as_str(), parts.collect::<Vec<_>>())
        });
        let labels = labels.collect::<HashMap<_, _>>();
        let kinds = ["Skill", "Agent", "Command", "MCP"];
        let items = inventory.items.iter().filter(|item| {
            let meta = catalog.labels.get(&item.id);
            kinds.contains(&item.kind)
                && item.scope != "Paused"
                && (matches!(item.scope.as_str(), "Source" | "Managed")
                    || meta.is_some_and(|meta| !meta.groups.is_empty()))
        });
        let items = items.collect::<Vec<_>>();
        let parts = items.chunks(500).collect::<Vec<_>>();
        let read = |item: &&'a Resource| {
            let words = words(&item.name);
            let names = vocabulary.find(&words);
            let text = item.description.char_indices().nth(400);
            let text = &item.description[..text.map_or(item.description.len(), |(at, _)| at)];
            let said = super::words::words(text);
            let mentions = vocabulary.find(&said);
            let left = words.iter().filter(|word| !general(word) && !soft(word));
            let origin = item
                .path
                .ancestors()
                .find_map(|dir| catalog.origins.get(dir));
            let repo = origin.and_then(|origin| origin.split('@').next());
            let repo = repo.filter(|repo| repo.matches('/').count() == 1 && !repo.contains(' '));
            let owner = repo.and_then(|repo| repo.split('/').next());
            let meta = catalog.labels.get(&item.id);
            let groups = meta.into_iter().flat_map(|meta| &meta.groups);
            Fact {
                item,
                own: term(&left.cloned().collect::<Vec<_>>()),
                words,
                names,
                mentions: mentions.into_iter().map(|(name, _)| name).collect(),
                owner: super::words::words(owner.unwrap_or_default()).concat(),
                groups: groups
                    .map(String::as_str)
                    .filter(|group| labels.contains_key(group))
                    .collect(),
                copy: said.iter().take(4).any(|word| stand_in(word)),
            }
        };
        let facts = crate::system::each(&parts, |some| some.iter().map(read).collect::<Vec<_>>());
        Self {
            facts: facts.into_iter().flatten().collect(),
            labels,
            known,
        }
    }

    /// The collections that suit a project.
    pub fn suit(&self, stack: &Stack, members: &Memberships) -> Found<'a> {
        let project = Project::new(stack);
        let mut fits = BTreeMap::<&'a str, Match<'a>>::new();
        for (group, labels) in &self.labels {
            let names = labels[0].whole(&project);
            // "Salesforce/React" isn't for every project with React.
            let away =
                |name: &String| self.known.contains(name) && !project.has(name) && !common(name);
            let mut above = labels[1..].iter().flat_map(|label| &label.names);
            let full = members.get(*group).is_some_and(|all| !all.is_empty());
            if !names.is_empty() && full && !above.any(away) {
                fits.entry(group).or_default().names = names;
            }
        }
        // A collection brings the ones in it along.
        let inside = |group: &str, folder: &str| {
            let rest = group.strip_prefix(folder);
            rest.is_some_and(|rest| rest.starts_with('/'))
        };
        let all = fits.keys().copied().collect::<Vec<_>>();
        fits.retain(|group, _| !all.iter().any(|folder| inside(group, folder)));

        let whole = fits.values().flat_map(|fit| fit.names.clone());
        let whole = whole.collect::<HashSet<_>>();
        let mut about = whole.clone();
        for fact in &self.facts {
            let Some(found) = self.compare(fact, &project) else {
                continue;
            };
            about.insert(found.term.clone());
            let mut known = fits.iter_mut().filter(|(_, fit)| fit.only.is_none());
            let known = known.find(|(folder, _)| {
                let mut groups = found.groups.iter();
                groups.any(|group| group == *folder || inside(group, folder))
            });
            if let Some((_, fit)) = known {
                if found.way == Way::Guide {
                    fit.guides.push(found.term);
                }
                continue;
            }
            let Some(group) = found.groups.first() else {
                continue;
            };
            let named = self.labels[group][0].parts.contains(&found.term);
            let guide = found.way != Way::Topic && found.score >= ENOUGH;
            if (named || guide) && !whole.contains(&found.term) {
                let fit = fits.entry(group).or_default();
                fit.names.push(found.term);
                fit.only.get_or_insert_default().insert(found.id);
            }
        }

        let found = fits.into_iter().map(|(group, fit)| {
            let mut reasons: Vec<Reason> = vec![];
            for names in [&fit.names, &fit.guides] {
                let all = names.iter().filter_map(|name| project.reason(name));
                let mut all = all.collect::<Vec<_>>();
                all.sort_by(|a, b| b.weight.total_cmp(&a.weight));
                for reason in all {
                    let same = |r: &Reason| (&r.what, &r.file) == (&reason.what, &reason.file);
                    if !reasons.iter().any(same) {
                        reasons.push(reason);
                    }
                }
            }
            let all = members.get(group).map_or(0, BTreeMap::len) as f32;
            Fit {
                group,
                reasons,
                only: fit.only.filter(|only| (only.len() as f32) < all * MOSTLY),
            }
        });
        let mut found = found.collect::<Vec<_>>();
        let first = |fit: &Fit| fit.reasons.first().map_or(0., |reason| reason.weight);
        found.sort_by(|a, b| {
            let part = a.only.is_some().cmp(&b.only.is_some());
            part.then(first(b).total_cmp(&first(a)))
        });
        let mut seen = HashSet::new();
        let missing = stack.techs.iter().map(|tech| named(tech.name));
        let missing = missing.filter(|term| !about.contains(term) && seen.insert(term.clone()));
        Found {
            missing: missing.filter_map(|term| project.reason(&term)).collect(),
            fits: found,
        }
    }

    fn compare(&self, fact: &Fact<'a>, project: &Project) -> Option<Candidate<'a>> {
        if let Some(found) = self.package(fact, project) {
            return Some(found);
        }
        let here = |name: &str| project.techs.contains_key(name);
        let away = |name: &str| !project.has(name) && !common(name);
        if fact.names.iter().any(|(name, _)| away(name)) {
            return None;
        }
        let named = |name: &str| fact.names.iter().any(|(other, _)| other == name);
        let weight = |name: &str| project.techs[name].weight;
        let heaviest = |names: Vec<&'_ String>| {
            let most = names
                .into_iter()
                .max_by(|a, b| weight(a).total_cmp(&weight(b)));
            most.cloned()
        };

        // What its collections say comes first.
        let mut best: Option<(f32, String, &'a str, bool)> = None;
        for group in &fact.groups {
            for (above, label) in self.labels[group].iter().enumerate() {
                let mut found = label.parts.iter().filter(|p| here(p)).collect::<Vec<_>>();
                let mut sure = 1.0;
                if found.is_empty() {
                    if label.names.iter().any(|name| away(name)) {
                        break;
                    }
                    if label.more {
                        continue;
                    }
                    found = label.names.iter().filter(|name| here(name)).collect();
                    sure = 0.8;
                }
                if label.parts.len() > 1 {
                    // It has to say which of them it's about.
                    found.retain(|name| {
                        named(name) || fact.mentions.contains(*name) || fact.owner == **name
                    });
                    let mut others = label.parts.iter().filter(|name| !project.has(name));
                    if others.any(|name| {
                        fact.owner == *name
                            || fact.mentions.contains(name) && !found.iter().any(|n| named(n))
                    }) {
                        break;
                    }
                }
                let in_name = found.iter().filter(|name| named(name)).copied();
                let in_name = in_name.collect::<Vec<_>>();
                let from = if in_name.is_empty() { found } else { in_name };
                let Some(name) = heaviest(from) else {
                    continue;
                };
                let sure = sure * weight(&name);
                if best.as_ref().is_none_or(|(most, ..)| sure > *most) {
                    best = Some((sure, name, group, above > 0));
                }
                break;
            }
        }
        let mut said = true;
        let (mut name, group, part) = match best {
            Some((_, name, group, above)) => (name, Some(group), above),
            None => {
                said = false;
                let names = fact.names.iter().map(|(name, _)| name);
                // Its name and its description together are enough.
                let names = names.filter(|name| {
                    let mentioned = fact.mentions.contains(name.as_str());
                    here(name) && (mentioned || fact.own == **name && !common(name))
                });
                let name = heaviest(names.collect())?;
                (name, fact.groups.first().copied(), false)
            }
        };
        if here(&fact.own) && !common(&fact.own) {
            name = fact.own.clone();
        }

        let covered = |i: usize| {
            let mut names = fact.names.iter().filter(|(name, _)| project.has(name));
            names.any(|(_, range)| range.contains(&i))
        };
        let words = fact.words.iter().enumerate();
        let left = words.filter(|(i, word)| !covered(*i) && !general(word));
        let (light, rest): (Vec<_>, Vec<_>) = left.map(|(_, word)| word).partition(|w| soft(w));
        let with = fact
            .names
            .iter()
            .any(|(other, _)| *other != name && here(other));
        let way = match (rest.is_empty() && !fact.copy, with) {
            (true, false) => Way::Guide,
            (true, true) => Way::Both,
            _ => Way::Topic,
        };
        let mut score = match way {
            Way::Guide => 1.0,
            Way::Both => 0.8,
            Way::Topic => 0.35 - 0.05 * rest.len() as f32,
        };
        let tech = &project.techs[&name];
        let maker = |name: &str| {
            let name = super::words::words(name).concat();
            name.len() > 3
                && fact.owner.len() > 3
                && (fact.owner.contains(&name) || name.contains(&fact.owner))
        };
        if maker(&tech.name) || maker(&name) || tech.id.is_some_and(maker) {
            score += 0.3;
        } else if self.known.contains(&fact.owner) && away(&fact.owner) && fact.owner != "github" {
            // It's about using it with their product.
            score -= 0.3;
        }
        if fact.own == name {
            score += 0.05;
        }
        score -= 0.15 * light.len() as f32;
        if !said {
            // "Security" doesn't rule it out as much as "Kubernetes" does.
            let labels = fact.groups.iter().flat_map(|group| &self.labels[group]);
            let other = labels.flat_map(|label| &label.names).next().is_some();
            score -= if other { 0.25 } else { 0.1 };
        }
        if part {
            score -= 0.3;
        }
        let elsewhere = fact.mentions.iter().filter(|name| away(name)).count();
        score -= 0.02 * elsewhere.min(5) as f32;
        Some(fact.candidate(name, group, way, score))
    }

    /// Something with the name of a package that no rule knows.
    fn package(&self, fact: &Fact<'a>, project: &Project) -> Option<Candidate<'a>> {
        let package = project.packages.get(&fact.own)?;
        // "transformers.js" isn't the one for Python.
        if package.system != "npm" && fact.words.iter().any(|word| word.ends_with("js")) {
            return None;
        }
        // Another thing can have the name, unless this is about the language.
        let labels = fact.groups.iter().flat_map(|group| &self.labels[group]);
        let around = labels.flat_map(|label| label.parts.iter().chain(&label.names));
        let around = around.chain(&fact.mentions).collect::<HashSet<_>>();
        let system = system(package.system);
        if !around
            .iter()
            .any(|name| system.contains(&name.as_str()) || project.techs.contains_key(*name))
        {
            return None;
        }
        let maker = fact.owner.contains(&fact.own) && fact.own.len() > 3;
        let score = 1.0 + if maker { 0.3 } else { 0.0 };
        let group = fact.groups.first().copied();
        Some(fact.candidate(fact.own.clone(), group, Way::Guide, score))
    }
}

impl<'a> Fact<'a> {
    fn candidate(
        &self,
        term: String,
        group: Option<&'a str>,
        way: Way,
        score: f32,
    ) -> Candidate<'a> {
        let others = self.groups.iter().copied();
        let others = others.filter(|other| Some(*other) != group);
        Candidate {
            id: &self.item.id,
            term,
            groups: group.into_iter().chain(others).collect(),
            way,
            score,
        }
    }
}

/// Something a project uses, as the library may call it.
struct Present {
    name: String,
    id: Option<&'static str>,
    system: &'static str,
    weight: f32,
    what: String,
    file: String,
}

struct Project {
    techs: HashMap<String, Present>,
    packages: HashMap<String, Present>,
}

/// What a resource about a package of this system would mention.
fn system(name: &str) -> &'static [&'static str] {
    match name {
        "npm" => &[
            "javascript",
            "typescript",
            "nodejs",
            "react",
            "nextjs",
            "vue",
        ],
        "python" => &["python"],
        "rust" => &["rust", "cargo"],
        "go" => &["go"],
        "ruby" => &["ruby", "rails"],
        "php" => &["php", "laravel"],
        "dart" => &["dart", "flutter"],
        "elixir" => &["elixir", "phoenix"],
        // Images, actions and the like have rules, or say little.
        _ => &[],
    }
}

impl Project {
    fn new(stack: &Stack) -> Self {
        let mut techs = HashMap::new();
        // The heaviest comes first, and keeps its place.
        for tech in &stack.techs {
            techs.entry(named(tech.name)).or_insert_with(|| Present {
                name: tech.name.into(),
                id: Some(tech.id),
                system: "",
                weight: tech.weight,
                what: tech.what.clone(),
                file: tech.file.clone(),
            });
        }
        let mut packages: HashMap<String, Present> = HashMap::new();
        for (used, file) in &stack.uses {
            if system(used.system).is_empty() || used.name.starts_with("@types/") {
                continue;
            }
            let plain = used.name.trim_start_matches('@');
            let mut names = vec![plain];
            match used.system {
                // @codemirror/view is a part of CodeMirror.
                "npm" if plain != used.name => names.extend(plain.split('/').next()),
                "go" => {
                    let parts = plain.rsplit('/');
                    let version = |part: &&str| part[1..].bytes().all(|b| b.is_ascii_digit());
                    names = parts
                        .skip_while(|p| p.starts_with('v') && version(p))
                        .take(1)
                        .collect();
                }
                "php" => names.extend(plain.split('/').nth(1)),
                _ => {}
            }
            for name in names {
                let term = named(name);
                if term.len() < 3 || techs.contains_key(&term) || common(&term) {
                    continue;
                }
                let weight = if used.dev { 0.4 } else { 0.55 };
                let known = packages.get(&term);
                if known.is_none_or(|known| known.weight < weight) {
                    let present = Present {
                        name: used.name.clone(),
                        id: None,
                        system: used.system,
                        weight,
                        what: used.name.clone(),
                        file: file.clone(),
                    };
                    packages.insert(term, present);
                }
            }
        }
        Self { techs, packages }
    }

    fn has(&self, name: &str) -> bool {
        self.techs.contains_key(name) || self.packages.contains_key(name)
    }

    fn reason(&self, name: &str) -> Option<Reason> {
        let found = self.techs.get(name).or(self.packages.get(name))?;
        Some(Reason {
            name: found.name.clone(),
            what: found.what.clone(),
            file: found.file.clone(),
            weight: found.weight,
        })
    }
}
