//! What public projects choose for the technologies they use.
//! `scripts/update-choices.mjs` counts it and writes `choices.json`.
mod latest;

use super::{
    reader,
    words::{common, named, words},
};
use crate::inventory::Resource;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

use latest::counts;
pub(crate) use latest::refresh;

#[derive(Deserialize)]
struct Table {
    /// The day of the count, such as `2027-01-05`.
    counted: String,
    skills: Vec<Choice>,
    servers: Vec<Choice>,
    technologies: BTreeMap<String, Counted>,
}

/// A skill or MCP server that many projects have.
#[derive(Deserialize, Serialize, Debug)]
pub(crate) struct Choice {
    pub name: String,
    /// The repository of a skill.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// Its folder there, unless it's gone or deprecated.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    /// The package or host of a server.
    #[serde(skip_serializing)]
    is: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub args: Option<Vec<String>>,
    /// How many of all projects have it, when it suits any of them.
    #[serde(skip_serializing)]
    any: Option<f64>,
    /// The technologies in its name.
    #[serde(skip)]
    names: Vec<String>,
    /// The ones in its description.
    #[serde(skip)]
    mentions: Vec<String>,
}

/// What projects with a technology have: which one, and how many percent.
#[derive(Deserialize)]
struct Counted {
    /// The projects that list their skills, and those that list servers.
    n: [usize; 2],
    skills: Vec<(usize, f64)>,
    servers: Vec<(usize, f64)>,
}

/// Something to suggest, and how many percent of projects have it.
#[derive(Clone, Copy, Serialize, Debug)]
pub(crate) struct Pick {
    #[serde(flatten)]
    pub choice: &'static Choice,
    pub share: f64,
    /// The name of the technology those projects use. None for any project.
    pub with: Option<&'static str>,
}

/// A table that is ready to look things up in.
struct Counts {
    table: &'static Table,
    /// The technologies by the name to compare.
    technologies: HashMap<String, Technology>,
    /// How many projects have the most common one.
    most: usize,
}

struct Technology {
    name: &'static str,
    counted: &'static Counted,
    /// What a project is built on.
    base: bool,
    /// It says little about what the work is.
    aside: bool,
}

impl Counts {
    fn read(text: &[u8]) -> Result<Self> {
        let mut table: Table = serde_json::from_slice(text)?;
        let whole = table.technologies.values().all(|counted| {
            let of = |rows: &[(usize, f64)], all: &[Choice]| {
                let mut rows = rows.iter();
                rows.all(|(at, share)| *at < all.len() && (0. ..=100.).contains(share))
            };
            of(&counted.skills, &table.skills) && of(&counted.servers, &table.servers)
        });
        ensure!(whole && !table.skills.is_empty(), "The counts are damaged");
        let vocabulary = reader::vocabulary();
        for choice in table.skills.iter_mut().chain(&mut table.servers) {
            let find = |text: &str| {
                let names = vocabulary.find(&words(text)).into_iter();
                let names = names.map(|(name, _)| name);
                // Every project with JavaScript has Node.js, and few say so.
                let names = names.filter(|name| !common(name) && name != "nodejs");
                names.collect::<Vec<_>>()
            };
            choice.names = find(&choice.name);
            choice.mentions = find(choice.about.as_deref().unwrap_or_default());
            // Vercel puts its name on guides to React, which aren't about hosting.
            let hosting = choice.mentions.iter().any(|name| name == "vercel");
            if choice.names == ["vercel"] && !choice.mentions.is_empty() && !hosting {
                choice.names = choice.mentions.clone();
            } else if choice.names.len() > 1 {
                choice.names.retain(|name| name != "vercel");
            }
        }
        // There is a new one a week at most, and suggestions borrow from it.
        let table: &'static Table = Box::leak(Box::new(table));
        let all = table.technologies.iter().map(|(name, counted)| {
            let kind = reader::kind(name).unwrap_or_default();
            let one = Technology {
                name,
                counted,
                base: ["framework", "ui_framework"].contains(&kind),
                aside: ["language", "ci", "linter", "builder", "app", "monitoring"].contains(&kind),
            };
            (named(name), one)
        });
        let technologies = all.collect::<HashMap<_, _>>();
        let most = technologies.values().map(|tech| tech.counted.n[0]);
        Ok(Self {
            most: most.max().unwrap_or_default().max(1),
            technologies,
            table,
        })
    }
}

/// What projects with these technologies choose, the most chosen first.
pub(super) fn picks<'a>(
    techs: impl Iterator<Item = &'a String>,
    has: impl Fn(&str) -> bool,
) -> Vec<Pick> {
    let Counts {
        table,
        technologies,
        ..
    } = counts();
    // "tauri-v2" often goes with Rust, but only suits a project with Tauri.
    let suits = |choice: &Choice| choice.names.iter().all(|name| has(name));
    let mut found = BTreeMap::<Key, Vec<(bool, bool, Pick)>>::new();
    for term in techs {
        let Some(tech) = technologies.get(term) else {
            continue;
        };
        let rows = [
            (&table.skills, &tech.counted.skills),
            (&table.servers, &tech.counted.servers),
        ];
        let rows = rows.into_iter().flat_map(|(all, some)| {
            let some = some.iter();
            some.map(|(i, share)| (&all[*i], *share))
        });
        for (choice, share) in rows {
            let about = choice.names.contains(term);
            if suits(choice) && (!tech.aside || about || choice.mentions.contains(term)) {
                let with = Some(tech.name);
                let pick = Pick {
                    choice,
                    share,
                    with,
                };
                let all = found.entry(key(choice)).or_default();
                all.push((about, tech.base, pick));
            }
        }
    }
    // A guide to React is there for React, also when more of the projects with
    // something else have it. A guide to design is there for what they are
    // built on, unless something else says much more.
    let picks = found.into_values().filter_map(|all| {
        let most = all.iter().map(|(.., pick)| pick.share);
        let near = most.fold(0., f64::max) * 0.6;
        let all = all.into_iter().max_by(|(a, x, p), (b, y, q)| {
            let base = (*x && p.share >= near).cmp(&(*y && q.share >= near));
            a.cmp(b).then(base).then(p.share.total_cmp(&q.share))
        });
        all.map(|(.., pick)| pick)
    });
    sorted(picks)
}

fn sorted(picks: impl Iterator<Item = Pick>) -> Vec<Pick> {
    let mut picks = picks.collect::<Vec<_>>();
    picks.sort_by(|a, b| b.share.total_cmp(&a.share));
    picks
}

/// How rare a technology is in public projects, up to 1. LiveKit says more
/// about a project than Docker does.
pub(super) fn rare(tech: &str) -> f32 {
    let Counts {
        technologies, most, ..
    } = counts();
    let count = technologies.get(tech).map_or(0, |tech| tech.counted.n[0]);
    1. - (count as f32).ln_1p() / (*most as f32).ln_1p()
}

/// What projects choose whatever they are made of.
pub(super) fn everywhere() -> Vec<Pick> {
    let table = counts().table;
    let all = table.skills.iter().chain(&table.servers);
    sorted(all.filter_map(|choice| {
        Some(Pick {
            choice,
            share: choice.any?,
            with: None,
        })
    }))
}

/// What an MCP server is, by its package or its host.
fn launched(item: &Resource) -> Vec<String> {
    let Ok(server) = crate::mcp::canonical(item) else {
        return vec![];
    };
    let args = server["args"].as_array().into_iter().flatten();
    let all = [&server["url"], &server["command"]].into_iter().chain(args);
    let all = all.filter_map(|value| value.as_str());
    all.map(|text| {
        if let Some((_, rest)) = text.split_once("://") {
            let host = rest.split(['/', ':', '?']).next();
            return host.unwrap_or(rest).to_lowercase();
        }
        let name = text.strip_prefix("npm:").unwrap_or(text);
        // The first letter can be the `@` of a scope.
        let version = name.char_indices().skip(1);
        let version = version.filter(|(_, c)| ['@', '='].contains(c));
        let end = version.map(|(at, _)| at).next();
        name[..end.unwrap_or(name.len())].to_lowercase()
    })
    .collect()
}

/// Which choices are in a library.
pub(super) struct Owned {
    /// By the choice, where the resource is in what the library was read from.
    at: HashMap<Key, usize>,
    /// The names of everything on this computer.
    names: HashSet<(bool, String)>,
}
type Key = (bool, &'static str, Option<&'static str>);

/// A server is the same one with a package or an address.
fn key(choice: &'static Choice) -> Key {
    (choice.from.is_none(), &choice.name, choice.from.as_deref())
}

impl Owned {
    /// Takes the resources of the library with the repository of each, and
    /// everything there is.
    pub fn new<'a>(
        library: impl Iterator<Item = (&'a Resource, Option<&'a str>)>,
        all: &'a [Resource],
    ) -> Self {
        let mut skills = HashMap::<&str, Vec<_>>::new();
        let mut servers = HashMap::<String, usize>::new();
        for (at, (item, repo)) in library.enumerate() {
            match item.kind {
                "Skill" => skills.entry(&item.name).or_default().push((item, repo, at)),
                "MCP" => {
                    for name in launched(item) {
                        servers.entry(name).or_insert(at);
                    }
                }
                _ => {}
            }
        }
        let owner = |repo: &str| repo.split('/').next().unwrap_or(repo).to_lowercase();
        let skill = |choice: &Choice| {
            let folder = choice.path.as_deref().and_then(|p| p.rsplit('/').next());
            let names = [Some(choice.name.as_str()), folder];
            let from = choice.from.as_deref().unwrap_or_default();
            let all = names.into_iter().flatten().filter_map(|n| skills.get(n));
            let all = all.flatten().filter_map(|(item, repo, at)| {
                let rank = match repo {
                    Some(repo) if repo.eq_ignore_ascii_case(from) => 0,
                    Some(repo) if owner(repo) == owner(from) => 1,
                    // "vue-best-practices" from elsewhere is about the same.
                    // Any skill can be called "design".
                    _ if item.name.contains('-') => 2 + usize::from(repo.is_some()),
                    _ => return None,
                };
                Some((rank, &item.id, *at))
            });
            all.min().map(|(_, _, at)| at)
        };
        let server = |choice: &Choice| servers.get(choice.is.as_deref()?).copied();
        let table = counts().table;
        let skills = table.skills.iter().map(|one| (one, skill(one)));
        let servers = table.servers.iter().map(|one| (one, server(one)));
        let at = skills.chain(servers);
        let names = all.iter().flat_map(|item| match item.kind {
            "Skill" => vec![(false, item.name.to_lowercase())],
            "MCP" => {
                let names = launched(item).into_iter().chain([item.name.to_lowercase()]);
                names.map(|name| (true, name)).collect()
            }
            _ => vec![],
        });
        Self {
            at: at.filter_map(|(one, at)| Some((key(one), at?))).collect(),
            names: names.collect(),
        }
    }

    /// Where in the library it is.
    pub fn at(&self, choice: &'static Choice) -> Option<usize> {
        self.at.get(&key(choice)).copied()
    }

    /// Whether something here has its name.
    pub fn named(&self, choice: &Choice) -> bool {
        let server = choice.from.is_none();
        let mut names = [Some(&choice.name), choice.is.as_ref()]
            .into_iter()
            .flatten();
        names.any(|name| self.names.contains(&(server, name.to_lowercase())))
    }
}

impl Choice {
    /// Whether it's about a topic, such as design, and not a technology.
    pub fn topic(&self) -> bool {
        self.names.is_empty()
    }

    /// Whether to offer it to someone who doesn't have it.
    pub fn offer(&self, has: impl Fn(&str) -> bool) -> bool {
        // In a library, its collections say what it is about.
        (self.mentions.is_empty() || self.mentions.iter().any(|name| has(name)))
            && (self.path.is_some() || self.url.is_some() || self.args.is_some())
    }
}
