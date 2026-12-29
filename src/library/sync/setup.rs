//! What a repository and this computer have in common: resources by kind and
//! name, and the collections they are in. A repository keeps it in the layout
//! of a Claude Code plugin, with the collections in `rigrune.json`.
use super::{
    files::{self, Files},
    git::{Changes, Git},
    notes::{self, Notes},
    text,
};
use crate::{
    deploy::{
        files::{MAX_BYTES, MAX_FILES},
        hash, valid_name,
    },
    inventory::{Resource, harnesses},
    mcp,
    memory::INDEX,
    native::instructions,
    package::{
        Package,
        contents::{Contents, hook, server, tidy},
        discovery::{FILE_LIMIT, valid_folder, valid_repo, valid_revision},
        plain_path, safe_path,
    },
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const MANIFEST: &str = "rigrune.json";
const SERVERS: &str = ".mcp.json";
/// The settings for every harness, and their file in the repository.
pub(super) const CONFIG: &str = "Config";
const SETTINGS: &str = "rigrune.toml";
/// Lists what both sides have in no collection that both have. Only in commits
/// that stay on this computer.
const LOOSE: &str = "On its way (RigRune)";

/// `Skill:name`, as in a shared collection.
pub(super) type Key = String;

pub(super) fn key(kind: &str, name: &str) -> Key {
    format!("{kind}:{name}")
}

pub(super) fn parts(key: &Key) -> (&str, &str) {
    key.split_once(':').unwrap_or(("", key))
}

pub(super) fn config() -> Key {
    key(CONFIG, "config.toml")
}

/// The key of a change to a collection itself.
pub(super) fn collection(name: &str) -> Key {
    key("Collection", name)
}

/// Whether it's of a kind that no collection has.
fn alone(key: &Key) -> bool {
    [notes::KIND, CONFIG].contains(&parts(key).0)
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

/// The repository on GitHub that a resource is from, while it's the same as
/// there.
#[derive(Clone, PartialEq)]
pub(super) struct Source {
    /// `OWNER/NAME@COMMIT`
    pub origin: String,
    pub path: String,
}

impl Source {
    /// What it's a version of, at any commit.
    pub fn of(&self) -> String {
        let repository = self.origin.split('@').next().unwrap_or_default();
        format!("{repository}/{}", self.path)
    }
}

#[derive(Clone, Default, PartialEq)]
pub(super) struct Setup {
    pub resources: BTreeMap<Key, Files>,
    pub collections: BTreeMap<String, Collection>,
    pub tags: BTreeMap<Key, BTreeSet<String>>,
    /// What resources are called whose key is another name, because the
    /// repository has several by that name.
    pub names: BTreeMap<Key, String>,
    pub sources: BTreeMap<Key, Source>,
}

#[derive(Default, Serialize, Deserialize)]
struct Manifest {
    format: u8,
    #[serde(default)]
    collections: BTreeMap<String, Collection>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    tags: BTreeMap<Key, BTreeSet<String>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    names: BTreeMap<Key, String>,
    /// The path of each resource, by the repository and commit it's from.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    sources: BTreeMap<String, BTreeMap<Key, String>>,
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
    /// The collection for resources that none lists, those resources, and
    /// whether it's only there for them.
    loose: Option<(String, Vec<Key>, bool)>,
    /// Where the manifest lists what was skipped.
    unread: BTreeMap<String, BTreeSet<Key>>,
    /// The index of each project's notes.
    pub indexes: BTreeMap<String, String>,
}

/// Which resource a file belongs to, and its path inside that resource.
fn place(path: &str) -> Option<(Key, String)> {
    if path == SETTINGS {
        return Some((config(), String::new()));
    }
    let (folder, rest) = path.split_once('/')?;
    match (folder, rest.split_once('/')) {
        ("skills", Some((name, inside))) => Some((key("Skill", name), inside.into())),
        ("agents", None) if rest.ends_with(".md") => Some((key("Agent", rest), String::new())),
        ("commands", None) if rest.ends_with(".md") => Some((key("Command", rest), String::new())),
        ("instructions", None) if rest.ends_with(".md") && !instructions::partial(rest) => {
            Some((key(instructions::KIND, rest), String::new()))
        }
        ("hooks", None) => {
            let name = rest.strip_suffix(".json")?;
            Some((key("Hook", name), String::new()))
        }
        ("hooks", Some((name, inside))) => Some((key("Hook", name), inside.into())),
        (notes::FOLDER, Some(_)) if rest.ends_with(".md") => {
            Some((key(notes::KIND, rest), String::new()))
        }
        _ => None,
    }
}

/// The file in the repository for a path inside a resource. MCP servers share
/// one file, and so do the lines about a project's notes.
fn file(key: &Key, inside: &str) -> Option<String> {
    let (kind, name) = parts(key);
    Some(match (kind, inside) {
        ("Skill", _) => format!("skills/{name}/{inside}"),
        ("Agent", _) => format!("agents/{name}"),
        ("Command", _) => format!("commands/{name}"),
        (instructions::KIND, _) => format!("instructions/{name}"),
        ("Hook", "") => format!("hooks/{name}.json"),
        ("Hook", _) => format!("hooks/{name}/{inside}"),
        (CONFIG, "") => SETTINGS.into(),
        (notes::KIND, "") if !name.ends_with(&format!("/{INDEX}")) => {
            format!("{}/{name}", notes::FOLDER)
        }
        _ => return None,
    })
}

/// Check a resource called `name` by the rules for installing one, and give it
/// the form the library reads it back in.
pub(super) fn checked(kind: &str, name: &str, files: Files) -> Result<Files> {
    ensure!(
        valid_name(name) && files.keys().all(|path| path.is_empty() || plain_path(path)),
        "It has a hidden file or a name RigRune can't use"
    );
    if kind == CONFIG {
        let text = text(&files::only(&files)?).context("It isn't text")?;
        crate::config::check(&text)?;
        return Ok(files);
    }
    if kind == "Skill" {
        ensure!(files.contains_key("SKILL.md"), "It has no SKILL.md");
        ensure!(
            files.len() <= MAX_FILES,
            "It has more than {MAX_FILES} files"
        );
        let large = files.values().any(|file| file.size as u64 > FILE_LIMIT);
        ensure!(!large, "It has a file over 32 MB");
        let size = files.values().map(|file| file.size).sum::<usize>();
        ensure!(size <= MAX_BYTES, "It is larger than 256 MB");
        return Ok(files);
    }
    ensure!(
        files.keys().all(|path| path.is_empty() || safe_path(path)),
        "It has a file that may hold a key"
    );
    let mut contents = files::plain(&files);
    let mut pack = Package::empty();
    // Someone's own computers can have a program in the same place. What
    // follows the home folder is a full path too.
    pack.local = true;
    let mut home = "";
    match kind {
        "MCP" => {
            let mut value: Value = serde_json::from_slice(&contents[""])?;
            let path = value["command"]
                .as_str()
                .and_then(|command| command.strip_prefix(mcp::HOME));
            if let Some(path) = path.filter(|path| path.starts_with('/')) {
                (home, value["command"]) = (mcp::HOME, json!(path));
            }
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
            contents = server(&mcp::canonical(&item)?);
        }
        "Hook" => {
            let text = contents.get("").context("Its .json file is missing")?;
            let text = hook(std::str::from_utf8(text)?)?;
            contents.insert(String::new(), text);
        }
        _ => (),
    }
    pack.add(kind, name, &contents)?;
    pack.check()?;
    if !home.is_empty() {
        let mut value: Value = serde_json::from_slice(&contents[""])?;
        let path = value["command"].as_str().unwrap_or_default();
        value["command"] = json!(format!("{home}{path}"));
        contents = server(&value);
    }
    Ok(files::held(contents))
}

fn collection_name(name: &str) -> bool {
    name.len() <= 180
        && !name.chars().any(char::is_control)
        && name.split('/').all(|p| !p.is_empty() && p == p.trim())
}

impl Setup {
    /// The collections each resource is in.
    pub fn homes(&self) -> BTreeMap<&Key, BTreeSet<&str>> {
        let mut found = BTreeMap::<_, BTreeSet<_>>::new();
        for (name, collection) in &self.collections {
            for key in &collection.resources {
                found.entry(key).or_default().insert(name.as_str());
            }
        }
        found
    }

    /// Leave a resource out, wherever it's mentioned.
    pub fn forget(&mut self, key: &Key) {
        self.resources.remove(key);
        self.tags.remove(key);
        self.names.remove(key);
        self.sources.remove(key);
        for collection in self.collections.values_mut() {
            collection.resources.remove(key);
        }
    }

    /// Take a resource from another setup, without the collections it's in.
    fn copy(&mut self, key: &Key, from: &Self) {
        fn copy<T: Clone>(key: &Key, from: &BTreeMap<Key, T>, to: &mut BTreeMap<Key, T>) {
            match from.get(key) {
                Some(value) => _ = to.insert(key.clone(), value.clone()),
                None => _ = to.remove(key),
            }
        }
        copy(key, &from.resources, &mut self.resources);
        copy(key, &from.tags, &mut self.tags);
        copy(key, &from.names, &mut self.names);
        copy(key, &from.sources, &mut self.sources);
    }

    /// What a resource is called.
    pub fn name<'a>(&'a self, key: &'a Key) -> &'a str {
        self.names.get(key).map_or(parts(key).1, String::as_str)
    }

    /// What tells this setup from any other.
    pub fn digest(&self) -> Result<String> {
        let resources = self.resources.iter().map(|(key, files)| {
            let files = files.iter().map(|(path, file)| (path, file.id));
            (key, files.collect::<BTreeMap<_, _>>())
        });
        let resources = resources.collect::<BTreeMap<_, _>>();
        Ok(hash(serde_json::to_vec(&(
            resources,
            &self.collections,
            &self.tags,
            &self.names,
        ))?))
    }
}

impl Snapshot {
    /// Read the repository at `commit`. `fallback` names the collection for
    /// resources that no collection lists.
    pub fn read(git: &Git, commit: &str, fallback: &str) -> Result<Self> {
        let listed = git.list(commit)?;
        let mut found = Self {
            paths: listed.iter().map(|file| file.path.clone()).collect(),
            ..Default::default()
        };
        // Skills can be large. The rest is read now.
        let mut links = vec![];
        let (mut skills, mut wanted) = (vec![], vec![]);
        for file in listed {
            let own = file.path == MANIFEST || file.path == SERVERS;
            match (place(&file.path), file.blob) {
                (None, _) if !own => (),
                (at, None) => links.extend(at.map(|(key, _)| (key, file.path))),
                (Some((key, inside)), Some(blob)) if parts(&key).0 == "Skill" => {
                    skills.push((key, inside, blob));
                }
                (_, Some(blob)) => wanted.push((file.path, blob)),
            }
        }
        let size = wanted.iter().map(|(_, blob)| blob.size).sum::<usize>();
        ensure!(
            size <= MAX_BYTES,
            "The agents, commands and hooks in this repository are too large to sync"
        );
        let bytes = git.load(&wanted.iter().map(|(_, blob)| blob).collect::<Vec<_>>())?;
        let wanted = wanted.into_iter().map(|(path, _)| path);
        let mut files = wanted.zip(bytes).collect::<Contents>();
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
        let mut resources = BTreeMap::<Key, Files>::new();
        if let Some(text) = files.remove(SERVERS) {
            let text = String::from_utf8(text).context("The repository's .mcp.json isn't text")?;
            let doc = crate::inventory::parse_text(SERVERS.as_ref(), &text)
                .context("The repository's .mcp.json isn't valid. Correct it there first")?;
            found.servers = doc.as_object().cloned().unwrap_or_default();
            let servers = found.servers.get("mcpServers").and_then(Value::as_object);
            for (name, value) in servers.into_iter().flatten() {
                resources.insert(key("MCP", name), files::held(server(value)));
            }
        }
        let rest = files.into_iter().filter_map(|(path, bytes)| {
            let (key, inside) = place(&path)?;
            Some((key, inside, bytes.into()))
        });
        for (key, inside, blob) in rest.chain(skills) {
            // Git's own files, and Finder's.
            let name = inside.rsplit('/').next().unwrap_or_default();
            if matches!(
                name,
                ".gitignore" | ".gitattributes" | ".gitkeep" | ".DS_Store"
            ) {
                continue;
            }
            resources.entry(key).or_default().insert(inside, blob);
        }
        // A link would be missing from the resource it belongs to.
        for (key, path) in links {
            if resources.remove(&key).is_some() {
                found.skipped.push((key, format!("{path} is a link")));
            }
        }
        let (notes, resources) = resources
            .into_iter()
            .partition::<Vec<_>, _>(|(key, _)| parts(key).0 == notes::KIND);
        found.notes(notes);
        for (key, contents) in resources {
            let (kind, slot) = parts(&key);
            let name = manifest.names.get(&key).map_or(slot, String::as_str);
            match checked(kind, name, contents) {
                Ok(contents) => {
                    found.setup.resources.insert(key, contents);
                }
                Err(error) => found.skipped.push((key, error.root_cause().to_string())),
            }
        }
        found.collect(manifest, fallback);
        Ok(found)
    }

    /// Leave out skills whose SKILL.md nothing could read. `known` has the
    /// ones that are on this computer already.
    pub fn check(&mut self, git: &Git, known: &Setup) -> Result<()> {
        let skills = self.setup.resources.iter().filter(|(key, files)| {
            parts(key).0 == "Skill" && known.resources.get(*key) != Some(files)
        });
        let skills = skills.map(|(key, files)| (key.clone(), files["SKILL.md"].clone()));
        let mut wrong = vec![];
        for skills in skills.collect::<Vec<_>>().chunks(1000) {
            let small = skills.iter().filter(|(_, file)| file.size <= 2_000_000);
            let texts = git.load(&small.clone().map(|(_, file)| file).collect::<Vec<_>>())?;
            let read = small.zip(texts).filter(|(_, bytes)| text(bytes).is_some());
            let read = read.map(|((key, _), _)| key).collect::<BTreeSet<_>>();
            let rest = skills.iter().map(|(key, _)| key);
            wrong.extend(rest.filter(|key| !read.contains(key)).cloned());
        }
        for key in wrong {
            for (name, collection) in &self.setup.collections {
                if collection.resources.contains(&key) {
                    let unread = self.unread.entry(name.clone()).or_default();
                    unread.insert(key.clone());
                }
            }
            self.setup.forget(&key);
            self.skipped.push((key, "Its SKILL.md isn't text".into()));
        }
        Ok(())
    }

    /// Take in the notes, with the lines about them in each project's index.
    fn notes(&mut self, files: Vec<(Key, Files)>) {
        let mut projects = BTreeMap::<String, BTreeMap<String, String>>::new();
        for (key, contents) in files {
            let mut contents = files::plain(&contents);
            let place = notes::place(&key).filter(|(project, file)| notes::valid(project, file));
            let words = contents.remove("").and_then(|bytes| text(&bytes));
            match (place, words) {
                (Some((project, file)), Some(words)) => {
                    let files = projects.entry(project.into()).or_default();
                    files.insert(file.into(), words);
                }
                (None, _) => {
                    let reason = "RigRune can't use its name".into();
                    self.skipped.push((key, reason));
                }
                (_, None) => self.skipped.push((key, "It isn't text".into())),
            }
        }
        for (project, mut files) in projects {
            let index = files.remove(INDEX).unwrap_or_default();
            for (file, contents) in notes::units(&index, &files, []) {
                let key = key(notes::KIND, &format!("{project}/{file}"));
                self.setup.resources.insert(key, files::held(contents));
            }
            self.indexes.insert(project, index);
        }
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
        let known = |key: &Key| setup.resources.contains_key(key) && !alone(key);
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
        let names = manifest.names.into_iter();
        setup.names = names
            .filter(|(key, name)| known(key) && valid_name(name))
            .collect();
        let sources = manifest.sources.into_iter().filter(|(origin, _)| {
            let parts = origin.split_once('@');
            parts.is_some_and(|(repo, commit)| valid_repo(repo) && valid_revision(commit))
        });
        let sources = sources.flat_map(|(origin, all)| {
            let all = all.into_iter();
            all.map(move |(key, path)| {
                let origin = origin.clone();
                (key, Source { origin, path })
            })
        });
        setup.sources = sources
            .filter(|(key, source)| known(key) && valid_folder(&source.path))
            .collect();
        // Someone added these with Git.
        let listed = setup.collections.values().flat_map(|c| &c.resources);
        let listed = listed.cloned().collect::<BTreeSet<_>>();
        let loose = setup.resources.keys();
        let loose = loose.filter(|key| known(key) && !listed.contains(*key));
        let loose = loose.cloned().collect::<Vec<_>>();
        if !loose.is_empty() {
            let mut names = setup.collections.keys();
            let name = match (names.next(), names.next()) {
                (Some(only), None) => only.clone(),
                _ => fallback.to_owned(),
            };
            let new = !setup.collections.contains_key(&name);
            let home = setup.collections.entry(name.clone()).or_default();
            home.resources.extend(loose.iter().cloned());
            self.loose = Some((name, loose, new));
        }
    }

    /// RigRune 0.1.0-beta.8 and older leave instructions in the repository, but
    /// drop them from the lists in `rigrune.json`. Nobody chose that, so
    /// neither side counts as changed and this computer's lists go back in.
    pub fn unlisted(&mut self, base: &mut Setup) {
        let Some((name, keys, new)) = self.loose.take() else {
            return;
        };
        let old = |key: &Key| {
            let mut lists = base.collections.iter();
            parts(key).0 == instructions::KIND
                && lists.any(|(other, list)| *other != name && list.resources.contains(key))
        };
        let dropped = keys.into_iter().filter(old).collect::<Vec<_>>();
        let Some(home) = self.setup.collections.get_mut(&name) else {
            return;
        };
        home.resources.retain(|key| !dropped.contains(key));
        if new && home.resources.is_empty() {
            self.setup.collections.remove(&name);
        }
        for key in dropped {
            for collection in base.collections.values_mut() {
                collection.resources.remove(&key);
            }
            base.tags.remove(&key);
            base.names.remove(&key);
        }
    }

    /// The files to write so that the repository holds `next` instead.
    pub fn changes(&self, next: &Setup, notes: &Notes) -> Result<Changes> {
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
            all.map(|(k, c)| {
                let definition = serde_json::from_slice(&files::only(c)?)?;
                Ok((parts(k).1.to_owned(), definition))
            })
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
            changes.insert(
                SERVERS.into(),
                Some(tidy(&Value::Object(doc)).into_bytes().into()),
            );
        }
        for project in notes.folders.keys() {
            let wanted = notes::of(next, project);
            if notes::of(now, project) == wanted {
                continue;
            }
            let theirs = self.indexes.get(project).map(String::as_str);
            let index = match wanted.is_empty() {
                true => String::new(),
                false => notes.index(project, theirs, now, next),
            };
            let path = format!("{}/{project}/{INDEX}", notes::FOLDER);
            if !index.trim().is_empty() {
                changes.insert(path, Some(index.into_bytes().into()));
            } else if self.paths.contains(&path) {
                changes.insert(path, None);
            }
        }
        if (&now.collections, &now.tags) != (&next.collections, &next.tags)
            || (&now.names, &now.sources) != (&next.names, &next.sources)
        {
            let mut manifest = Manifest {
                format: 1,
                collections: next.collections.clone(),
                tags: next.tags.clone(),
                names: next.names.clone(),
                sources: BTreeMap::new(),
            };
            for (key, source) in &next.sources {
                let all = manifest.sources.entry(source.origin.clone()).or_default();
                all.insert(key.clone(), source.path.clone());
            }
            // What RigRune can't read there keeps its place.
            for (name, keys) in &self.unread {
                if let Some(collection) = manifest.collections.get_mut(name) {
                    collection.resources.extend(keys.iter().cloned());
                }
            }
            let text = tidy(&serde_json::to_value(manifest)?);
            changes.insert(MANIFEST.into(), Some(text.into_bytes().into()));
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

/// What a side becomes when some of its changes wait. Finds what can't go
/// without those, and adds it to `waits`.
pub(super) fn hold(now: &Setup, next: &Setup, waits: &mut BTreeSet<Key>) -> Setup {
    let mut held = next.clone();
    if waits.is_empty() {
        return held;
    }
    let (was, will) = (now.homes(), next.homes());
    held.collections
        .retain(|name, _| now.collections.contains_key(name) || !waits.contains(&collection(name)));
    for (key, homes) in &will {
        let known = now.resources.get(*key);
        let left = homes.iter().filter(|c| held.collections.contains_key(**c));
        let left = left.copied().collect::<BTreeSet<_>>();
        // Nothing would list it, or nothing else changes about it.
        let same = known == next.resources.get(*key)
            && was.get(key) == Some(&left)
            && now.tags.get(*key) == next.tags.get(*key);
        if left.is_empty() || left.len() < homes.len() && same {
            waits.insert((*key).clone());
        }
    }
    for collection in held.collections.values_mut() {
        collection.resources.retain(|key| !waits.contains(key));
    }
    for key in waits.clone() {
        held.copy(&key, now);
        if !held.resources.contains_key(&key) {
            continue;
        }
        for name in was.get(&key).into_iter().flatten() {
            // One that would go away stays for it.
            let home = held.collections.entry((*name).into()).or_insert_with(|| {
                waits.insert(collection(name));
                Collection::default()
            });
            home.resources.insert(key.clone());
        }
    }
    for (name, old) in &now.collections {
        if waits.contains(&collection(name)) {
            let kept = held.collections.entry(name.clone()).or_default();
            kept.color.clone_from(&old.color);
            kept.icon.clone_from(&old.icon);
            kept.harnesses.clone_from(&old.harnesses);
        }
    }
    held
}

/// What to compare both sides with the next time, when they aren't both at
/// `next` yet. Merging from it leads to `next` again. What waits on its way
/// here counts as unchanged here, and the same goes for the repository.
pub(super) fn agreed(base: &Setup, next: &Setup, ours: &Setup, theirs: &Setup) -> Setup {
    fn pick<T: PartialEq>(base: T, next: &T, ours: T, theirs: T) -> T {
        if theirs == *next {
            ours
        } else if ours == *next {
            theirs
        } else {
            base
        }
    }
    fn each<T: Ord + Clone>([base, next, ours, theirs]: [&BTreeSet<T>; 4]) -> BTreeSet<T> {
        let had = |x: &&T| {
            let [b, n, o, t] = [base, next, ours, theirs].map(|set| set.contains(*x));
            pick(b, &n, o, t)
        };
        let all = ours.union(theirs).chain(base);
        all.filter(had).cloned().collect()
    }
    fn all<T: PartialEq + Clone>(sides: [&BTreeMap<Key, T>; 4]) -> BTreeMap<Key, T> {
        let keys = sides.iter().flat_map(|side| side.keys());
        let found = keys.collect::<BTreeSet<_>>().into_iter().filter_map(|key| {
            let [b, n, o, t] = sides.map(|side| side.get(key));
            Some((key.clone(), pick(b, &n, o, t)?.clone()))
        });
        found.collect()
    }
    let sides = [base, next, ours, theirs];
    let mut found = Setup {
        resources: all(sides.map(|s| &s.resources)),
        names: all(sides.map(|s| &s.names)),
        sources: all(sides.map(|s| &s.sources)),
        ..Default::default()
    };
    let none = BTreeSet::new();
    let tagged = ours.tags.keys().chain(theirs.tags.keys());
    for key in tagged.collect::<BTreeSet<_>>() {
        let tags = each(sides.map(|s| s.tags.get(key).unwrap_or(&none)));
        if !tags.is_empty() {
            found.tags.insert(key.clone(), tags);
        }
    }
    let empty = Collection::default();
    let names = ours.collections.keys().chain(theirs.collections.keys());
    for name in names.collect::<BTreeSet<_>>() {
        let [b, n, o, t] = sides.map(|s| s.collections.get(name));
        let collection = match (o, t) {
            (Some(o), Some(t)) => {
                let (b, n) = (b.unwrap_or(&empty), n.unwrap_or(&empty));
                let sides = [b, n, o, t];
                let [color, icon] = [
                    sides.map(|c| c.color.as_ref()),
                    sides.map(|c| c.icon.as_ref()),
                ]
                .map(|[b, n, o, t]| pick(b, &n, o, t).cloned());
                Collection {
                    color,
                    icon,
                    resources: each(sides.map(|c| &c.resources)),
                    harnesses: each(sides.map(|c| &c.harnesses)),
                }
            }
            // One that goes away was the same on both sides, and nothing else
            // tells it from a new one.
            (Some(only), None) | (None, Some(only)) if n.is_none() => only.clone(),
            _ => continue,
        };
        found.collections.insert(name.clone(), collection);
    }
    // A list needs what is in it, and only what a list has is read back.
    for key in found.homes().into_keys().cloned().collect::<Vec<_>>() {
        if !found.resources.contains_key(&key) {
            let mut sides = [ours, theirs, base].into_iter();
            if let Some(side) = sides.find(|side| side.resources.contains_key(&key)) {
                let tags = found.tags.remove(&key);
                found.copy(&key, side);
                found.tags.remove(&key);
                found.tags.extend(tags.map(|tags| (key, tags)));
            }
        }
    }
    let listed = found.homes();
    let loose = found.resources.keys();
    let loose = loose.filter(|key| !alone(key) && !listed.contains_key(key));
    let loose = loose.cloned().collect::<BTreeSet<_>>();
    if !loose.is_empty() {
        let home = found.collections.entry(LOOSE.into()).or_default();
        home.resources = loose;
    }
    found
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
    blend: impl Fn(&Key, &Files, &Files, &Files) -> Result<Option<Files>>,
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
            let empty = Files::new();
            let both = match (b, o, t) {
                (Some(b), Some(o), Some(t)) => blend(key, b, o, t)?,
                // The same note can have another line in the index, and two
                // configs can have different settings.
                (None, Some(o), Some(t)) if alone(key) => blend(key, &empty, o, t)?,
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
        .retain(|key, _| listed.contains(key) || conflicts.contains(key) || alone(key));
    let none = BTreeSet::new();
    for key in next.resources.keys() {
        let of = |setup: &Setup| setup.tags.get(key).unwrap_or(&none).clone();
        let tags = set(&of(base), &of(ours), &of(theirs));
        if !tags.is_empty() {
            next.tags.insert(key.clone(), tags);
        }
    }
    for (key, files) in &next.resources {
        if let Some(name) = [theirs, ours].iter().find_map(|s| s.names.get(key)) {
            next.names.insert(key.clone(), name.clone());
        }
        // The repository's word counts while it has the same files. Otherwise
        // two computers that got them separately would correct each other.
        let same = |s: &&&Setup| s.resources.get(key) == Some(files);
        let source = |s: &&Setup| s.sources.get(key).cloned();
        if let Some(source) = [theirs, ours].iter().filter(same).find_map(source) {
            next.sources.insert(key.clone(), source);
        }
    }
    Ok((next, conflicts))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same edits every time.
    struct Dice(u64);

    impl Dice {
        fn roll(&mut self, sides: u64) -> u64 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1);
            (self.0 >> 33) % sides
        }

        /// Change some of a setup, the way one computer would.
        fn edit(&mut self, setup: &Setup) -> Setup {
            let mut new = setup.clone();
            for _ in 0..self.roll(6) {
                let key = key("Skill", &format!("s{}", self.roll(5)));
                let name = ["A", "B", "B/C", "D"][self.roll(4) as usize].to_owned();
                match self.roll(8) {
                    0 | 1 => {
                        let text = format!("version {}", self.roll(1000)).into_bytes();
                        let files = files::held([("SKILL.md".to_owned(), text)].into());
                        new.resources.insert(key.clone(), files);
                        let home = new.collections.entry(name).or_default();
                        home.resources.insert(key);
                    }
                    2 if new.resources.contains_key(&key) => {
                        let home = new.collections.entry(name).or_default();
                        home.resources.insert(key);
                    }
                    3 => {
                        if let Some(home) = new.collections.get_mut(&name) {
                            home.resources.remove(&key);
                        }
                    }
                    4 => new.forget(&key),
                    5 => _ = new.collections.remove(&name),
                    6 => {
                        let home = new.collections.entry(name).or_default();
                        home.icon = Some(format!("icon {}", self.roll(1000)));
                    }
                    7 if new.resources.contains_key(&key) => {
                        let tag = format!("tag {}", self.roll(3));
                        new.tags.entry(key).or_default().insert(tag);
                    }
                    _ => (),
                }
            }
            let listed = new.homes().into_keys().cloned().collect::<BTreeSet<_>>();
            new.resources.retain(|key, _| listed.contains(key));
            new.tags.retain(|key, _| listed.contains(key));
            new
        }

        /// Some of the changes that a review has a row for.
        fn some(&mut self, from: &Setup, to: &Setup) -> BTreeSet<Key> {
            let rows = super::super::rows(from, to, true, |_| vec![]);
            let keys = rows.iter().map(|row| row["key"].as_str().unwrap());
            let keys = keys.filter(|_| self.roll(3) == 0);
            keys.map(str::to_owned).collect()
        }
    }

    #[test]
    fn changes_that_wait_come_later_and_nothing_else_changes() {
        let mut dice = Dice(7);
        let mut waited = 0;
        for round in 0..3_000 {
            let base = dice.edit(&first());
            let (ours, theirs) = (dice.edit(&base), dice.edit(&base));
            let merge = |b: &Setup, o: &Setup, t: &Setup| {
                merge(b, o, t, &BTreeMap::new(), |_, _, _, _| Ok(None)).unwrap()
            };
            let (next, conflicts) = merge(&base, &ours, &theirs);
            if !conflicts.is_empty() {
                continue;
            }
            let mut incoming = dice.some(&ours, &next);
            let mut outgoing = dice.some(&theirs, &next);
            let here = hold(&ours, &next, &mut incoming);
            let there = hold(&theirs, &next, &mut outgoing);
            let both = agreed(&base, &next, &here, &there);
            for setup in [&here, &there, &both] {
                let listed = setup.homes().into_keys().collect::<BTreeSet<_>>();
                assert!(setup.resources.keys().all(|key| listed.contains(key)));
                assert!(listed.iter().all(|key| setup.resources.contains_key(*key)));
            }
            let (later, conflicts) = merge(&both, &here, &there);
            assert!(conflicts.is_empty(), "round {round}: {conflicts:?}");
            assert!(later == next, "round {round}");
            waited += usize::from(here != next || there != next);
        }
        assert!(waited > 1_000, "{waited}");
    }

    fn first() -> Setup {
        let mut setup = Setup::default();
        for (name, skills) in [("A", [0, 1]), ("B", [1, 2]), ("B/C", [2, 3])] {
            let mut home = Collection::default();
            for n in skills {
                let key = key("Skill", &format!("s{n}"));
                let text = b"first".to_vec();
                let files = files::held([("SKILL.md".to_owned(), text)].into());
                setup.resources.insert(key.clone(), files);
                home.resources.insert(key);
            }
            setup.collections.insert(name.into(), home);
        }
        setup
    }
}
