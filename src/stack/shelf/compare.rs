//! What a resource has to do with a project.
use super::{
    super::{
        choices::{self, Pick},
        words::{common, general, soft, words as split},
    },
    ENOUGH, Fact, Shelf,
    project::{Project, system},
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// How much of a project has to be about a technology for it to matter.
pub(super) const MAIN: f32 = 0.9;

/// How much to suggest.
#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Level {
    /// The five best, and the guides to what a project is built on.
    Few,
    /// Everything that fits.
    #[default]
    Normal,
    /// Also what is about a small part, or what fewer projects choose.
    Many,
}

impl Level {
    /// How many resources to suggest by themselves, and how many of them for
    /// one technology.
    pub(super) fn best(self) -> (usize, i32) {
        match self {
            Self::Few => (5, 2),
            Self::Normal => (30, i32::MAX),
            Self::Many => (60, i32::MAX),
        }
    }

    /// How many percent of the projects have to choose something that isn't
    /// about a technology.
    fn often(self) -> f32 {
        match self {
            Self::Few => 15.,
            Self::Normal => 10.,
            Self::Many => 5.,
        }
    }
}

/// How a resource is about a technology.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Way {
    /// It covers the technology.
    Guide,
    /// It's about this one together with another that the project uses.
    Both,
    /// It's about a part of it.
    Topic,
}

#[derive(Clone)]
pub(super) struct Candidate<'a> {
    pub id: &'a str,
    /// The technology, by the name to compare.
    pub term: String,
    /// The collections it's in, the one that says what it's for first.
    pub groups: Vec<&'a str>,
    pub way: Way,
    pub score: f32,
}

/// What there is to say about a resource for one project.
pub(super) struct Look<'a> {
    pub found: Option<Candidate<'a>>,
    /// How many percent of the projects with a technology choose it.
    pub chosen: f32,
    pub with: Option<&'static str>,
    /// Whether it's about something that the project is built on.
    main: bool,
    /// How rare the technology is that it's about.
    rare: f32,
}

impl Look<'_> {
    /// How good it is as a suggestion: how much it's about a technology, how
    /// many people choose it, and what says more about the project than Docker
    /// or GitHub Actions.
    pub fn value(&self) -> f32 {
        let score = self.found.as_ref().map_or(0., |found| found.score);
        // Among weak ones, those that say more about it still come first.
        let score = score.max(0.3) + 0.01 * score;
        score * (1. + 0.2 * self.chosen.ln_1p()) * (1. + 0.5 * self.rare)
    }

    /// Whether it covers a technology, and not only a part of it.
    pub fn guide(&self, least: f32) -> bool {
        let found = self.found.as_ref();
        found.is_some_and(|one| one.way != Way::Topic && one.score >= least)
    }

    /// Whether to suggest it.
    pub fn fits(&self, level: Level) -> bool {
        let about = match (level, &self.found) {
            (_, None) => false,
            (Level::Few, _) => self.main && self.guide(ENOUGH),
            (Level::Normal, _) => self.guide(0.4) || self.chosen >= 2.,
            (Level::Many, Some(found)) => found.score > 0. || self.chosen >= 2.,
        };
        about || self.chosen >= level.often()
    }
}

impl<'a> Shelf<'a> {
    /// Whether its name has a technology in it that the project doesn't use.
    pub(super) fn away(&self, fact: &Fact, project: &Project) -> bool {
        let mut names = fact.names.iter().map(|(name, _)| name);
        names.any(|name| {
            // "radon-mcp" is a server, and not about making one.
            self.telling(fact, name)
                && name != "mcpservers"
                && !project.has(name)
                && !project.languages.contains(&name.as_str())
        })
    }

    /// Whether a name in a resource stands for the technology. It may be an
    /// ordinary word, unless its collection has that name too.
    pub(super) fn telling(&self, fact: &Fact, name: &String) -> bool {
        self.known.contains(name) && (!common(name) || fact.filed.contains(name))
    }

    /// What every resource has to do with a project.
    pub(super) fn look(&self, project: &Project, picks: &[Pick]) -> Vec<Look<'a>> {
        let mut chosen = HashMap::new();
        for pick in picks {
            if let Some(at) = self.owned.at(pick.choice) {
                // Two of them can be the same server. The most chosen is first.
                let found = chosen.entry(at);
                found.or_insert((pick.share as f32, pick.with));
            }
        }
        let all = self.facts.iter().enumerate().collect::<Vec<_>>();
        let parts = all.chunks(500).collect::<Vec<_>>();
        let found = crate::system::each(&parts, |some| {
            let looks = some.iter().map(|(at, fact)| {
                let found = self.compare(fact, project);
                let (chosen, with) = chosen.get(at).copied().unwrap_or_default();
                // A technology in a small part says little about the project.
                let main = found.as_ref().map(|found| &found.term).filter(|term| {
                    let tech = project.techs.get(*term);
                    tech.is_some_and(|tech| tech.weight >= MAIN)
                });
                Look {
                    main: main.is_some(),
                    rare: main.map_or(0., |term| choices::rare(term)),
                    found,
                    chosen,
                    with,
                }
            });
            looks.collect::<Vec<_>>()
        });
        found.into_iter().flatten().collect()
    }

    fn compare(&self, fact: &Fact<'a>, project: &Project) -> Option<Candidate<'a>> {
        if let Some(found) = self.package(fact, project) {
            return Some(found);
        }
        let here = |name: &str| project.techs.contains_key(name);
        let away = |name: &str| !project.has(name) && !common(name);
        if self.away(fact, project) {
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
                // "nextjs-patterns" from "BigCommerce" is for shops there.
                let mut groups = fact.groups.iter();
                if groups.len() > 0
                    && groups.all(|group| {
                        let names = &self.labels[group][0].names;
                        !names.is_empty() && names.iter().all(|n| self.known.contains(n) && away(n))
                    })
                {
                    return None;
                }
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
        // TanStack Query is no reason for a guide to all of TanStack.
        let way = if project.wide.contains(&name) {
            Way::Topic
        } else {
            way
        };
        let mut score = match way {
            Way::Guide => 1.0,
            Way::Both => 0.8,
            Way::Topic => 0.35 - 0.05 * rest.len() as f32,
        };
        let tech = &project.techs[&name];
        let maker = |name: &str| {
            let name = split(name).concat();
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
        let around = around.chain(&fact.mentions);
        // Cargo is a product for sales too.
        let around = around.filter(|name| **name != fact.own);
        let around = around.collect::<HashSet<_>>();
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
