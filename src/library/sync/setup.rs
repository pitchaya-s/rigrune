//! What a repository and this computer have in common: resources by kind and
//! name, and the collections they are in. A repository keeps it in the layout
//! of a Claude Code plugin, with the collections in `rigrune.json`.
use super::git::{Changes, Git};
use crate::{
    deploy::{hash, valid_name},
    inventory::{Resource, harnesses},
    package::{
        Package,
        contents::{Contents, hook, server, tidy},
        safe_path,
    },
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const MANIFEST: &str = "rigrune.json";
const SERVERS: &str = ".mcp.json";

/// `Skill:name`, as in a shared collection.
pub(super) type Key = String;

pub(super) fn key(kind: &str, name: &str) -> Key {
    format!("{kind}:{name}")
}

pub(super) fn parts(key: &Key) -> (&str, &str) {
    key.split_once(':').unwrap_or(("", key))
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Collection {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default)]
    pub resources: BTreeSet<Key>,
    /// Harnesses it's deployed to at home, on the computers that sync it.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub harnesses: BTreeSet<String>,
}

#[derive(Clone, Default, PartialEq)]
pub(super) struct Setup {
    pub resources: BTreeMap<Key, Contents>,
    pub collections: BTreeMap<String, Collection>,
    pub tags: BTreeMap<Key, BTreeSet<String>>,
}

#[derive(Default, Serialize, Deserialize)]
struct Manifest {
    format: u8,
    #[serde(default)]
    collections: BTreeMap<String, Collection>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    tags: BTreeMap<Key, BTreeSet<String>>,
}

/// A repository at one commit.
#[derive(Default)]
pub(super) struct Snapshot {
    pub setup: Setup,
    /// What RigRune can't use, with the reason.
    pub skipped: Vec<(String, String)>,
    /// The parsed `.mcp.json`, whose other settings stay.
    servers: Map<String, Value>,
    paths: BTreeSet<String>,
    /// Where the manifest lists what was skipped.
    unread: BTreeMap<String, BTreeSet<Key>>,
}

/// Which resource a file belongs to, and its path inside that resource.
fn place(path: &str) -> Option<(Key, String)> {
    let (folder, rest) = path.split_once('/')?;
    match (folder, rest.split_once('/')) {
        ("skills", Some((name, inside))) => Some((key("Skill", name), inside.into())),
        ("agents", None) if rest.ends_with(".md") => Some((key("Agent", rest), String::new())),
        ("commands", None) if rest.ends_with(".md") => Some((key("Command", rest), String::new())),
        ("hooks", None) => {
            let name = rest.strip_suffix(".json")?;
            Some((key("Hook", name), String::new()))
        }
        ("hooks", Some((name, inside))) => Some((key("Hook", name), inside.into())),
        _ => None,
    }
}

/// The file in the repository for a path inside a resource. MCP servers share
/// one file.
fn file(key: &Key, inside: &str) -> Option<String> {
    let (kind, name) = parts(key);
    Some(match (kind, inside) {
        ("Skill", _) => format!("skills/{name}/{inside}"),
        ("Agent", _) => format!("agents/{name}"),
        ("Command", _) => format!("commands/{name}"),
        ("Hook", "") => format!("hooks/{name}.json"),
        ("Hook", _) => format!("hooks/{name}/{inside}"),
        _ => return None,
    })
}

/// Check one resource by the rules for shared collections, and give it the
/// form the library reads it back in.
pub(super) fn checked(key: &Key, mut contents: Contents) -> Result<Contents> {
    let (kind, name) = parts(key);
    ensure!(
        kind != "Skill" || !matches!(name, "agents" | "commands" | "hooks"),
        "The library uses this name for a folder"
    );
    ensure!(
        valid_name(name)
            && contents
                .keys()
                .all(|path| path.is_empty() || safe_path(path)),
        "It has a hidden file or a name RigRune can't use"
    );
    match kind {
        "MCP" => {
            let value = serde_json::from_slice(&contents[""])?;
            let item = Resource {
                id: String::new(),
                name: name.into(),
                kind: "MCP",
                path: SERVERS.into(),
                links: vec![],
                locations: BTreeMap::new(),
                readers: vec![],
                scope: String::new(),
                description: String::new(),
                server: Some(value),
                hook: None,
            };
            contents = server(&crate::mcp::canonical(&item)?);
        }
        "Hook" => {
            let text = contents.get("").context("Its .json file is missing")?;
            let text = hook(std::str::from_utf8(text)?)?;
            contents.insert(String::new(), text);
        }
        "Skill" => ensure!(contents.contains_key("SKILL.md"), "It has no SKILL.md"),
        _ => (),
    }
    let mut pack = Package::empty();
    pack.add(kind, name, &contents)?;
    pack.check()?;
    Ok(contents)
}

fn collection_name(name: &str) -> bool {
    name.len() <= 180
        && !name.chars().any(char::is_control)
        && name.split('/').all(|p| !p.is_empty() && p == p.trim())
}

impl Setup {
    /// Leave a resource out, wherever it's mentioned.
    pub fn forget(&mut self, key: &Key) {
        self.resources.remove(key);
        self.tags.remove(key);
        for collection in self.collections.values_mut() {
            collection.resources.remove(key);
        }
    }

    /// What tells this setup from any other.
    pub fn digest(&self) -> Result<String> {
        let resources = self.resources.iter().map(|(key, files)| {
            let files = files.iter().map(|(path, body)| (path, hash(body)));
            (key, files.collect::<BTreeMap<_, _>>())
        });
        let resources = resources.collect::<BTreeMap<_, _>>();
        Ok(hash(serde_json::to_vec(&(
            resources,
            &self.collections,
            &self.tags,
        ))?))
    }
}

impl Snapshot {
    /// Read the repository at `commit`. `fallback` names the collection for
    /// resources that no collection lists.
    pub fn read(git: &Git, commit: &str, fallback: &str) -> Result<Self> {
        let listed = git.list(commit)?;
        let wanted = listed
            .iter()
            .filter(|f| f.path == MANIFEST || f.path == SERVERS || place(&f.path).is_some())
            .collect::<Vec<_>>();
        let mut files = git.read(&wanted)?;
        let mut found = Self {
            paths: listed.iter().map(|file| file.path.clone()).collect(),
            ..Default::default()
        };
        let manifest = match files.remove(MANIFEST) {
            None => Manifest::default(),
            Some(text) => {
                let manifest: Manifest = serde_json::from_slice(&text)
                    .context("The repository's rigrune.json isn't valid. Correct it there first")?;
                ensure!(
                    manifest.format == 1,
                    "A newer RigRune wrote this repository. Update RigRune to sync with it"
                );
                manifest
            }
        };
        let mut resources = BTreeMap::<Key, Contents>::new();
        if let Some(text) = files.remove(SERVERS) {
            let text = String::from_utf8(text).context("The repository's .mcp.json isn't text")?;
            let doc = crate::inventory::parse_text(SERVERS.as_ref(), &text)
                .context("The repository's .mcp.json isn't valid. Correct it there first")?;
            found.servers = doc.as_object().cloned().unwrap_or_default();
            let servers = found.servers.get("mcpServers").and_then(Value::as_object);
            for (name, value) in servers.into_iter().flatten() {
                resources.insert(key("MCP", name), server(value));
            }
        }
        for (path, bytes) in files {
            // Git's own files, and Finder's.
            let name = path.rsplit('/').next().unwrap_or_default();
            if matches!(
                name,
                ".gitignore" | ".gitattributes" | ".gitkeep" | ".DS_Store"
            ) {
                continue;
            }
            if let Some((key, inside)) = place(&path) {
                resources.entry(key).or_default().insert(inside, bytes);
            }
        }
        // A link would be missing from the resource it belongs to.
        for path in wanted.iter().filter(|f| f.is_link()).map(|f| &f.path) {
            if let Some((key, _)) = place(path)
                && resources.remove(&key).is_some()
            {
                let reason = format!("{path} is a link");
                found.skipped.push((key, reason));
            }
        }
        for (key, contents) in resources {
            match checked(&key, contents) {
                Ok(contents) => {
                    found.setup.resources.insert(key, contents);
                }
                Err(error) => found.skipped.push((key, error.root_cause().to_string())),
            }
        }
        found.collect(manifest, fallback);
        Ok(found)
    }

    /// Take in the collections. People also edit `rigrune.json` by hand.
    fn collect(&mut self, manifest: Manifest, fallback: &str) {
        let setup = &mut self.setup;
        let skipped = self.skipped.iter().map(|(key, _)| key);
        let skipped = skipped.collect::<BTreeSet<_>>();
        for (name, collection) in &manifest.collections {
            let keys = collection.resources.iter().filter(|k| skipped.contains(k));
            self.unread.insert(name.clone(), keys.cloned().collect());
        }
        let known = |key: &Key| setup.resources.contains_key(key);
        let tools = harnesses().iter().map(|h| h.name).collect::<BTreeSet<_>>();
        setup.collections = manifest
            .collections
            .into_iter()
            .filter(|(name, _)| collection_name(name))
            .map(|(name, mut c)| {
                c.resources.retain(known);
                c.harnesses.retain(|h| tools.contains(h.as_str()));
                c.color = c.color.filter(|color| {
                    color.len() == 7
                        && color.starts_with('#')
                        && color[1..].bytes().all(|b| b.is_ascii_hexdigit())
                });
                c.icon = c.icon.filter(|icon| {
                    !icon.trim().is_empty()
                        && icon.len() <= 256
                        && !icon.chars().any(char::is_control)
                });
                (name, c)
            })
            .collect();
        setup.tags = manifest
            .tags
            .into_iter()
            .filter(|(key, tags)| known(key) && !tags.is_empty())
            .collect();
        // Someone added these with Git.
        let listed = setup.collections.values().flat_map(|c| &c.resources);
        let listed = listed.cloned().collect::<BTreeSet<_>>();
        let loose = setup.resources.keys().filter(|key| !listed.contains(*key));
        let loose = loose.cloned().collect::<Vec<_>>();
        if !loose.is_empty() {
            let mut names = setup.collections.keys();
            let name = match (names.next(), names.next()) {
                (Some(only), None) => only.clone(),
                _ => fallback.to_owned(),
            };
            let home = setup.collections.entry(name).or_default();
            home.resources.extend(loose);
        }
    }

    /// The files to write so that the repository holds `next` instead.
    pub fn changes(&self, next: &Setup) -> Result<Changes> {
        let now = &self.setup;
        let mut changes = Changes::new();
        for (key, contents) in &now.resources {
            let kept = next.resources.get(key);
            for inside in contents.keys() {
                if kept.is_none_or(|kept| !kept.contains_key(inside))
                    && let Some(path) = file(key, inside)
                {
                    changes.insert(path, None);
                }
            }
        }
        for (key, contents) in &next.resources {
            let old = now.resources.get(key);
            for (inside, bytes) in contents {
                if old.and_then(|old| old.get(inside)) != Some(bytes)
                    && let Some(path) = file(key, inside)
                {
                    changes.insert(path, Some(bytes.clone()));
                }
            }
        }
        let servers = |setup: &Setup| -> Result<Map<String, Value>> {
            let all = setup.resources.iter().filter(|(k, _)| parts(k).0 == "MCP");
            all.map(|(k, c)| Ok((parts(k).1.to_owned(), serde_json::from_slice(&c[""])?)))
                .collect()
        };
        let (before, after) = (servers(now)?, servers(next)?);
        if before != after {
            let mut doc = self.servers.clone();
            let table = doc.entry("mcpServers").or_insert_with(|| json!({}));
            let table = table.as_object_mut();
            let table =
                table.context("`mcpServers` in the repository's .mcp.json isn't a table")?;
            for name in before.keys().filter(|name| !after.contains_key(*name)) {
                table.remove(name);
            }
            for (name, value) in after {
                if before.get(&name) != Some(&value) {
                    table.insert(name, value);
                }
            }
            changes.insert(SERVERS.into(), Some(tidy(&Value::Object(doc)).into_bytes()));
        }
        if now.collections != next.collections || now.tags != next.tags {
            let mut manifest = Manifest {
                format: 1,
                collections: next.collections.clone(),
                tags: next.tags.clone(),
            };
            // What RigRune can't read there keeps its place.
            for (name, keys) in &self.unread {
                if let Some(collection) = manifest.collections.get_mut(name) {
                    collection.resources.extend(keys.iter().cloned());
                }
            }
            let text = tidy(&serde_json::to_value(manifest)?);
            changes.insert(MANIFEST.into(), Some(text.into_bytes()));
        }
        debug_assert!(
            changes
                .iter()
                .all(|(p, b)| b.is_some() || self.paths.contains(p))
        );
        Ok(changes)
    }
}

fn set<T: Ord + Clone>(
    base: &BTreeSet<T>,
    ours: &BTreeSet<T>,
    theirs: &BTreeSet<T>,
) -> BTreeSet<T> {
    // What either side added, without what either side took out.
    ours.union(theirs)
        .filter(|x| !base.contains(*x) || ours.contains(*x) && theirs.contains(*x))
        .cloned()
        .collect()
}

fn one<T: PartialEq + Clone>(base: &T, ours: &T, theirs: &T) -> T {
    if theirs == base { ours } else { theirs }.clone()
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Side {
    /// This computer's version.
    Here,
    Repository,
}

/// Bring together what changed on both sides since `base`. Returns the
/// resources that both changed in ways that don't fit together. They keep this
/// computer's version until someone chooses.
pub(super) fn merge(
    base: &Setup,
    ours: &Setup,
    theirs: &Setup,
    choices: &BTreeMap<Key, Side>,
    blend: impl Fn(&Key, &Contents, &Contents, &Contents) -> Result<Option<Contents>>,
) -> Result<(Setup, Vec<Key>)> {
    let mut next = Setup::default();
    let empty = Collection::default();
    let names = ours.collections.keys().chain(theirs.collections.keys());
    for name in names.collect::<BTreeSet<_>>() {
        let (b, o, t) = (
            base.collections.get(name),
            ours.collections.get(name),
            theirs.collections.get(name),
        );
        // One side deleted it, and the other left it as it was.
        if b.is_some() && (o.is_none() && t == b || t.is_none() && o == b) {
            continue;
        }
        let (b, o, t) = (
            b.unwrap_or(&empty),
            o.or(b).unwrap_or(&empty),
            t.or(b).unwrap_or(&empty),
        );
        next.collections.insert(
            name.clone(),
            Collection {
                color: one(&b.color, &o.color, &t.color),
                icon: one(&b.icon, &o.icon, &t.icon),
                resources: set(&b.resources, &o.resources, &t.resources),
                harnesses: set(&b.harnesses, &o.harnesses, &t.harnesses),
            },
        );
    }
    let listed = next.collections.values().flat_map(|c| &c.resources);
    let listed = listed.cloned().collect::<BTreeSet<_>>();
    let mut conflicts = vec![];
    let keys = ours.resources.keys().chain(theirs.resources.keys());
    for key in keys.collect::<BTreeSet<_>>() {
        let (b, o, t) = (
            base.resources.get(key),
            ours.resources.get(key),
            theirs.resources.get(key),
        );
        let result = if o == t {
            o.cloned()
        } else if t == b || o == b {
            let changed = if t == b { o } else { t };
            // Out of one collection, but someone put it in another.
            changed.or(b.filter(|_| listed.contains(key))).cloned()
        } else {
            let both = match (b, o, t) {
                (Some(b), Some(o), Some(t)) => blend(key, b, o, t)?,
                _ => None,
            };
            match (both, choices.get(key)) {
                (Some(both), _) => Some(both),
                (None, Some(Side::Repository)) => t.cloned(),
                (None, choice) => {
                    if choice.is_none() {
                        conflicts.push(key.clone());
                    }
                    o.cloned()
                }
            }
        };
        if let Some(contents) = result {
            next.resources.insert(key.clone(), contents);
        }
    }
    // A choice can bring back a resource that one side took out.
    for (key, _) in choices
        .iter()
        .filter(|(k, _)| next.resources.contains_key(*k))
    {
        for side in [ours, theirs] {
            for (name, _) in side
                .collections
                .iter()
                .filter(|(_, c)| c.resources.contains(key))
            {
                if let Some(c) = next.collections.get_mut(name) {
                    c.resources.insert(key.clone());
                }
            }
        }
    }
    for collection in next.collections.values_mut() {
        collection
            .resources
            .retain(|key| next.resources.contains_key(key));
    }
    let listed = next.collections.values().flat_map(|c| &c.resources);
    let listed = listed.cloned().collect::<BTreeSet<_>>();
    next.resources
        .retain(|key, _| listed.contains(key) || conflicts.contains(key));
    let none = BTreeSet::new();
    for key in next.resources.keys() {
        let of = |setup: &Setup| setup.tags.get(key).unwrap_or(&none).clone();
        let tags = set(&of(base), &of(ours), &of(theirs));
        if !tags.is_empty() {
            next.tags.insert(key.clone(), tags);
        }
    }
    Ok((next, conflicts))
}
