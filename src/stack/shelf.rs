//! Find what in the library is about the technologies of a project.
//!
//! A collection called "React" says more than a description that mentions it,
//! and "react-native-expert" isn't about React. A guide to a technology comes
//! before one about a part of it, so a project gets a few that it needs and
//! not everything that has to do with it.
use super::{
    reader::{self, Stack},
    words::{Vocabulary, common, general, named, soft, stand_in, term, words},
};
use crate::{
    Catalog,
    inventory::{Inventory, Resource},
};
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

/// The folder for the collections of projects. What is in one of them says
/// nothing about what a resource is for.
pub(crate) const FOLDER: &str = "Projects";
/// Every skill adds its description to each session, so a project gets few.
const MOST: usize = 14;
/// How many to show for a technology.
const SHOWN: usize = 9;
/// What a match has to reach to be suggested.
const ENOUGH: f32 = 0.7;
/// The same for one that isn't a guide to the whole technology.
const SURE: f32 = 0.95;
/// When the library has only this many about a technology, a lower mark will
/// do. They are what someone collected for it.
const FEW: usize = 2;
const LITTLE: f32 = 0.15;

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
    /// The repository it's from, and who made that.
    repo: Option<String>,
    owner: String,
    /// What it calls itself, when its folder has another name.
    declared: Option<&'a str>,
    groups: Vec<&'a str>,
    favorite: bool,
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

pub(crate) struct Candidate<'a> {
    pub item: &'a Resource,
    /// The technology, by the name to show and the one to compare.
    tech: String,
    term: String,
    what: String,
    file: String,
    /// The collection that says what it's for.
    pub group: Option<&'a str>,
    pub repo: Option<String>,
    pub installs: u64,
    declared: Option<&'a str>,
    weight: f32,
    /// A rule knows the technology, so its name isn't private.
    listed: bool,
    way: Way,
    score: f32,
}

/// Installs by repository and skill, both in lowercase.
pub(crate) type Popular = HashMap<(String, String), u64>;

/// A technology of a project, with what the library has about it.
pub(crate) struct Offer<'a> {
    pub tech: String,
    pub term: String,
    /// The word that says so, and the file it's in.
    pub what: String,
    pub file: String,
    /// The best ones first. Empty when the library has nothing.
    pub items: Vec<Candidate<'a>>,
    /// The one to suggest.
    pub pick: Option<usize>,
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
                repo: repo.map(str::to_lowercase),
                owner: super::words::words(owner.unwrap_or_default()).concat(),
                declared: inventory.declared_names.get(&item.id).map(String::as_str),
                groups: groups
                    .map(String::as_str)
                    .filter(|group| labels.contains_key(group))
                    .collect(),
                favorite: meta.is_some_and(|meta| meta.favorite),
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

    /// Everything that has to do with what a project uses.
    pub fn about(&self, stack: &Stack) -> Vec<Candidate<'a>> {
        let project = Project::new(stack);
        let mut found = vec![];
        for fact in &self.facts {
            if let Some(candidate) = self.compare(fact, &project) {
                found.push(candidate);
            }
        }
        found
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
        if fact.favorite {
            score += 0.3;
        }
        Some(self.candidate(fact, name, tech, group, way, score))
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
        let term = fact.own.clone();
        let group = fact.groups.first().copied();
        Some(self.candidate(fact, term, package, group, Way::Guide, score))
    }

    fn candidate(
        &self,
        fact: &Fact<'a>,
        term: String,
        tech: &Present,
        group: Option<&'a str>,
        way: Way,
        score: f32,
    ) -> Candidate<'a> {
        Candidate {
            item: fact.item,
            tech: tech.name.clone(),
            term,
            what: tech.what.clone(),
            file: tech.file.clone(),
            group,
            repo: fact.repo.clone(),
            installs: 0,
            declared: fact.declared,
            weight: tech.weight,
            listed: tech.id.is_some(),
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
}

/// Technologies that several guides cover, so installs can tell which one
/// others prefer. Only names from the public rules, never a package's. The
/// ones that matter most come first.
pub(crate) fn contested(found: &[Candidate]) -> Vec<String> {
    let mut guides = HashMap::<&str, (f32, usize)>::new();
    let open = |c: &&Candidate| c.way == Way::Guide && c.item.kind == "Skill" && c.listed;
    for one in found.iter().filter(open) {
        guides.entry(&one.tech).or_insert((one.weight, 0)).1 += 1;
    }
    let several = guides.into_iter().filter(|(_, (_, n))| *n > 1);
    let mut several = several
        .map(|(name, (weight, _))| (weight, name))
        .collect::<Vec<_>>();
    several.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(b.1)));
    several
        .into_iter()
        .map(|(_, name)| name.to_owned())
        .collect()
}

/// What there is to know about a resource or technology in one project.
pub(crate) struct Here<'h> {
    /// It's in the project's own collection.
    pub own: &'h dyn Fn(&Resource) -> bool,
    /// All of its harnesses read this one there already.
    pub loads: &'h dyn Fn(&Resource) -> bool,
    /// An agent doesn't open it on its own.
    pub manual: &'h dyn Fn(&Resource) -> bool,
    /// Someone decided about this technology before.
    pub asked: &'h dyn Fn(&str) -> bool,
}

/// Suggest a few of what was found, and list the others. A guide that is
/// there already covers its technology.
pub(crate) fn choose<'a>(
    stack: &Stack,
    mut found: Vec<Candidate<'a>>,
    popular: &Popular,
    here: &Here,
) -> Vec<Offer<'a>> {
    for one in &mut found {
        if (here.manual)(one.item) {
            one.score -= 0.3;
        }
        let Some(repo) = &one.repo else { continue };
        let names = [Some(&*one.item.name), one.declared];
        let counts = names.into_iter().flatten();
        let counts = counts.filter_map(|name| popular.get(&(repo.clone(), name.to_lowercase())));
        one.installs = counts.copied().max().unwrap_or_default();
        one.score += 0.12 * (1.0 + one.installs as f32 / 50.0).log10();
    }
    found.sort_by(|a, b| {
        b.weight
            .total_cmp(&a.weight)
            .then_with(|| a.term.cmp(&b.term))
            .then(b.score.total_cmp(&a.score))
            .then_with(|| a.item.name.cmp(&b.item.name))
            .then_with(|| a.item.id.cmp(&b.item.id))
    });
    let mut offers: Vec<(f32, Offer)> = vec![];
    for one in found {
        match offers.last_mut() {
            Some((_, offer)) if offer.term == one.term => offer.items.push(one),
            _ => offers.push((
                one.weight,
                Offer {
                    tech: one.tech.clone(),
                    term: one.term.clone(),
                    what: one.what.clone(),
                    file: one.file.clone(),
                    items: vec![one],
                    pick: None,
                },
            )),
        }
    }
    // Two resources with one name can't be in the same folder.
    let mut names = HashSet::new();
    let mut left = MOST;
    for (_, offer) in &mut offers {
        let items = &mut offer.items;
        let about = |c: &Candidate| c.way != Way::Topic || c.score >= SURE;
        let there = |c: &Candidate| (here.own)(c.item) || (here.loads)(c.item);
        let covered = items.iter().any(|c| about(c) && there(c));
        if !covered && left > 0 && !(here.asked)(&offer.term) {
            let free = |c: &Candidate| c.score >= ENOUGH && !names.contains(&c.item.name);
            let find = |way, kind| {
                let fits = |c: &Candidate| c.way == way && c.item.kind == kind && free(c);
                items.iter().position(fits)
            };
            let best = find(Way::Guide, "Skill").or_else(|| find(Way::Guide, "Agent"));
            let topic = || find(Way::Topic, "Skill").filter(|at| items[*at].score >= SURE);
            // In a small library, the one skill about it is the one to have.
            let only = || {
                let fits = |c: &Candidate| {
                    let kind = c.item.kind == "Skill" || c.item.kind == "Agent";
                    kind && c.score >= LITTLE && !names.contains(&c.item.name)
                };
                items.iter().position(fits).filter(|_| items.len() <= FEW)
            };
            if let Some(best) = best.or_else(topic).or_else(only) {
                names.insert(items[best].item.name.clone());
                left -= 1;
                let best = items.remove(best);
                items.insert(0, best);
                offer.pick = Some(0);
            }
        }
        // Someone may want to take out what is there.
        let mut kept = 0;
        items.retain(|c| {
            kept += 1;
            kept <= SHOWN || (here.own)(c.item)
        });
    }
    for tech in &stack.techs {
        let term = named(tech.name);
        if !offers.iter().any(|(_, offer)| offer.term == term) {
            let offer = Offer {
                tech: tech.name.into(),
                term,
                what: tech.what.clone(),
                file: tech.file.clone(),
                items: vec![],
                pick: None,
            };
            offers.push((tech.weight, offer));
        }
    }
    offers.sort_by(|(a, _), (b, _)| b.total_cmp(a));
    offers.into_iter().map(|(_, offer)| offer).collect()
}
