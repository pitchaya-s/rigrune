//! Keep collections the same on several computers, through a Git repository.
//! Each side is compared with the last commit both had, and every change is
//! reviewed first, whichever way it goes.
mod files;
mod git;
mod here;
mod notes;
mod setup;

use super::{Library, Session, storage::State};
use crate::{
    deploy::{Ids, difference::Difference, hash},
    inventory::{Inventory, harnesses},
    native::instructions,
    package::contents::Contents,
};
use anyhow::{Context, Result, ensure};
use files::{Blob, Files, Kept};
use git::Git;
pub(crate) use git::OUTSIDE;
pub(super) use here::rename;
use here::{Followed, Here};
use notes::Notes;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
pub(crate) use setup::Side;
use setup::{CONFIG, Key, Setup, Snapshot, parts};
use std::collections::{BTreeMap, BTreeSet};

/// Changes that wait until someone lets them sync, by the key of their row.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Hold {
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub incoming: BTreeSet<Key>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub outgoing: BTreeSet<Key>,
}

impl Hold {
    fn is_empty(&self) -> bool {
        self.incoming.is_empty() && self.outgoing.is_empty()
    }
}

/// A connected repository. The key it's kept under is its address.
#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct Repository {
    /// Send every collection, new ones too.
    #[serde(default)]
    all: bool,
    /// The collections that sync. Everything in the repository does as well.
    #[serde(default)]
    collections: BTreeSet<String>,
    /// Collections that stay on this computer even so.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    left: BTreeSet<String>,
    /// Whether changes made here go to the repository.
    send: bool,
    /// Whether to keep a list of the harnesses each collection is deployed to.
    deployments: bool,
    /// Whether the notes Claude Code keeps in projects sync too. They can be
    /// private, so someone has to choose this.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    memory: bool,
    /// Whether the settings for every harness sync too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    config: bool,
    /// Whether both sides had those settings last time.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    configured: bool,
    /// Whether the last sync knew of instructions. Older versions didn't.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    instructions: bool,
    /// Projects whose notes both sides had last time.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    noted: BTreeSet<String>,
    /// The last commit both sides had. While changes from the repository wait,
    /// a local commit with what both sides have instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    base: Option<String>,
    /// Changes left out of the last sync, which stay out of the next one.
    #[serde(default, skip_serializing_if = "Hold::is_empty")]
    hold: Hold,
    /// Resources that couldn't follow it, with the commit they stopped at.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    behind: BTreeMap<Key, Option<String>>,
    /// Harnesses each collection was deployed to at that time.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    deployed: BTreeMap<String, BTreeSet<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    synced: Option<u64>,
    /// Resources that the repository has under another name, by ID.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    places: BTreeMap<String, Key>,
}

impl Repository {
    pub(super) fn rename(&mut self, from: &str, to: &str) {
        let new = |name: &String| crate::catalog::renamed(name, from, to);
        for names in [&mut self.collections, &mut self.left] {
            *names = names.iter().map(new).collect();
        }
        self.deployed = std::mem::take(&mut self.deployed)
            .into_iter()
            .map(|(name, tools)| (new(&name), tools))
            .collect();
    }

    pub(super) fn rekey(&mut self, ids: &Ids) {
        for (old, new) in ids {
            if let Some(key) = self.places.remove(old) {
                self.places.insert(new.clone(), key);
            }
        }
    }

    fn shown(&self, url: &str) -> Value {
        json!({
            "url": url,
            "name": git::shown(url),
            "all": self.all,
            "collections": self.collections,
            "left": self.left,
            "send": self.send,
            "deployments": self.deployments,
            "memory": self.memory,
            "config": self.config,
            "synced": self.synced,
            "waiting": self.hold.incoming.len() + self.hold.outgoing.len(),
            // Whether anything went either way yet.
            "started": self.base.is_some(),
        })
    }
}

fn yes() -> bool {
    true
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "operation", rename_all = "lowercase")]
pub(crate) enum Request {
    List,
    /// Connect a repository, or change what a connected one syncs.
    Connect {
        url: String,
        #[serde(default)]
        all: bool,
        #[serde(default)]
        collections: BTreeSet<String>,
        #[serde(default = "yes")]
        send: bool,
        #[serde(default = "yes")]
        deployments: bool,
        /// Left as it was when this is missing.
        #[serde(default)]
        memory: Option<bool>,
        /// Left as it was when this is missing. A new one that gets every
        /// collection gets the settings too.
        #[serde(default)]
        config: Option<bool>,
    },
    Disconnect {
        url: String,
    },
    /// Get the repository's newest version and say what a sync would change.
    Check {
        url: String,
        #[serde(default)]
        choices: BTreeMap<Key, Side>,
    },
    /// The files of one resource that a review only counts.
    Files {
        url: String,
        review: String,
        /// `incoming`, `outgoing` or `conflicts`.
        list: String,
        key: Key,
    },
    Apply {
        url: String,
        #[serde(default)]
        choices: BTreeMap<Key, Side>,
        review: String,
        /// Changes to leave out, which stay out of later syncs too. The ones
        /// left out last time when this is missing.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hold: Option<Hold>,
    },
}

/// What each side becomes, with what waits on its way there.
struct Settled {
    here: Setup,
    there: Setup,
    hold: Hold,
}

/// Both sides, and what they become.
struct Prepared {
    git: Git,
    commit: Option<String>,
    there: Snapshot,
    base: Setup,
    here: Here,
    notes: Notes,
    next: Setup,
    conflicts: Vec<Key>,
    review: String,
}

fn text(bytes: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(bytes).ok()?;
    (!text.contains('\0')).then(|| text.to_owned())
}

/// Bring two versions of the files in one resource together.
fn blend(
    git: &Git,
    key: &Key,
    base: &Files,
    ours: &Files,
    theirs: &Files,
) -> Result<Option<Files>> {
    if parts(key).0 == CONFIG {
        let read = |files: &Files| match files::only(files) {
            Ok(bytes) => text(&bytes).unwrap_or_default(),
            // Both have one and never had the same.
            Err(_) => String::new(),
        };
        let both = crate::config::merge(&read(base), &read(ours), &read(theirs));
        let both = both.map(|text| Contents::from([(String::new(), text.into_bytes())]));
        return Ok(both.map(files::held));
    }
    let mut both = Files::new();
    let note = parts(key).0 == notes::KIND;
    for path in ours.keys().chain(theirs.keys()).collect::<BTreeSet<_>>() {
        let (b, o, t) = (base.get(path), ours.get(path), theirs.get(path));
        let result = if o == t || t == b {
            o.cloned()
        } else if o == b {
            t.cloned()
        } else if note && !path.is_empty() {
            // Two ways to describe it in the index. Either will do.
            o.cloned()
        } else {
            // Lines from both don't always make a valid server or hook.
            let lines = !path.is_empty() || !matches!(parts(key).0, "MCP" | "Hook");
            let lines = lines && !(note && parts(key).1.ends_with(crate::memory::INDEX));
            let (Some(b), Some(o), Some(t)) = (b, o, t) else {
                return Ok(None);
            };
            if !lines || [b, o, t].iter().any(|file| file.size > LONG) {
                return Ok(None);
            }
            let versions = git.load(&[b, o, t])?;
            if versions.iter().any(|bytes| text(bytes).is_none()) {
                return Ok(None);
            }
            let Some(merged) = git.blend(&versions[0], &versions[1], &versions[2])? else {
                return Ok(None);
            };
            Some(merged.into())
        };
        if let Some(file) = result {
            both.insert(path.clone(), file);
        }
    }
    Ok(Some(both))
}

/// The longest file that is compared line by line, and how much a review shows
/// of all changes together.
const LONG: usize = 1_000_000;
const SHOWN: usize = 4_000_000;

/// A file of a resource, before and after.
type Changed<T> = (String, Option<T>, Option<T>);

/// What a review doesn't show until someone opens it.
#[derive(Default, Serialize, Deserialize)]
struct Later {
    review: String,
    /// By list and resource.
    files: BTreeMap<String, Vec<Changed<Kept>>>,
}

fn later(list: &str, key: &str) -> String {
    format!("{list} {key}")
}

/// Compare the content of files, for each group of them.
fn differences(git: &Git, groups: &[Vec<Changed<Blob>>]) -> Result<Vec<Vec<Difference>>> {
    let files = groups.iter().flatten();
    let blobs = files.flat_map(|(_, old, new)| old.iter().chain(new));
    let blobs = blobs.filter(|blob| blob.size <= LONG).collect::<Vec<_>>();
    let mut texts = git.load(&blobs)?.into_iter();
    // None for a file that isn't there, and for one that isn't text.
    let mut read = |file: &Option<Blob>| match file {
        None => Some(None),
        Some(file) if file.size > LONG => None,
        Some(_) => texts.next().and_then(|bytes| text(&bytes)).map(Some),
    };
    let mut compare = |(name, old, new): &Changed<Blob>| match (read(old), read(new)) {
        (Some(old), Some(new)) => Difference::new(name.clone(), old, new),
        _ => Difference::unreadable(name.clone()),
    };
    let groups = groups.iter();
    Ok(groups
        .map(|changed| changed.iter().map(&mut compare).collect())
        .collect())
}

/// How much of a review a file takes.
fn weight((name, old, new): &Changed<Blob>) -> usize {
    let both = old.iter().chain(new).filter(|blob| blob.size <= LONG);
    200 + name.len() + both.map(|blob| blob.size).sum::<usize>()
}

/// Add what changes in the files of each resource, for as many as fit in one
/// review. The others say how many files change, and `rest` keeps where they
/// are.
fn show(
    git: &Git,
    (list, rows): (&str, &mut [Value]),
    (from, to): (&Setup, &Setup),
    left: &mut usize,
    rest: &mut Later,
) -> Result<()> {
    let empty = Files::new();
    let mut order = (0..rows.len()).collect::<Vec<_>>();
    order.sort_by_key(|at| rows[*at]["change"] == "add");
    let (mut wanted, mut groups) = (vec![], vec![]);
    for at in order {
        let row = &mut rows[at];
        if row["kind"] == "Collection" {
            continue;
        }
        let key = row["key"].as_str().unwrap_or_default().to_owned();
        let [old, new] = [from, to].map(|setup| setup.resources.get(&key).unwrap_or(&empty));
        let paths = old.keys().chain(new.keys()).collect::<BTreeSet<_>>();
        let changed = paths.into_iter().filter(|p| old.get(*p) != new.get(*p));
        let changed = changed.map(|path| {
            let name = match (path.as_str(), parts(&key)) {
                ("", ("Hook", name)) => format!("{name}.json"),
                ("", (notes::KIND, _)) => notes::place(&key).map_or("", |(_, file)| file).into(),
                ("", (CONFIG, name)) => name.to_owned(),
                _ => path.clone(),
            };
            (name, old.get(path).cloned(), new.get(path).cloned())
        });
        let changed = changed.collect::<Vec<_>>();
        let size = changed.iter().map(weight).sum::<usize>();
        if changed.is_empty() {
            continue;
        }
        // Few people look at what goes away.
        if size > *left || row["change"] == "remove" {
            row["files"] = json!([]);
            row["omitted"] = json!(changed.len());
            let keep = |blob: Option<Blob>| blob.as_ref().map(Kept::from);
            let changed = changed.into_iter();
            let changed = changed.map(|(name, old, new)| (name, keep(old), keep(new)));
            rest.files.insert(later(list, &key), changed.collect());
            continue;
        }
        *left -= size;
        wanted.push(at);
        groups.push(changed);
    }
    for (at, files) in wanted.into_iter().zip(differences(git, &groups)?) {
        rows[at]["files"] = json!(files);
    }
    Ok(())
}

/// The kind of a resource, and what people call it.
fn title<'a>(key: &'a Key, setups: &[&Setup]) -> (&'a str, String) {
    let note = notes::place(key).map(|(project, file)| notes::title(project, file));
    let name = || {
        setups
            .iter()
            .find_map(|setup| setup.names.get(key).cloned())
    };
    let (kind, own) = parts(key);
    (kind, note.or_else(name).unwrap_or_else(|| own.to_owned()))
}

/// The repository a resource is from.
fn source(key: &Key, setups: &[&Setup]) -> Option<String> {
    let mut found = setups.iter().filter_map(|setup| setup.sources.get(key));
    let (repo, _) = found.next()?.origin.split_once('@')?;
    Some(repo.to_owned())
}

/// What changes from one setup to another, one row for each resource and
/// each collection.
fn rows(
    from: &Setup,
    to: &Setup,
    incoming: bool,
    places: impl Fn(&Key) -> Vec<String>,
) -> Vec<Value> {
    let (mut before, mut after) = (from.homes(), to.homes());
    let mut rows = vec![];
    for name in from
        .collections
        .keys()
        .chain(to.collections.keys())
        .collect::<BTreeSet<_>>()
    {
        let (old, new) = (from.collections.get(name), to.collections.get(name));
        let mut detail = vec![];
        let change = match (old, new) {
            (None, _) => "add",
            (_, None) => "remove",
            (Some(old), Some(new)) => {
                if (&old.color, &old.icon) != (&new.color, &new.icon) {
                    detail.push("Another color or icon".to_owned());
                }
                "update"
            }
        };
        let none = BTreeSet::new();
        let tools = |c: Option<&setup::Collection>| c.map_or(none.clone(), |c| c.harnesses.clone());
        let (was, is) = (tools(old), tools(new));
        let list = |a: &BTreeSet<String>, b: &BTreeSet<String>| {
            let names = a.difference(b).cloned().collect::<Vec<_>>();
            match &names[..] {
                [first @ .., last] if !first.is_empty() => {
                    format!("{} and {last}", first.join(", "))
                }
                names => names.concat(),
            }
        };
        let place = if incoming { " on another computer" } else { "" };
        if new.is_some() && !is.is_subset(&was) {
            detail.push(format!("Deployed to {}{place}", list(&is, &was)));
        }
        if new.is_some() && !was.is_subset(&is) {
            detail.push(format!("No longer deployed to {}{place}", list(&was, &is)));
        }
        let look = |c: &setup::Collection| json!({"icon": c.icon, "color": c.color});
        let looks = [old, new].map(|c| c.map(look));
        if change != "update" || !detail.is_empty() {
            rows.push(json!({
                "key": setup::collection(name), "kind": "Collection", "name": name,
                "change": change, "detail": detail,
                "looks": looks,
            }));
        }
    }
    let keys = from.resources.keys().chain(to.resources.keys());
    for key in keys.collect::<BTreeSet<_>>() {
        let (old, new) = (from.resources.get(key), to.resources.get(key));
        let was = before.remove(key).unwrap_or_default();
        let is = after.remove(key).unwrap_or_default();
        let tags = [from, to].map(|setup| setup.tags.get(key));
        let mut detail = vec![];
        let change = match (old, new) {
            (None, _) => "add",
            (_, None) => "remove",
            (Some(old), Some(new)) => {
                for name in is.difference(&was) {
                    detail.push(format!("Added to {name}"));
                }
                for name in was.difference(&is) {
                    detail.push(format!("Taken out of {name}"));
                }
                if tags[0] != tags[1] {
                    detail.push("Other tags".into());
                }
                if old == new { "organize" } else { "update" }
            }
        };
        if change == "organize" && detail.is_empty() {
            continue;
        }
        let (kind, name) = title(key, &[to, from]);
        rows.push(json!({
            "key": key, "kind": kind, "name": name, "change": change, "detail": detail,
            "from": source(key, &[to, from]),
            "joins": is.difference(&was).collect::<Vec<_>>(),
            "leaves": was.difference(&is).collect::<Vec<_>>(),
            "tags": if tags[0] == tags[1] { Value::Null } else { json!(tags) },
            "collections": if new.is_some() { is } else { was },
            "files": [],
            "places": if change == "update" { places(key) } else { vec![] },
        }));
    }
    rows
}

/// The commit's first line, then every change.
fn message(rows: &[Value]) -> String {
    let line = |row: &Value| {
        let text = |field: &str| row[field].as_str().unwrap_or_default().to_owned();
        let verb = match row["change"].as_str() {
            Some("add") => "Add",
            Some("remove") => "Remove",
            Some("organize") => "Organize",
            _ => "Update",
        };
        format!("{verb} {} {}", text("kind").to_lowercase(), text("name")).replacen(
            " mcp ",
            " MCP server ",
            1,
        )
    };
    if let [only] = rows {
        return line(only);
    }
    let mut lines = rows.iter().take(100).map(line).collect::<Vec<_>>();
    if rows.len() > lines.len() {
        lines.push(format!("And {} more", rows.len() - lines.len()));
    }
    format!("Sync {} changes\n\n{}", rows.len(), lines.join("\n"))
}

impl Prepared {
    fn new(
        session: &Session,
        inv: &Inventory,
        url: &str,
        choices: &BTreeMap<Key, Side>,
    ) -> Result<Self> {
        let state = &session.store.state;
        let repo = state.repositories.get(url);
        let repo = repo.context("This repository isn't connected any more")?;
        let git = Git::new(&session.library.root, url);
        let commit = git.theirs();
        let read = |commit: &String| Snapshot::read(&git, commit, git::name(url));
        let mut there = commit.as_ref().map(read).transpose()?.unwrap_or_default();
        // Without a common commit, both sides are kept.
        let known = repo.base.as_ref().filter(|commit| git.has(commit));
        let mut base = match known {
            Some(known) if commit.as_ref() == Some(known) => there.setup.clone(),
            known => known.map(read).transpose()?.unwrap_or_default().setup,
        };
        for commit in repo.behind.values().collect::<BTreeSet<_>>() {
            let old = commit.as_ref().filter(|commit| git.has(commit));
            let old = old.map(read).transpose()?.unwrap_or_default().setup;
            for (key, _) in repo.behind.iter().filter(|(_, at)| *at == commit) {
                match old.resources.get(key) {
                    Some(files) => _ = base.resources.insert(key.clone(), files.clone()),
                    None => _ = base.resources.remove(key),
                }
            }
        }
        if !repo.instructions {
            // What an older version left out was never deleted here.
            let keys = base.resources.keys();
            let keys = keys.filter(|key| parts(key).0 == instructions::KIND);
            for key in keys.cloned().collect::<Vec<_>>() {
                base.forget(&key);
            }
        }
        there.unlisted(&mut base);
        let mut notes = match repo.memory {
            true => Notes::read(&session.library.home, state),
            false => Notes::default(),
        };
        if repo.memory {
            notes.wait(there.setup.resources.keys());
        }
        // Other projects' notes take no part.
        let takes = |key: &Key| notes.takes(key) && (repo.config || parts(key).0 != CONFIG);
        there.skipped.retain(|(key, _)| takes(key));
        there.setup.resources.retain(|key, _| takes(key));
        // What this computer didn't have last time was never deleted here.
        base.resources.retain(|key, _| {
            let had =
                |(project, _): (&str, &str)| repo.noted.contains(project) && notes.started(project);
            match parts(key).0 {
                notes::KIND => notes::place(key).is_some_and(had),
                CONFIG => repo.config && repo.configured,
                _ => true,
            }
        });
        let theirs = &there.setup;
        for (other, theirs) in state.repositories.iter().filter(|(other, _)| *other != url) {
            let taken = &theirs.collections - &theirs.left;
            for name in there.setup.collections.keys() {
                ensure!(
                    !here::covers(&taken, name),
                    "This repository has a collection called {name}, and yours by that name syncs with {}. Rename one of them first",
                    git::shown(other)
                );
            }
        }
        let known = base.collections.keys().chain(theirs.collections.keys());
        let known = known.cloned().collect::<BTreeSet<_>>();
        let elsewhere = state
            .repositories
            .iter()
            .filter(|(other, _)| *other != url)
            .flat_map(|(_, r)| &r.collections - &r.left)
            .collect::<BTreeSet<_>>();
        let names = state
            .catalog
            .groups
            .iter()
            .filter(|name| {
                known.contains(*name) || repo.all || here::covers(&repo.collections, name)
            })
            .filter(|name| !repo.left.contains(*name) && !here::covers(&elsewhere, name))
            .cloned()
            .collect();
        let config = crate::config::path(&session.library.root);
        let mut here = Here::read(
            &session.library.home,
            repo.config.then_some(&config),
            state,
            inv,
            &names,
            &repo.places,
            &notes,
            &base,
            [&base, theirs],
            session.library.hides_secrets()?,
        )?;
        let names = here.setup.collections.keys().cloned();
        let names = names.collect::<BTreeSet<_>>();
        for (name, collection) in &mut here.setup.collections {
            // One that got a new name here still has the same resources.
            let old = base.collections.get(name).or_else(|| {
                let mut old = base.collections.iter().filter(|(old, c)| {
                    !names.contains(*old) && c.resources == collection.resources
                });
                old.next().map(|(_, c)| c)
            });
            let listed = old.map(|c| c.harnesses.clone());
            let mut listed = listed.unwrap_or_default();
            if repo.deployments {
                let none = BTreeSet::new();
                let was = repo.deployed.get(name).unwrap_or(&none);
                let is = here.deployed.get(name).unwrap_or(&none);
                listed.extend(is.difference(was).cloned());
                listed.retain(|tool| !was.contains(tool) || is.contains(tool));
                listed.extend(here.at_home[name].iter().cloned());
            }
            collection.harnesses = listed;
        }
        there.check(&git, &here.setup)?;
        // Someone has to correct these in the repository. Until then they
        // take no part, or a broken file would read as a deleted one.
        for (key, _) in &there.skipped {
            base.forget(key);
            here.setup.forget(key);
        }
        let (next, conflicts) =
            setup::merge(&base, &here.setup, &there.setup, choices, |key, b, o, t| {
                blend(&git, key, b, o, t)
            })?;
        let review = hash(serde_json::to_vec(&(
            url,
            &repo.base,
            &commit,
            choices,
            here.setup.digest()?,
            next.digest()?,
            &here.held,
        ))?);
        Ok(Self {
            git,
            commit,
            there,
            base,
            here,
            notes,
            next,
            conflicts,
            review,
        })
    }

    /// What changes on this computer.
    fn incoming(&self, places: impl Fn(&Key) -> Vec<String>) -> Vec<Value> {
        let mut rows = rows(&self.here.setup, &self.next, true, places);
        // These wait until the version here can be compared.
        rows.retain(|row| {
            let key = row["key"].as_str().unwrap_or_default();
            row["change"] == "remove" || !self.here.held.contains_key(key)
        });
        rows
    }

    /// What changes in the repository.
    fn outgoing(&self, to: &Setup) -> Vec<Value> {
        rows(&self.there.setup, to, false, |_| vec![])
    }

    /// Leave out the changes in `wanted`, and what can't go without them.
    fn settle(&self, wanted: &Hold, send: bool) -> Settled {
        let present = |wanted: &BTreeSet<Key>, rows: &dyn Fn() -> Vec<Value>| {
            if wanted.is_empty() {
                return BTreeSet::new();
            }
            let rows = rows();
            let keys = rows.iter().filter_map(|row| row["key"].as_str());
            let keys = keys.filter(|key| wanted.contains(*key));
            keys.map(str::to_owned).collect::<BTreeSet<_>>()
        };
        let mut hold = Hold {
            incoming: present(&wanted.incoming, &|| self.incoming(|_| vec![])),
            outgoing: match send {
                true => present(&wanted.outgoing, &|| self.outgoing(&self.next)),
                false => BTreeSet::new(),
            },
        };
        Settled {
            here: setup::hold(&self.here.setup, &self.next, &mut hold.incoming),
            there: setup::hold(&self.there.setup, &self.next, &mut hold.outgoing),
            hold,
        }
    }

    /// Deployments other computers have, which this one could have too.
    fn suggested(&self, next: &Setup, home: &std::path::Path) -> Vec<Value> {
        let here = harnesses().into_iter().filter(|h| {
            let folder = h.user.split('/').next().unwrap_or_default();
            home.join(folder).is_dir()
        });
        let here = here.map(|h| h.name).collect::<BTreeSet<_>>();
        let none = BTreeSet::new();
        let mut found = vec![];
        for (name, collection) in &next.collections {
            let old = self.base.collections.get(name).map(|c| &c.harnesses);
            let have = self.here.deployed.get(name).unwrap_or(&none)
                | self.here.at_home.get(name).unwrap_or(&none);
            for tool in collection.harnesses.difference(old.unwrap_or(&none)) {
                if !have.contains(tool) && here.contains(tool.as_str()) {
                    found.push(json!({"group": name, "harness": tool}));
                }
            }
        }
        found
    }

    fn plan(&self, repo: &Repository, session: &Session, inv: &Inventory) -> Result<Value> {
        let state = &session.store.state;
        let held = &self.here.held;
        let items = inv.items.iter().map(|item| (item.id.as_str(), item));
        let items = items.collect::<BTreeMap<_, _>>();
        let places = |key: &Key| {
            let ids = self.here.ids.get(key).into_iter().flatten();
            let items = ids.filter_map(|id| items.get(id.as_str()));
            items.map(|item| item.path.display().to_string()).collect()
        };
        let mut incoming = self.incoming(places);
        for row in &mut incoming {
            if row["kind"] == "MCP"
                && row["change"] != "remove"
                && let Some(files) = row["key"].as_str().and_then(|k| self.next.resources.get(k))
            {
                let server = here::local(files, &session.library.home)?;
                row["missing"] = json!(crate::mcp::missing(&server));
            }
            if row["kind"] == "Collection"
                && row["change"] == "remove"
                && let Some(name) = row["name"].as_str()
                && here::in_use(state, name)
            {
                row["detail"] =
                    json!(["It's deployed here, so it stays on this computer and stops syncing"]);
            }
        }
        let (here, there) = (&self.here.setup, &self.there.setup);
        let mut outgoing = if repo.send {
            self.outgoing(&self.next)
        } else {
            vec![]
        };
        let settled = self.settle(&repo.hold, repo.send);
        let conflicts = self.conflicts.iter().map(|key| {
            let (kind, name) = title(key, &[here, there]);
            let ours = here.resources.contains_key(key);
            let theirs = there.resources.contains_key(key);
            json!({
                "key": key, "kind": kind, "name": name, "files": [],
                "from": source(key, &[here, there]),
                "here": ours, "repository": theirs,
            })
        });
        let mut conflicts = conflicts.collect::<Vec<_>>();
        let mut left = SHOWN;
        let mut rest = Later::default();
        for (list, rows, sides) in [
            ("conflicts", &mut conflicts, (here, there)),
            ("incoming", &mut incoming, (here, &self.next)),
            ("outgoing", &mut outgoing, (there, &self.next)),
        ] {
            show(&self.git, (list, rows), sides, &mut left, &mut rest)?;
        }
        rest.review.clone_from(&self.review);
        let rest = (!rest.files.is_empty()).then(|| serde_json::to_vec(&rest));
        self.git.note(rest.transpose()?.as_deref())?;
        let reasons = |found: Vec<(&Key, &String)>| {
            let rows = found.into_iter().map(|(key, reason)| {
                let (kind, name) = title(key, &[here, there]);
                let from = source(key, &[here, there]);
                json!({"key": key, "kind": kind, "name": name, "from": from, "reason": reason})
            });
            rows.collect::<Vec<_>>()
        };
        let shared = |name: &&String| {
            self.base.collections.is_empty() && self.there.setup.collections.contains_key(*name)
        };
        let shared = self.here.setup.collections.keys().filter(shared);
        Ok(json!({
            "review": self.review,
            "new": self.commit.is_none(),
            "upToDate": incoming.is_empty() && outgoing.is_empty() && conflicts.is_empty(),
            "incoming": incoming,
            "outgoing": outgoing,
            "conflicts": conflicts,
            "held": reasons(held.iter().collect()),
            "skipped": reasons(self.there.skipped.iter().map(|(k, r)| (k, r)).collect()),
            "notes": self.notes.apart,
            "suggested": self.suggested(&settled.here, &session.library.home),
            "hold": {
                "incoming": settled.hold.incoming,
                "outgoing": settled.hold.outgoing,
            },
            // Both sides had these before they were connected.
            "joined": shared.collect::<Vec<_>>(),
        }))
    }
}

impl Library {
    pub(super) fn sync(&self, request: Request) -> Result<Value> {
        match request {
            Request::List => {
                let session = self.session()?;
                Ok(session.repositories())
            }
            Request::Connect {
                url,
                all,
                collections,
                send,
                deployments,
                memory,
                config,
            } => {
                let url = git::address(&url, &self.home)?;
                let known = self.session()?.store.state.repositories.contains_key(&url);
                if !known {
                    Git::new(&self.root, &url).fetch()?;
                }
                let mut session = self.session()?;
                let state = &mut session.store.state;
                for name in &collections {
                    ensure!(
                        state.catalog.groups.contains(name),
                        "You have no collection called {name}"
                    );
                }
                for (other, repo) in state.repositories.iter().filter(|(o, _)| **o != url) {
                    ensure!(
                        !(all && repo.all),
                        "All your collections already sync with {}. Choose the ones to sync here",
                        git::shown(other)
                    );
                    ensure!(
                        !(memory == Some(true) && repo.memory),
                        "Your notes already sync with {}",
                        git::shown(other)
                    );
                    ensure!(
                        !(config == Some(true) && repo.config),
                        "Your config already syncs with {}",
                        git::shown(other)
                    );
                    let taken = &repo.collections - &repo.left;
                    if let Some(name) = collections.iter().find(|n| here::covers(&taken, n)) {
                        anyhow::bail!("{name} already syncs with {}", git::shown(other));
                    }
                }
                let config = config.or_else(|| {
                    let taken = state.repositories.values().any(|repo| repo.config);
                    (!known && all && !taken).then_some(true)
                });
                let repo = state.repositories.entry(url.clone()).or_default();
                repo.left.retain(|name| !all && !collections.contains(name));
                repo.collections.extend(collections);
                (repo.all, repo.send, repo.deployments) = (all, send, deployments);
                repo.memory = memory.unwrap_or(repo.memory);
                repo.config = config.unwrap_or(repo.config);
                repo.configured &= repo.config;
                if !repo.memory {
                    // Later on, neither side counts as the newer one.
                    repo.noted.clear();
                }
                super::storage::save(&session.store.path, &mut session.store.state)?;
                let mut result = session.repositories();
                result["new"] = json!(Git::new(&self.root, &url).theirs().is_none());
                result["connected"] = json!(url);
                Ok(result)
            }
            Request::Disconnect { url } => {
                let mut session = self.session()?;
                let state = &mut session.store.state;
                let url = match state.repositories.contains_key(&url) {
                    true => url,
                    false => git::address(&url, &self.home)?,
                };
                ensure!(
                    state.repositories.remove(&url).is_some(),
                    "This repository isn't connected"
                );
                super::storage::save(&session.store.path, &mut session.store.state)?;
                Git::new(&self.root, &url).forget()?;
                Ok(session.repositories())
            }
            Request::Check { url, choices } => {
                let known = self.session()?.store.state.repositories.contains_key(&url);
                ensure!(known, "This repository isn't connected");
                // The library stays usable meanwhile.
                Git::new(&self.root, &url).fetch()?;
                let mut session = self.session()?;
                let inv = session.scan();
                let found = Prepared::new(&session, &inv, &url, &choices)?;
                let repo = session.store.state.repositories.get(&url);
                let repo = repo.context("This repository isn't connected any more")?;
                let mut plan = found.plan(repo, &session, &inv)?;
                plan["url"] = json!(url);
                if plan["upToDate"] == true {
                    let settled = found.settle(&Hold::default(), true);
                    session.finish(&url, &found, &settled, found.commit.clone(), true)?;
                }
                plan["repositories"] = session.repositories()["repositories"].take();
                Ok(plan)
            }
            Request::Files {
                url,
                review,
                list,
                key,
            } => {
                let known = self.session()?.store.state.repositories.contains_key(&url);
                ensure!(known, "This repository isn't connected");
                let git = Git::new(&self.root, &url);
                let kept = git.noted().map(|bytes| serde_json::from_slice(&bytes));
                let kept = kept
                    .transpose()?
                    .filter(|kept: &Later| kept.review == review);
                let found = kept.and_then(|mut kept| kept.files.remove(&later(&list, &key)));
                let found = found.context("The changes are from an earlier check. Sync again")?;
                let mut left = SHOWN / 4;
                let (mut names, mut long) = (vec![], vec![]);
                for (name, old, new) in found {
                    let file = (name, old.map(Blob::from), new.map(Blob::from));
                    match left.checked_sub(weight(&file)) {
                        Some(rest) => {
                            left = rest;
                            names.push(file);
                        }
                        None => long.push(Difference::long(file.0)),
                    }
                }
                let mut files = differences(&git, &[names])?.concat();
                files.extend(long);
                Ok(json!({"files": files}))
            }
            Request::Apply {
                url,
                choices,
                review,
                hold,
            } => {
                let mut session = self.session()?;
                let inv = session.scan();
                let mut found = Prepared::new(&session, &inv, &url, &choices)?;
                ensure!(
                    found.review == review,
                    "Something changed since the review. Look at the changes again"
                );
                ensure!(
                    found.conflicts.is_empty(),
                    "Choose which version to keep of {} first",
                    found
                        .conflicts
                        .iter()
                        .map(|key| title(key, &[&found.next]).1)
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                let repo = &session.store.state.repositories[&url];
                let send = repo.send;
                let settled = found.settle(hold.as_ref().unwrap_or(&repo.hold), send);
                let mut commit = None;
                if send {
                    let changes = found.there.changes(&settled.there, &found.notes)?;
                    if !changes.is_empty() {
                        let message = message(&found.outgoing(&settled.there));
                        let from = found.commit.as_deref();
                        commit = Some(found.git.commit(from, &changes, &message)?);
                    }
                }
                let updated = {
                    let state = &mut session.store.state;
                    let at = found.commit.as_deref().unwrap_or_default();
                    let mut updated = here::update(
                        (&self.root, &self.home),
                        state,
                        &found.git,
                        &inv,
                        &found.here,
                        &settled.here,
                        (&found.notes, &found.there.indexes),
                        (&url, at),
                    )?;
                    state.catalog.validate(&self.home, state)?;
                    let title = format!("Sync with {}", git::shown(&url));
                    let plan = std::mem::take(&mut updated.plan);
                    here::write(&session.store.path, state, plan, title)?;
                    for import in &updated.followed {
                        let Followed { dir, origin, paths } = import;
                        crate::package::follows(state, dir, origin, paths)?;
                    }
                    updated
                };
                found.here.ids = updated.ids;
                for (from, to) in updated.renamed {
                    if let Some(tools) = found.here.deployed.remove(&from) {
                        found.here.deployed.insert(to, tools);
                    }
                }
                let repo = session.store.state.repositories.get_mut(&url);
                let repo = repo.context("This repository isn't connected any more")?;
                repo.left.extend(updated.stay);
                found.git.note(None)?;
                let at = found.commit.clone();
                session.finish(&url, &found, &settled, at, commit.is_none())?;
                let mut result = json!({
                    "sent": commit.is_some(),
                    "suggested": found.suggested(&settled.here, &self.home),
                    "hold": settled.hold,
                });
                if let Some(commit) = commit {
                    // The library stays usable while Git sends it.
                    drop(session);
                    let sent = found.git.push(&commit);
                    session = self.session()?;
                    match sent {
                        Ok(()) => {
                            if session.store.state.repositories.contains_key(&url) {
                                session.finish(&url, &found, &settled, Some(commit), true)?;
                            }
                        }
                        Err(error) => {
                            result["sent"] = json!(false);
                            result["problem"] = json!(error.to_string());
                        }
                    }
                }
                result["repositories"] = session.repositories()["repositories"].take();
                result["snapshot"] = session.snapshot()?;
                Ok(result)
            }
        }
    }
}

impl Session<'_> {
    fn repositories(&self) -> Value {
        let state = &self.store.state;
        let all = state.repositories.iter().map(|(url, r)| r.shown(url));
        json!({"repositories": all.collect::<Vec<_>>()})
    }

    /// Remember the commit that both sides have now. The repository is at
    /// `commit`.
    fn finish(
        &mut self,
        url: &str,
        found: &Prepared,
        settled: &Settled,
        commit: Option<String>,
        done: bool,
    ) -> Result<()> {
        let hold = &settled.hold;
        let there = match commit == found.commit {
            true => &found.there.setup,
            false => &settled.there,
        };
        let mut base = commit;
        if !hold.incoming.is_empty() {
            let both = setup::agreed(&found.base, &found.next, &settled.here, there);
            let changes = found.there.changes(&both, &found.notes)?;
            let state = &self.store.state;
            let last = state.repositories.get(url).and_then(|r| r.base.as_deref());
            let from = found.commit.as_deref();
            base = Some(found.git.agree(from, last, &changes)?);
        }
        if let Some(commit) = &base {
            found.git.keep(commit)?;
        }
        let now = self.now;
        let state: &mut State = &mut self.store.state;
        let repo = state.repositories.get_mut(url);
        let repo = repo.context("This repository isn't connected any more")?;
        let before = repo.base.take();
        let held = |key: &Key| found.here.held.contains_key(key);
        let mut behind = std::mem::take(&mut repo.behind);
        behind.retain(|key, _| held(key));
        for key in found.here.held.keys() {
            let theirs = found.next.resources.get(key);
            if theirs != found.here.setup.resources.get(key) {
                behind.entry(key.clone()).or_insert_with(|| before.clone());
            }
        }
        repo.behind = behind;
        repo.base = base;
        repo.collections = settled.here.collections.keys().cloned().collect();
        repo.noted = found.notes.folders.keys().cloned().collect();
        repo.configured = found.next.resources.contains_key(&setup::config());
        repo.instructions = true;
        repo.left.retain(|name| !repo.collections.contains(name));
        let names = found.here.setup.names.keys().chain(found.next.names.keys());
        let ids = names.flat_map(|key| {
            let ids = found.here.ids.get(key).into_iter().flatten();
            ids.map(move |id| (id.clone(), key.clone()))
        });
        repo.places = ids.collect();
        repo.hold = hold.clone();
        if done {
            let mut deployed = found.here.deployed.clone();
            // Where someone deployed these is still to be sent.
            deployed.retain(|name, _| !hold.outgoing.contains(&setup::collection(name)));
            let last = std::mem::take(&mut repo.deployed).into_iter();
            deployed
                .extend(last.filter(|(name, _)| hold.outgoing.contains(&setup::collection(name))));
            repo.deployed = deployed;
            repo.synced = Some(now);
        }
        super::storage::save(&self.store.path, &mut self.store.state)
    }
}
