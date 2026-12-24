//! Keep collections the same on several computers, through a Git repository.
//! Each side is compared with the last commit both had, and every change is
//! reviewed first, whichever way it goes.
mod git;
mod here;
mod notes;
mod setup;

use super::{Library, Session, storage::State};
use crate::{
    deploy::{difference::Difference, hash},
    inventory::{Inventory, harnesses},
    package::contents::Contents,
};
use anyhow::{Context, Result, ensure};
use git::Git;
use here::Here;
pub(super) use here::rename;
use notes::Notes;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
pub(crate) use setup::Side;
use setup::{Key, Setup, Snapshot, parts};
use std::collections::{BTreeMap, BTreeSet};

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
    /// Projects whose notes both sides had last time.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    noted: BTreeSet<String>,
    /// The last commit both sides had.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    base: Option<String>,
    /// Resources that couldn't follow it, with the commit they stopped at.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    behind: BTreeMap<Key, Option<String>>,
    /// Harnesses each collection was deployed to at that time.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    deployed: BTreeMap<String, BTreeSet<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    synced: Option<u64>,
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
            "synced": self.synced,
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
    Apply {
        url: String,
        #[serde(default)]
        choices: BTreeMap<Key, Side>,
        review: String,
    },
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
    base: &Contents,
    ours: &Contents,
    theirs: &Contents,
) -> Result<Option<Contents>> {
    let mut both = Contents::new();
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
            if !lines || [b, o, t].iter().any(|bytes| text(bytes).is_none()) {
                return Ok(None);
            }
            let Some(merged) = git.blend(b, o, t)? else {
                return Ok(None);
            };
            Some(merged)
        };
        if let Some(bytes) = result {
            both.insert(path.clone(), bytes);
        }
    }
    Ok(Some(both))
}

/// What turns one version of a resource into another, file by file.
fn differences(key: &Key, before: Option<&Contents>, after: Option<&Contents>) -> Vec<Difference> {
    let empty = Contents::new();
    let (old, new) = (before.unwrap_or(&empty), after.unwrap_or(&empty));
    let paths = old.keys().chain(new.keys()).collect::<BTreeSet<_>>();
    let paths = paths.into_iter().filter(|p| old.get(*p) != new.get(*p));
    let name = |path: &String| match (path.as_str(), parts(key)) {
        ("", ("Hook", name)) => format!("{name}.json"),
        ("", (notes::KIND, _)) => notes::place(key).map_or("", |(_, file)| file).to_owned(),
        _ => path.clone(),
    };
    paths
        .map(|path| {
            let read = |files: &Contents| files.get(path).map(|bytes| text(bytes));
            match (read(old), read(new)) {
                (Some(None), _) | (_, Some(None)) => Difference::unreadable(name(path)),
                (a, b) => Difference::new(name(path), a.flatten(), b.flatten()),
            }
        })
        .collect()
}

/// The kind of a resource, and what people call it.
fn title(key: &Key) -> (&str, String) {
    let (kind, name) = parts(key);
    let note = notes::place(key).map(|(project, file)| notes::title(project, file));
    (kind, note.unwrap_or_else(|| name.to_owned()))
}

/// What changes from one setup to another, one row for each resource and
/// each collection.
fn rows(from: &Setup, to: &Setup, places: impl Fn(&Key) -> Vec<String>) -> Vec<Value> {
    let within = |setup: &Setup, key: &Key| {
        let names = setup.collections.iter();
        let names = names.filter(|(_, c)| c.resources.contains(key));
        names.map(|(n, _)| n.clone()).collect::<BTreeSet<_>>()
    };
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
        if new.is_some() && !is.is_subset(&was) {
            detail.push(format!("In {}", list(&is, &was)));
        }
        if new.is_some() && !was.is_subset(&is) {
            detail.push(format!("No longer in {}", list(&was, &is)));
        }
        if change != "update" || !detail.is_empty() {
            rows.push(json!({
                "key": format!("Collection:{name}"), "kind": "Collection", "name": name,
                "change": change, "detail": detail,
            }));
        }
    }
    let keys = from.resources.keys().chain(to.resources.keys());
    for key in keys.collect::<BTreeSet<_>>() {
        let (old, new) = (from.resources.get(key), to.resources.get(key));
        let (was, is) = (within(from, key), within(to, key));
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
                if from.tags.get(key) != to.tags.get(key) {
                    detail.push("Other tags".into());
                }
                if old == new { "organize" } else { "update" }
            }
        };
        if change == "organize" && detail.is_empty() {
            continue;
        }
        let (kind, name) = title(key);
        rows.push(json!({
            "key": key, "kind": kind, "name": name, "change": change, "detail": detail,
            "collections": if new.is_some() { is } else { was },
            "files": if new.is_some() { differences(key, old, new) } else { vec![] },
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
    let lines = rows.iter().map(line).collect::<Vec<_>>();
    match &lines[..] {
        [only] => only.clone(),
        lines => format!("Sync {} changes\n\n{}", lines.len(), lines.join("\n")),
    }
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
        let mut base = known.map(read).transpose()?.unwrap_or_default().setup;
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
        let mut notes = match repo.memory {
            true => Notes::read(&session.library.home, state),
            false => Notes::default(),
        };
        if repo.memory {
            notes.wait(there.setup.resources.keys());
        }
        // Other projects' notes take no part.
        there.skipped.retain(|(key, _)| notes.takes(key));
        there.setup.resources.retain(|key, _| notes.takes(key));
        // What this computer didn't have last time was never deleted here.
        base.resources.retain(|key, _| {
            let had =
                |(project, _): (&str, &str)| repo.noted.contains(project) && notes.started(project);
            parts(key).0 != notes::KIND || notes::place(key).is_some_and(had)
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
        let mut here = Here::read(
            &session.library.home,
            state,
            inv,
            &names,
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
        // Someone has to correct these in the repository. Until then they
        // take no part, or a broken file would read as a deleted one.
        for (key, _) in &there.skipped {
            base.forget(key);
            here.setup.forget(key);
        }
        let (next, conflicts) =
            setup::merge(&base, &here.setup, theirs, choices, |key, b, o, t| {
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

    /// Deployments other computers have, which this one could have too.
    fn suggested(&self, home: &std::path::Path) -> Vec<Value> {
        let here = harnesses().into_iter().filter(|h| {
            let folder = h.user.split('/').next().unwrap_or_default();
            home.join(folder).is_dir()
        });
        let here = here.map(|h| h.name).collect::<BTreeSet<_>>();
        let none = BTreeSet::new();
        let mut found = vec![];
        for (name, collection) in &self.next.collections {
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
        let places = |key: &Key| {
            let ids = self.here.ids.get(key).into_iter().flatten();
            let items = ids.filter_map(|id| inv.items.iter().find(|item| &item.id == id));
            items.map(|item| item.path.display().to_string()).collect()
        };
        let mut incoming = rows(&self.here.setup, &self.next, places);
        // These wait until the version here can be compared.
        incoming.retain(|row| {
            let key = row["key"].as_str().unwrap_or_default();
            row["change"] == "remove" || !held.contains_key(key)
        });
        for row in &mut incoming {
            if row["kind"] == "Collection"
                && row["change"] == "remove"
                && let Some(name) = row["name"].as_str()
                && here::in_use(state, name)
            {
                row["detail"] =
                    json!(["It's deployed here, so it stays on this computer and stops syncing"]);
            }
        }
        let outgoing = if repo.send {
            rows(&self.there.setup, &self.next, |_| vec![])
        } else {
            vec![]
        };
        let conflicts = self.conflicts.iter().map(|key| {
            let (kind, name) = title(key);
            let ours = self.here.setup.resources.get(key);
            let theirs = self.there.setup.resources.get(key);
            json!({
                "key": key, "kind": kind, "name": name,
                "here": ours.is_some(), "repository": theirs.is_some(),
                "files": differences(key, ours, theirs),
            })
        });
        let conflicts = conflicts.collect::<Vec<_>>();
        let reasons = |found: Vec<(&Key, &String)>| {
            let rows = found.into_iter().map(|(key, reason)| {
                let (kind, name) = title(key);
                json!({"key": key, "kind": kind, "name": name, "reason": reason})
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
            "suggested": self.suggested(&session.library.home),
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
                    let taken = &repo.collections - &repo.left;
                    if let Some(name) = collections.iter().find(|n| here::covers(&taken, n)) {
                        anyhow::bail!("{name} already syncs with {}", git::shown(other));
                    }
                }
                let repo = state.repositories.entry(url.clone()).or_default();
                repo.left.retain(|name| !all && !collections.contains(name));
                repo.collections.extend(collections);
                (repo.all, repo.send, repo.deployments) = (all, send, deployments);
                repo.memory = memory.unwrap_or(repo.memory);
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
                    session.finish(&url, &found, found.commit.clone(), true)?;
                }
                plan["repositories"] = session.repositories()["repositories"].take();
                Ok(plan)
            }
            Request::Apply {
                url,
                choices,
                review,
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
                        .map(|key| title(key).1)
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                let send = session.store.state.repositories[&url].send;
                let mut commit = None;
                if send {
                    let changes = found.there.changes(&found.next, &found.notes)?;
                    if !changes.is_empty() {
                        let rows = rows(&found.there.setup, &found.next, |_| vec![]);
                        commit = Some(found.git.commit(&changes, &message(&rows))?);
                    }
                }
                let updated = {
                    let state = &mut session.store.state;
                    let at = found.commit.as_deref().unwrap_or_default();
                    let mut updated = here::update(
                        &self.root,
                        state,
                        &inv,
                        &found.here,
                        &found.next,
                        (&found.notes, &found.there.indexes),
                        (&url, at),
                    )?;
                    state.catalog.validate(&self.home, state)?;
                    let title = format!("Sync with {}", git::shown(&url));
                    let plan = std::mem::take(&mut updated.plan);
                    here::write(&session.store.path, state, plan, title)?;
                    updated
                };
                for (from, to) in updated.renamed {
                    if let Some(tools) = found.here.deployed.remove(&from) {
                        found.here.deployed.insert(to, tools);
                    }
                }
                let repo = session.store.state.repositories.get_mut(&url);
                let repo = repo.context("This repository isn't connected any more")?;
                repo.left.extend(updated.stay);
                session.finish(&url, &found, found.commit.clone(), commit.is_none())?;
                let mut result = json!({
                    "sent": commit.is_some(),
                    "suggested": found.suggested(&self.home),
                });
                if let Some(commit) = commit {
                    // The library stays usable while Git sends it.
                    drop(session);
                    let sent = found.git.push(&commit);
                    session = self.session()?;
                    match sent {
                        Ok(()) => {
                            if session.store.state.repositories.contains_key(&url) {
                                session.finish(&url, &found, Some(commit), true)?;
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

    /// Remember the commit that both sides have now.
    fn finish(
        &mut self,
        url: &str,
        found: &Prepared,
        commit: Option<String>,
        done: bool,
    ) -> Result<()> {
        if let Some(commit) = &commit {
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
        repo.base = commit;
        repo.collections = found.next.collections.keys().cloned().collect();
        repo.noted = found.notes.folders.keys().cloned().collect();
        repo.left.retain(|name| !repo.collections.contains(name));
        if done {
            repo.deployed = found.here.deployed.clone();
            repo.synced = Some(now);
        }
        super::storage::save(&self.store.path, &mut self.store.state)
    }
}
