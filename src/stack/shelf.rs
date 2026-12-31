//! Find what in the library suits the technologies of a project.
//!
//! A collection about something in the project suits it, apart from what is
//! about something else: "axum" from "Rust" needs a project with axum. So does
//! one that many public projects with the same technologies choose from. From
//! "Vitest and Jest" or "Desktop apps" it's only what is about something in the
//! project. "react-native-expert" isn't about React.
mod best;
mod collections;
mod compare;
mod project;

pub(crate) use collections::Fit;
pub(crate) use compare::Level;

use super::{
    choices::{Owned, Pick},
    reader,
    words::{Vocabulary, common, general, named, proper, soft, stand_in, term, words},
};
use crate::{
    Catalog,
    inventory::{Inventory, Resource},
};
use best::Best;
use project::{Project, Reason};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    ops::Range,
    path::Path,
};

/// The folder for the collections of projects. What is in one of them says
/// nothing about what a resource is for.
pub(crate) const FOLDER: &str = "Projects";
/// What a match has to reach when its collection has another name.
const ENOUGH: f32 = 0.7;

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
    /// Technologies that its collections are about.
    filed: Vec<String>,
}

/// The library, read once for any number of projects.
pub(crate) struct Shelf<'a> {
    facts: Vec<Fact<'a>>,
    /// Where each resource is in those.
    index: HashMap<&'a str, usize>,
    /// By collection: what its own name says, then its folders' names.
    labels: HashMap<&'a str, Vec<Label>>,
    known: HashSet<String>,
    owned: Owned,
}

/// What a project has already.
#[derive(Default)]
pub(crate) struct Here<'a> {
    /// The collections that load there.
    pub groups: BTreeSet<&'a str>,
    /// Everything that loads there, by kind and name.
    pub names: HashSet<(&'static str, &'a str)>,
    /// What someone left out of a collection that is there.
    pub without: HashSet<&'a str>,
    /// What other projects have that this one doesn't, with one of them.
    pub elsewhere: HashMap<&'a str, &'a Path>,
}

/// What the library has for a project.
pub(crate) struct Found<'a> {
    /// Single resources, the best first.
    pub best: Vec<Best<'a>>,
    /// The most important ones first.
    pub fits: Vec<Fit<'a>>,
    /// What many projects choose and the library doesn't have.
    pub absent: Vec<Pick>,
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
    /// uses every one of them. JavaScript alone is no reason for all of
    /// TypeScript, and a package that no rule knows may only share the name.
    fn whole(&self, project: &Project) -> Vec<String> {
        let all = |names: &[String]| {
            names.iter().all(|name| project.has(name))
                && names.iter().any(|name| project.techs.contains_key(name))
        };
        if all(&self.parts) {
            self.parts.clone()
        } else if !self.more && all(&self.names) {
            self.names.clone()
        } else {
            vec![]
        }
    }
}

/// Whether a collection is somewhere below another.
fn inside(group: &str, folder: &str) -> bool {
    let rest = group.strip_prefix(folder);
    rest.is_some_and(|rest| rest.starts_with('/'))
}

impl<'a> Shelf<'a> {
    pub fn new(catalog: &'a Catalog, inventory: &'a Inventory) -> Self {
        let mut vocabulary = reader::vocabulary();
        let known = reader::known().map(named).collect::<HashSet<_>>();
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
        let repo = |item: &Resource| {
            let mut dirs = item.path.ancestors();
            let origin = dirs.find_map(|dir| catalog.origins.get(dir))?;
            let repo = origin.split('@').next()?;
            (repo.matches('/').count() == 1 && !repo.contains(' ')).then_some(repo)
        };
        let owned = Owned::new(
            items.iter().map(|item| (*item, repo(item))),
            &inventory.items,
        );
        let read = |item: &&'a Resource| {
            let words = words(&item.name);
            let names = vocabulary.find(&words);
            let text = item.description.char_indices().nth(400);
            let text = &item.description[..text.map_or(item.description.len(), |(at, _)| at)];
            let said = super::words::words(text);
            let mentions = vocabulary.find(&said);
            let left = words.iter().filter(|word| !general(word) && !soft(word));
            let owner = repo(item).and_then(|repo| repo.split('/').next());
            let meta = catalog.labels.get(&item.id);
            let groups = meta.into_iter().flat_map(|meta| &meta.groups);
            let groups = groups.map(String::as_str);
            let groups = groups.filter(|group| labels.contains_key(group));
            let groups = groups.collect::<Vec<_>>();
            let leaves = groups.iter().filter_map(|group| group.rsplit('/').next());
            let leaves = leaves.flat_map(super::words::words).collect::<Vec<_>>();
            let around = groups.iter().flat_map(|group| &labels[group]);
            // A collection that is called "Render" is about that.
            let around = around.flat_map(|label: &Label| {
                let names = label.names.iter().filter(|name| !common(name));
                label.parts.iter().chain(names)
            });
            let around = around.filter(|name| known.contains(*name));
            let filed = around
                .cloned()
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>();
            // Any word can be the name of a product. "core-motion" isn't about
            // Motion, and "linear-tickets" is about Linear.
            let sure = |(name, range): &(String, Range<usize>)| {
                !common(name)
                    || filed.contains(name)
                    || range.len() == words.len()
                    || range.start == 0 && proper(text, &words[0])
            };
            let names = names.into_iter().filter(sure).collect();
            Fact {
                item,
                filed,
                own: term(&left.cloned().collect::<Vec<_>>()),
                words,
                names,
                mentions: mentions.into_iter().map(|(name, _)| name).collect(),
                owner: super::words::words(owner.unwrap_or_default()).concat(),
                groups,
                copy: said
                    .iter()
                    .take(4)
                    .chain(&leaves)
                    .any(|word| stand_in(word)),
            }
        };
        let facts = crate::system::each(&parts, |some| some.iter().map(read).collect::<Vec<_>>());
        let facts = facts.into_iter().flatten().collect::<Vec<Fact>>();
        let index = facts.iter().enumerate();
        let index = index.map(|(at, fact)| (fact.item.id.as_str(), at));
        Self {
            index: index.collect(),
            facts,
            labels,
            known,
            owned,
        }
    }
}
