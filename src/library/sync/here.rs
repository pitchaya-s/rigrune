//! This computer's side of a sync: what its collections hold in the form a
//! repository keeps, and the changes that arrive from there.
use super::{
    files::{self, Blob, Files},
    git::{self, Git},
    notes::{self, Notes},
    setup::{self, CONFIG, Collection, Key, Setup, Source, checked, key, parts},
};
use crate::{
    State,
    deploy::{
        Ids, Operation, Plan,
        files::{MAX_BYTES, MAX_FILES},
        hash, recovery,
    },
    inventory::{Inventory, Resource, read_bytes},
    mcp,
    native::{LIBRARY_READER, entry, instructions, managed},
    package::{
        self, Package,
        contents::{self, KINDS, contents, installed_id},
        discovery,
    },
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

#[derive(Default)]
pub(super) struct Here {
    pub setup: Setup,
    /// Every copy of a resource in the synced collections.
    pub ids: BTreeMap<Key, Vec<String>>,
    /// What can't be sent, with the reason. The repository's version of it
    /// stays as it is, and so does the one here.
    pub held: BTreeMap<Key, String>,
    /// Harnesses each collection is deployed to at home.
    pub deployed: BTreeMap<String, BTreeSet<String>>,
    /// Harnesses that hold all of a collection already, in their own folder.
    /// Most resources start out in one.
    pub at_home: BTreeMap<String, BTreeSet<String>>,
}

/// What a resource is called when its file is gone and only its ID is left.
fn lost(id: &str, base: &Setup) -> Option<Key> {
    let name = id
        .rsplit_once('#')
        .map_or_else(|| id.rsplit('/').next().unwrap_or(id), |(_, name)| name);
    let kinds: &[&str] = match id.split_once(':').map(|(prefix, _)| prefix) {
        Some("mcp") => &["MCP"],
        Some("hook") => &["Hook"],
        Some("native") => &["Agent", "Command", instructions::KIND],
        _ => &["Skill"],
    };
    let mut keys = kinds.iter().map(|kind| key(kind, name));
    keys.find(|key| base.resources.contains_key(key))
}

/// The first secret in a resource, in words.
fn secret(files: &Files) -> Option<String> {
    files.iter().find_map(|(path, file)| {
        let bytes = file.read().ok()?;
        let text = std::str::from_utf8(&bytes).ok()?;
        let (line, what) = crate::secrets::take_out(text).1.into_iter().next()?;
        let article = match what {
            _ if what.starts_with("a ") => "",
            _ if what.starts_with(['A', 'a', 'n', 'x']) => "an ",
            _ => "a ",
        };
        let what = format!("{article}{what}");
        let found = match path.is_empty() {
            true => format!("It has {what} in it"),
            false => format!("{path} has {what} on line {line}"),
        };
        Some(format!("{found}. Take it out to send this"))
    })
}

/// Whether two sets of names cover `name`: itself, or a collection above it.
pub(super) fn covers(names: &BTreeSet<String>, name: &str) -> bool {
    names
        .iter()
        .any(|n| name == n || name.starts_with(&format!("{n}/")))
}

/// One copy of a resource in the synced collections.
struct Copy {
    id: String,
    kind: &'static str,
    name: String,
    /// What it's a version of, for one that came from GitHub.
    of: Option<String>,
    files: Result<Files, String>,
}

/// Give every resource its key. Most have their own name. When several by one
/// name come from different repositories, each gets a place in this one.
fn keys(
    copies: &[Copy],
    places: &BTreeMap<String, Key>,
    known: [&Setup; 2],
) -> BTreeMap<String, Key> {
    let mut found = BTreeMap::new();
    let mut named = BTreeMap::<Key, Vec<&Copy>>::new();
    let mut taken = BTreeSet::new();
    for copy in copies {
        match places.get(&copy.id).filter(|k| parts(k).0 == copy.kind) {
            Some(key) => {
                taken.insert(key.clone());
                found.insert(copy.id.clone(), key.clone());
            }
            None => named
                .entry(key(copy.kind, &copy.name))
                .or_default()
                .push(copy),
        }
    }
    taken.extend(named.keys().cloned());
    for setup in known {
        taken.extend(setup.resources.keys().cloned());
    }
    // Other names that the repository has a resource under.
    let mut others = BTreeMap::<(&str, &str), BTreeSet<&Key>>::new();
    for (key, name) in known.iter().flat_map(|setup| &setup.names) {
        others.entry((parts(key).0, name)).or_default().insert(key);
    }
    for (own, copies) in &named {
        // Copies of one resource, which can be edited since.
        let mut groups = Vec::<Vec<&Copy>>::new();
        for copy in copies {
            let same = |other: &&Copy| {
                copy.of == other.of
                    || copy.files.is_ok() && copy.files.as_ref().ok() == other.files.as_ref().ok()
            };
            let (with, mut rest) = std::mem::take(&mut groups)
                .into_iter()
                .partition::<Vec<_>, _>(|group| group.iter().any(same));
            rest.push(with.into_iter().flatten().chain([*copy]).collect());
            groups = rest;
        }
        groups.sort_by_key(|group| group.iter().map(|copy| &copy.of).min());
        let (kind, name) = parts(own);
        let mut open = BTreeSet::from([own]);
        open.extend(others.get(&(kind, name)).into_iter().flatten());
        let is = |key: &Key, group: &[&Copy]| {
            known.iter().any(|setup| {
                let of = setup.sources.get(key).map(Source::of);
                let files = setup.resources.get(key);
                group.iter().any(|copy| {
                    of.is_some() && copy.of == of
                        || files.is_some() && copy.files.as_ref().ok() == files
                })
            })
        };
        // Those that the repository has come first.
        let mut waiting = vec![];
        for group in groups {
            match open.iter().find(|key| is(key, &group)).copied() {
                Some(key) => {
                    open.remove(key);
                    found.extend(group.iter().map(|copy| (copy.id.clone(), key.clone())));
                }
                None => waiting.push(group),
            }
        }
        // Another computer's resource has the name when it's from elsewhere.
        let elsewhere = |group: &[&Copy]| {
            known.iter().any(|setup| {
                let of = setup.sources.get(own).map(Source::of);
                of.is_some() && group.iter().all(|copy| copy.of.is_some() && copy.of != of)
            })
        };
        for group in waiting {
            let key = match open.contains(own) && !elsewhere(&group) {
                true => own.clone(),
                false => {
                    let of = group.iter().find_map(|copy| copy.of.as_deref());
                    let key = another(own, of, &taken);
                    taken.insert(key.clone());
                    key
                }
            };
            open.remove(own);
            found.extend(group.iter().map(|copy| (copy.id.clone(), key.clone())));
        }
    }
    found
}

/// A free name, with the repository it's from, such as `review--owner-name`.
fn another(own: &Key, of: Option<&str>, taken: &BTreeSet<Key>) -> Key {
    let (kind, name) = parts(own);
    let (stem, end) = match name.strip_suffix(".md") {
        Some(stem) if kind != "Skill" => (stem, ".md"),
        _ => (name, ""),
    };
    let from = of.unwrap_or_default().splitn(3, '/').take(2);
    let from = from.collect::<Vec<_>>().join("-");
    let from = from.chars().take(60).collect::<String>();
    let stem = stem.chars().take(55).collect::<String>();
    let names = (1..).map(|n| {
        let more = if n == 1 {
            String::new()
        } else {
            format!("-{n}")
        };
        key(kind, &format!("{stem}--{from}{more}{end}"))
    });
    let mut free = names.filter(|key| !taken.contains(key));
    free.next().unwrap_or_else(|| own.clone())
}

/// What a resource is a version of, and the commit it was installed from.
fn origin(state: &State, kind: &str, name: &str, path: &Path) -> Option<(PathBuf, Source)> {
    let mut above = path.ancestors();
    let (dir, imported) = above.find_map(|dir| state.imported.get_key_value(dir))?;
    let origin = imported.origin.as_deref()?;
    let (repo, commit) = origin.split_once('@')?;
    if !discovery::valid_repo(repo) || !discovery::valid_revision(commit) {
        return None;
    }
    let path = package::place(&imported.paths, repo, kind, name)?.to_owned();
    let origin = origin.to_owned();
    Some((dir.clone(), Source { origin, path }))
}

/// Read a skill, or say why it can't be sent.
fn skill(path: &Path) -> Result<Files> {
    let mut files = Files::new();
    let mut left = MAX_BYTES;
    package::visit_files(path, Path::new(""), &mut |key, path| {
        ensure!(
            files.len() < MAX_FILES,
            "It has more than {MAX_FILES} files"
        );
        let (file, bytes) = Blob::disk(path).with_context(|| format!("Can't read {key}"))?;
        left = left
            .checked_sub(file.size)
            .context("It is larger than 256 MB")?;
        ensure!(
            key != "SKILL.md" || super::text(&bytes).is_some(),
            "Its SKILL.md isn't text"
        );
        files.insert(key.into(), file);
        Ok(())
    })?;
    Ok(files)
}

impl Here {
    /// Read the collections in `names`. `known` has what the repository holds
    /// already, and is not checked for secrets again.
    #[allow(clippy::too_many_arguments)]
    pub fn read(
        home: &Path,
        config: Option<&Path>,
        state: &State,
        inv: &Inventory,
        names: &BTreeSet<String>,
        places: &BTreeMap<String, Key>,
        notes: &Notes,
        base: &Setup,
        known: [&Setup; 2],
        hide_secrets: bool,
    ) -> Result<Self> {
        let mut here = Self::default();
        let items = inv.items.iter().map(|i| (i.id.as_str(), i));
        let items = items.collect::<BTreeMap<_, _>>();
        let catalog = &state.catalog;
        let mut members = catalog.resolve(inv, home)?;
        members.retain(|name, _| names.contains(name));
        for (name, members) in &mut members {
            // Collections inside this one sync on their own.
            let inside = format!("Included · {name}/");
            members.retain(|_, reasons| reasons.iter().any(|r| !r.starts_with(&inside)));
        }
        let ids = members.values().flat_map(|members| members.keys());
        let ids = ids.collect::<BTreeSet<_>>();
        let present = ids.iter().filter_map(|id| items.get(id.as_str()));
        let present = present.copied().collect::<Vec<_>>();
        let copies = crate::system::each(&present, |item| Copy {
            id: item.id.clone(),
            kind: item.kind,
            name: item.name.clone(),
            of: origin(state, item.kind, &item.name, &item.path).map(|(_, source)| source.of()),
            files: portable(item, state, home, known),
        });
        let mut keys = keys(&copies, places, known);
        let mut found = BTreeMap::<Key, Vec<(String, Result<Files, String>)>>::new();
        for copy in copies {
            let key = &keys[&copy.id];
            if parts(key).1 != copy.name {
                here.setup.names.insert(key.clone(), copy.name);
            }
            let copies = found.entry(key.clone()).or_default();
            copies.push((copy.id, copy.files));
        }
        for id in ids.iter().filter(|id| !items.contains_key(id.as_str())) {
            let key = match places.get(*id) {
                Some(key) => base.resources.contains_key(key).then(|| key.clone()),
                None => lost(id, base),
            };
            let Some(key) = key else { continue };
            let reason = "Its files aren't on this computer any more".to_owned();
            let copies = found.entry(key.clone()).or_default();
            copies.push(((*id).clone(), Err(reason)));
            keys.insert((*id).clone(), key);
        }
        for (name, members) in members {
            let mut own = BTreeSet::new();
            let mut owners = BTreeMap::<&Key, BTreeSet<String>>::new();
            for id in members.keys() {
                let Some(key) = keys.get(id) else { continue };
                if let Some(item) = items.get(id.as_str()) {
                    let owner = owners.entry(key).or_default();
                    if item.scope == "Home" {
                        owner.insert(crate::native::owner(item).into());
                    }
                }
                own.insert(key.clone());
            }
            let deployed = state.assignments.iter().filter(|a| {
                a.target.group == name && a.target.project.is_none() && a.expires.is_none()
            });
            let deployed = deployed.map(|a| a.target.harness.clone()).collect();
            here.deployed.insert(name.clone(), deployed);
            let everything = owners.into_values().reduce(|a, b| &a & &b);
            here.at_home
                .insert(name.clone(), everything.unwrap_or_default());
            // An empty folder above others is only part of their names.
            let recipe = catalog.recipes.get(&name);
            let color = catalog.folder_colors.get(&name).cloned();
            let icon = catalog.folder_icons.get(&name).cloned();
            if own.is_empty()
                && color.is_none()
                && icon.is_none()
                && recipe.is_none_or(|r| r.includes.is_empty() && r.filters.is_empty())
                && !base.collections.contains_key(&name)
                && catalog
                    .groups
                    .iter()
                    .any(|g| g.starts_with(&format!("{name}/")))
            {
                continue;
            }
            here.setup.collections.insert(
                name,
                Collection {
                    color,
                    icon,
                    resources: own,
                    harnesses: BTreeSet::new(),
                },
            );
        }
        for (project, folders) in &notes.folders {
            for folder in folders {
                for (file, contents) in folder.units() {
                    let at = folder.at(&file);
                    let fits = mcp::own_file(&at).map_err(|error| error.to_string());
                    let copies = found.entry(key(notes::KIND, &format!("{project}/{file}")));
                    let id = at.to_string_lossy().into_owned();
                    let files = fits.map(|()| files::held(contents));
                    copies.or_default().push((id, files));
                }
            }
        }
        if let Some(path) = config.filter(|path| path.exists()) {
            let bytes = read_bytes(path);
            let files = bytes.map(|bytes| files::held([(String::new(), bytes)].into()));
            let files = files.and_then(|files| checked(CONFIG, "config.toml", files));
            let files = files.map_err(|error| error.root_cause().to_string());
            let copy = (path.to_string_lossy().into_owned(), files);
            found.insert(setup::config(), vec![copy]);
        }
        let mut held = BTreeMap::new();
        for (key, copies) in found {
            let ids = copies.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>();
            let mut versions = copies.iter().filter_map(|(_, c)| c.as_ref().ok());
            match versions.next() {
                None => {
                    let reason = copies.into_iter().find_map(|(_, c)| c.err());
                    held.insert(key.clone(), reason.unwrap_or_default());
                }
                Some(first) if versions.any(|other| other != first) => {
                    let reason = match parts(&key).0 {
                        notes::KIND => "This project is here twice, with different versions of it",
                        _ => {
                            "Two different versions of it are in your collections. Keep one of them there"
                        }
                    };
                    held.insert(key.clone(), reason.into());
                }
                Some(first) => {
                    here.setup.resources.insert(key.clone(), first.clone());
                }
            }
            here.ids.insert(key, ids);
        }
        here.sources(state, &items, known);
        held.extend(here.private(known, hide_secrets));
        for (key, reason) in held {
            match base.resources.get(&key) {
                Some(old) => {
                    here.setup.resources.insert(key.clone(), old.clone());
                    let source = base.sources.get(&key).cloned();
                    here.setup.sources.remove(&key);
                    here.setup.sources.extend(source.map(|s| (key.clone(), s)));
                }
                None => {
                    let name = here.setup.names.get(&key).cloned();
                    here.setup.forget(&key);
                    here.setup
                        .names
                        .extend(name.map(|name| (key.clone(), name)));
                }
            }
            here.held.insert(key, reason);
        }
        for key in here.setup.resources.keys() {
            let labels = here.ids.get(key).into_iter().flatten();
            let labels = labels.filter_map(|id| catalog.labels.get(id));
            let tags = labels.flat_map(|l| l.tags.clone()).collect::<BTreeSet<_>>();
            if !tags.is_empty() {
                here.setup.tags.insert(key.clone(), tags);
            }
        }
        Ok(here)
    }

    /// Say where resources come from that the repository doesn't have like
    /// this. Files that someone edited are their own.
    fn sources(&mut self, state: &State, items: &BTreeMap<&str, &Resource>, known: [&Setup; 2]) {
        let mut found = vec![];
        for (key, files) in &self.setup.resources {
            let same = known.iter().find(|s| s.resources.get(key) == Some(files));
            if let Some(source) = same.and_then(|s| s.sources.get(key)) {
                self.setup.sources.insert(key.clone(), source.clone());
            } else if let Some(item) = self.ids[key].iter().find_map(|id| items.get(id.as_str()))
                && let Some((dir, source)) = origin(state, item.kind, &item.name, &item.path)
            {
                found.push((key.clone(), dir, source));
            }
        }
        let dirs = found.iter().map(|(_, dir, _)| dir.clone());
        let dirs = dirs
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let same = crate::system::each(&dirs, |dir| package::unchanged(&state.imported[dir], dir));
        let same = dirs.into_iter().zip(same).collect::<BTreeMap<_, _>>();
        let found = found.into_iter().filter(|(_, dir, _)| same[dir]);
        let found = found.map(|(key, _, source)| (key, source));
        self.setup.sources.extend(found);
    }

    /// What looks like it holds a secret, with the reason. Everyone can read
    /// the files of a public repository already, and the ones in there are
    /// examples.
    fn private(&self, known: [&Setup; 2], hide_secrets: bool) -> BTreeMap<Key, String> {
        let fresh = self.setup.resources.iter();
        let sent = |(key, files): &(&Key, &Files)| {
            let mut known = known.iter().filter_map(|s| s.resources.get(*key));
            known.any(|other| other == *files)
        };
        let fresh = fresh.filter(|one| !sent(one)).collect::<Vec<_>>();
        let reasons = crate::system::each(&fresh, |(_, files)| {
            let mut paths = files.keys().filter(|path| !path.is_empty());
            let risky = paths.find(|path| !package::safe_path(path));
            let risky = risky.map(|path| format!("{path} may hold a key"));
            risky.or_else(|| secret(files).filter(|_| hide_secrets))
        });
        let found = fresh.iter().zip(reasons);
        let found = found.filter_map(|((key, _), reason)| Some(((*key).clone(), reason?)));
        let mut found = found.collect::<BTreeMap<_, _>>();
        // One file tells whether its repository is public.
        let mut origins = BTreeMap::new();
        for key in found.keys() {
            if let Some(source) = self.setup.sources.get(key) {
                let file = match (parts(key).0, source.path.as_str()) {
                    ("Skill", ".") => "SKILL.md".into(),
                    ("Skill", path) => format!("{path}/SKILL.md"),
                    (_, path) => path.to_owned(),
                };
                origins.entry(source.origin.as_str()).or_insert(file);
            }
        }
        let asked = origins.into_iter().collect::<Vec<_>>();
        let public = crate::system::each(&asked, |(origin, file)| discovery::public(origin, file));
        let public = asked.iter().zip(public).filter(|(_, yes)| *yes);
        let public = public.map(|((origin, _), _)| *origin);
        let public = public.collect::<BTreeSet<_>>();
        found.retain(|key, _| {
            let source = self.setup.sources.get(key);
            !source.is_some_and(|source| public.contains(source.origin.as_str()))
        });
        found
    }
}

/// A server as a repository keeps it. While it's the same one here, that is
/// what the repository has, because each computer can find the program in
/// another place.
fn server(item: &Resource, home: &Path, [base, theirs]: [&Setup; 2]) -> Result<Files> {
    let mut ours = mcp::canonical(item)?;
    let start = key("MCP", "");
    for (setup, exact) in [(theirs, true), (base, false), (theirs, false)] {
        let servers = setup.resources.range(start.clone()..);
        let servers = servers.take_while(|(key, _)| key.starts_with(&start));
        for (key, files) in servers.filter(|(key, _)| setup.name(key) == item.name) {
            let mut other = local(files, home)?;
            if other != ours && (exact || !mcp::same_program(&other, &ours)) {
                continue;
            }
            // Both sides have this one, so there is no other change to it.
            // Older versions sent this computer's own home folder.
            if theirs.resources.get(key) == Some(files) {
                mcp::leave_home(&mut other, home);
                return Ok(files::held(contents::server(&other)));
            }
            return Ok(files.clone());
        }
    }
    mcp::by_name(&mut ours);
    mcp::leave_home(&mut ours, home);
    ensure!(!mcp::personal(&ours), mcp::PERSONAL);
    Ok(files::held(contents::server(&ours)))
}

/// A server from a repository, for this computer.
pub(super) fn local(files: &Files, home: &Path) -> Result<Value> {
    let mut server = serde_json::from_slice(&files::only(files)?)?;
    mcp::at_home(&mut server, home);
    Ok(server)
}

/// A resource as a repository keeps it, or why it has to stay here. `known`
/// has what both sides had, and what the repository has now.
fn portable(
    item: &Resource,
    state: &State,
    home: &Path,
    known: [&Setup; 2],
) -> Result<Files, String> {
    if !KINDS.contains(&item.kind) {
        return Err(format!("{} files stay on each computer", item.kind));
    }
    let files = match item.kind {
        "Skill" => skill(&item.path),
        "MCP" => server(item, home, known),
        _ => contents(item, &state.catalog).map(files::held),
    };
    files
        .and_then(|files| checked(item.kind, &item.name, files))
        .map_err(|error| {
            let reason = error.root_cause().to_string();
            let known = format!("Cannot share {}. ", item.name);
            let reason = reason.strip_prefix(&known).unwrap_or(&reason);
            // Sharing helps a deployment on this computer, not the others.
            let shared = mcp::shared::lookup(&state.sharing, &item.id).is_some();
            match reason.split_once(". ") {
                Some((what, how)) if how.contains("under MCP servers") => {
                    match how.split_once(", or share") {
                        Some((own, _)) if !shared => format!("{what}. {own}"),
                        _ => what.to_owned(),
                    }
                }
                _ => reason.to_owned(),
            }
        })
}

/// Files to change where they are. One file can hold several MCP servers.
#[derive(Default)]
pub(super) struct Edits(BTreeMap<PathBuf, (Body, Body)>);

/// What a file holds, if it's there.
type Body = Option<Vec<u8>>;

impl Edits {
    /// Change a resource where it is. False when RigRune can't, as for one
    /// inside a harness's own settings file.
    fn replace(
        &mut self,
        git: &Git,
        item: &Resource,
        (state, home): (&State, &Path),
        new: &Files,
    ) -> Result<bool> {
        if item.scope == "Managed"
            || managed(state, &item.path)
            || item.path.canonicalize().ok().as_ref() != Some(&item.path)
        {
            return Ok(false);
        }
        let library = item.readers.first() == Some(&LIBRARY_READER);
        if item.kind == "MCP" {
            if !library {
                return Ok(false);
            }
            let now = match self.0.get(&item.path) {
                Some((_, Some(text))) => text.clone(),
                _ => read_bytes(&item.path)?,
            };
            let mut value = local(new, home)?;
            // The full path to the same program works here for sure.
            let ours = item.server.as_ref().map(|server| &server["command"]);
            let named = json!({ "command": value["command"] });
            let ours = ours.filter(|path| {
                let path = json!({ "command": path });
                mcp::same_program(&named, &path) && mcp::missing(&path).is_none()
            });
            if let Some(path) = ours {
                value["command"] = path.clone();
            }
            let entry = serde_json::to_string_pretty(&json!({ item.name.clone(): value }))?;
            let Ok(text) = entry::splice(item, std::str::from_utf8(&now)?, &entry) else {
                return Ok(false);
            };
            return Ok(self.put(item.path.clone(), Some(text.into_bytes())).is_ok());
        }
        if item.kind == "Hook" && !library {
            return Ok(false);
        }
        let old = match item.kind {
            "Skill" => skill(&item.path)?,
            _ => files::held(contents(item, &state.catalog)?),
        };
        let place = |inside: &str| match (item.kind, inside) {
            (_, "") => item.path.clone(),
            ("Hook", _) => item.path.with_file_name(&item.name).join(inside),
            _ => item.path.join(inside),
        };
        let changed = old.keys().chain(new.keys()).collect::<BTreeSet<_>>();
        let changed = changed
            .into_iter()
            .filter(|path| old.get(*path) != new.get(*path))
            .collect::<Vec<_>>();
        // All of its files, or none of them. History has no room for large ones.
        let large = |file: Option<&Blob>| file.is_some_and(|file| file.size > 2_000_000);
        if changed.iter().any(|path| {
            large(old.get(*path))
                || large(new.get(*path))
                || old.contains_key(*path) && mcp::own_file(&place(path)).is_err()
        }) {
            return Ok(false);
        }
        let (kept, gone) = changed
            .into_iter()
            .partition::<Vec<_>, _>(|path| new.contains_key(*path));
        let bytes = git.load(&kept.iter().map(|path| &new[*path]).collect::<Vec<_>>())?;
        let bodies = kept.into_iter().zip(bytes.into_iter().map(Some));
        for (path, body) in bodies.chain(gone.into_iter().map(|path| (path, None))) {
            self.put(place(path), body)?;
        }
        Ok(true)
    }

    pub fn put(&mut self, path: PathBuf, body: Option<Vec<u8>>) -> Result<()> {
        if let Some((_, after)) = self.0.get_mut(&path) {
            *after = body;
            return Ok(());
        }
        let before = match path.symlink_metadata() {
            Ok(_) => {
                mcp::own_file(&path)?;
                Some(read_bytes(&path)?)
            }
            Err(_) => None,
        };
        self.0.insert(path, (before, body));
        Ok(())
    }

    fn plan(self, state: &State) -> Result<Plan> {
        let changes = self.0.keys().map(|path| format!("Edit {}", path.display()));
        let changes = changes.collect::<Vec<_>>();
        let operations = self
            .0
            .into_iter()
            .map(|(path, (before, body))| Operation::Put {
                path,
                expected: before.map(hash),
                body,
            })
            .collect::<Vec<_>>();
        Ok(Plan {
            review: hash(serde_json::to_vec(&(&changes, state.version))?),
            changes,
            operations,
            next: state.assignments.clone(),
            ..Default::default()
        })
    }
}

/// Put resources that aren't here yet in the library, several at a time.
/// Returns the ID each one got.
fn install(
    (root, home): (&Path, &Path),
    state: &mut State,
    git: &Git,
    fresh: &[(&Key, &Files)],
    next: &Setup,
    origin: &str,
) -> Result<BTreeMap<Key, String>> {
    // With the ones from the same commit, so that they update like any import.
    let mut from = BTreeMap::<&str, Vec<_>>::new();
    for (key, files) in fresh {
        let source = next.sources.get(*key).map_or(origin, |s| &s.origin);
        from.entry(source).or_default().push((*key, *files));
    }
    let mut ids = BTreeMap::new();
    for (origin, mut rest) in from {
        while !rest.is_empty() {
            let (mut size, mut names) = (0, BTreeSet::new());
            let (now, later) = rest.into_iter().partition::<Vec<_>, _>(|(key, files)| {
                let name = (parts(key).0, next.name(key));
                let more = files.values().map(|file| file.size).sum::<usize>();
                // These are folders for the other kinds.
                let folder = |(kind, name): &(&str, &str)| {
                    *kind == "Skill"
                        && matches!(*name, "agents" | "commands" | "instructions" | "hooks")
                };
                let fits = names.is_empty()
                    || names.len() < 200
                        && size + more <= 3_500_000
                        && !names.contains(&name)
                        && !folder(&name)
                        && !names.iter().any(folder);
                if fits {
                    size += more;
                    names.insert(name);
                }
                fits
            });
            rest = later;
            let mut pack = Package::empty();
            pack.origin = Some(origin.chars().take(399).collect());
            pack.local = true;
            let blobs = now.iter().flat_map(|(_, files)| files.values());
            let mut bytes = git.load(&blobs.collect::<Vec<_>>())?.into_iter();
            for (key, files) in &now {
                let mut contents = files.keys().cloned().zip(bytes.by_ref()).collect();
                if parts(key).0 == "MCP" {
                    contents = contents::server(&local(files, home)?);
                }
                pack.add(parts(key).0, next.name(key), &contents)?;
                let source = next.sources.get(*key);
                pack.paths.extend(source.map(|source| source.path.clone()));
            }
            // The same revision may be here with edits. This is another copy.
            if root.join("bundles").join(pack.check()?).exists() {
                let copy = BTreeSet::from([state.version.to_string()]);
                pack.tags.insert("copy".into(), copy);
            }
            let dest = package::record(root, &pack, "", state)?;
            for (key, _) in now {
                let id = installed_id(&dest, parts(key).0, next.name(key));
                ids.insert(key.clone(), id);
            }
        }
    }
    Ok(ids)
}

/// An import whose files another computer updated, once they are written.
pub(super) struct Followed {
    pub dir: PathBuf,
    pub origin: String,
    pub paths: BTreeSet<String>,
}

/// Which imports get to another commit by these edits. That takes every
/// resource in them, or the rest would never update.
fn followed(
    state: &State,
    inv: &Inventory,
    here: &Here,
    next: &Setup,
    edited: &BTreeMap<&str, &Key>,
) -> Vec<Followed> {
    let synced = here
        .ids
        .iter()
        .filter(|(key, _)| !here.held.contains_key(*key) && here.setup.sources.contains_key(*key));
    let synced = synced.flat_map(|(key, ids)| ids.iter().map(move |id| (id.as_str(), key)));
    let synced = synced.collect::<BTreeMap<_, _>>();
    let mut dirs = BTreeMap::<PathBuf, (BTreeSet<&str>, BTreeSet<String>)>::new();
    let from = |item: &Resource| origin(state, item.kind, &item.name, &item.path);
    for item in inv
        .items
        .iter()
        .filter(|item| edited.contains_key(item.id.as_str()))
    {
        dirs.extend(from(item).map(|(dir, _)| (dir, Default::default())));
    }
    let mut stuck = BTreeSet::new();
    for item in &inv.items {
        let dir = item.path.ancestors().find(|dir| dirs.contains_key(*dir));
        let Some(dir) = dir else { continue };
        let found = from(item).and_then(|(_, old)| {
            let key = synced.get(item.id.as_str())?;
            let new = next.sources.get(*key)?;
            let repo = |source: &Source| source.origin.split('@').next().map(str::to_owned);
            (repo(&old) == repo(new)).then_some(new)
        });
        let Some(new) = found else {
            stuck.insert(dir.to_owned());
            continue;
        };
        let (origins, paths) = dirs.get_mut(dir).unwrap();
        paths.insert(new.path.clone());
        if edited.contains_key(item.id.as_str()) {
            origins.insert(&new.origin);
        }
    }
    let dirs = dirs.into_iter().filter(|(dir, (origins, _))| {
        origins.len() == 1 && !stuck.contains(dir) && package::unchanged(&state.imported[dir], dir)
    });
    dirs.map(|(dir, (origins, paths))| Followed {
        dir,
        origin: origins.into_iter().collect(),
        paths,
    })
    .collect()
}

/// A collection that got a new name, with the same resources in it.
fn renames(now: &Setup, next: &Setup, state: &State) -> Vec<(String, String)> {
    let mut found = vec![];
    for (from, old) in &now.collections {
        if next.collections.contains_key(from) || old.resources.is_empty() {
            continue;
        }
        let mut same = next.collections.iter().filter(|(to, new)| {
            !state.catalog.groups.contains(*to)
                && new.resources == old.resources
                && !found.iter().any(|(_, taken)| taken == *to)
        });
        if let (Some((to, _)), None) = (same.next(), same.next())
            && !to.starts_with(&format!("{from}/"))
        {
            found.push((from.clone(), to.clone()));
        }
    }
    found
}

/// Whether deployments use this collection or one inside it.
pub(super) fn in_use(state: &State, name: &str) -> bool {
    let name = BTreeSet::from([name.to_owned()]);
    state
        .assignments
        .iter()
        .any(|a| covers(&name, &a.target.group))
}

pub(super) struct Updated {
    /// Files to change where they are, left for the journal.
    pub plan: Plan,
    /// Collections that stay here although the repository dropped them.
    pub stay: BTreeSet<String>,
    pub renamed: Vec<(String, String)>,
    pub followed: Vec<Followed>,
    /// Every copy of a resource now, as in [`Here`].
    pub ids: BTreeMap<Key, Vec<String>>,
}

/// Make this computer hold `next`. `indexes` has the ones in the repository.
#[allow(clippy::too_many_arguments)]
pub(super) fn update(
    (root, home): (&Path, &Path),
    state: &mut State,
    git: &Git,
    inv: &Inventory,
    here: &Here,
    next: &Setup,
    (notes, indexes): (&Notes, &BTreeMap<String, String>),
    (url, commit): (&str, &str),
) -> Result<Updated> {
    let mut edits = Edits::default();
    let mut ids = here.ids.clone();
    let mut known = BTreeMap::<&str, &Resource>::new();
    let mut named = BTreeMap::<(&str, &str), Vec<&Resource>>::new();
    for item in &inv.items {
        known.insert(&item.id, item);
        let named = named.entry((item.kind, &item.name)).or_default();
        named.push(item);
    }
    // Contents first. What can't change in place gets a new copy.
    let mut fresh = vec![];
    let mut edited = BTreeMap::new();
    let mut moving = BTreeMap::<&Key, Vec<String>>::new();
    notes.update(&here.setup, next, &here.held, indexes, &mut edits)?;
    let own = setup::config();
    let wanted = next.resources.get(&own);
    if !here.held.contains_key(&own) && here.setup.resources.get(&own) != wanted {
        edits.put(
            crate::config::path(root),
            wanted.map(files::only).transpose()?,
        )?;
    }
    let rest = next.resources.iter();
    for (key, wanted) in rest.filter(|(key, _)| ![notes::KIND, CONFIG].contains(&parts(key).0)) {
        if here.held.contains_key(key) || here.setup.resources.get(key) == Some(wanted) {
            continue;
        }
        // One that is gone has another copy here.
        let copies = ids.get(key).into_iter().flatten();
        let copies = copies.filter_map(|id| known.get(id.as_str()).copied());
        let copies = copies.collect::<Vec<_>>();
        if copies.is_empty() {
            let known = [next, &Setup::default()];
            let same = named.get(&(parts(key).0, next.name(key)));
            let same = same.into_iter().flatten().find(|item| {
                item.scope != "Managed" && portable(item, state, home, known).as_ref() == Ok(wanted)
            });
            match same {
                Some(item) => _ = ids.insert(key.clone(), vec![item.id.clone()]),
                None => fresh.push((key, wanted)),
            }
            continue;
        }
        let mut stuck = vec![];
        for item in copies {
            match edits.replace(git, item, (state, home), wanted)? {
                true => _ = edited.insert(item.id.as_str(), key),
                false => stuck.push(item.id.clone()),
            }
        }
        if !stuck.is_empty() {
            ids.get_mut(key).unwrap().retain(|id| !stuck.contains(id));
            moving.insert(key, stuck);
            fresh.push((key, wanted));
        }
    }
    let followed = followed(state, inv, here, next, &edited);
    let origin = format!("{}@{commit}", git::shown(url).replace('@', "-"));
    let installed = install((root, home), state, git, &fresh, next, &origin)?;
    let mut moved = Ids::new();
    for (key, id) in installed {
        for old in moving.remove(&key).unwrap_or_default() {
            for recipe in state.catalog.recipes.values_mut() {
                if recipe.omit.remove(&old) {
                    recipe.omit.insert(id.clone());
                }
            }
            if let Some(labels) = state.catalog.labels.remove(&old) {
                let target = state.catalog.labels.entry(id.clone()).or_default();
                target.groups.extend(labels.groups);
                target.tags.extend(labels.tags);
                target.favorite |= labels.favorite;
                target.icon = target.icon.take().or(labels.icon);
                target.icon_color = target.icon_color.take().or(labels.icon_color);
            }
            moved.insert(old, id.clone());
        }
        ids.entry(key).or_default().push(id);
    }
    state.rekey(&moved);
    // Then the collections.
    let mut now = here.setup.collections.clone();
    let renamed = renames(&here.setup, next, state);
    for (from, to) in &renamed {
        rename(state, from, to)?;
        if let Some(collection) = now.remove(from) {
            now.insert(to.clone(), collection);
        }
    }
    let mut stay = BTreeSet::new();
    for name in now
        .keys()
        .filter(|name| !next.collections.contains_key(*name))
    {
        if in_use(state, name) {
            stay.insert(name.clone());
            continue;
        }
        let catalog = &mut state.catalog;
        for labels in catalog.labels.values_mut() {
            labels.groups.remove(name);
        }
        catalog.recipes.remove(name);
        for recipe in catalog.recipes.values_mut() {
            recipe.includes.remove(name);
        }
        catalog.folder_colors.remove(name);
        catalog.folder_icons.remove(name);
        // It still has its place above other collections.
        if !catalog
            .groups
            .iter()
            .any(|g| g.starts_with(&format!("{name}/")))
        {
            catalog.groups.remove(name);
        }
    }
    state.profiles.prune(&state.catalog);
    let empty = Collection::default();
    for (name, collection) in &next.collections {
        let before = now.get(name).unwrap_or(&empty);
        let catalog = &mut state.catalog;
        catalog.add_group(name);
        for (map, old, new) in [
            (&mut catalog.folder_colors, &before.color, &collection.color),
            (&mut catalog.folder_icons, &before.icon, &collection.icon),
        ] {
            match new {
                _ if old == new => (),
                Some(value) => _ = map.insert(name.clone(), value.clone()),
                None => _ = map.remove(name),
            }
        }
        for key in collection.resources.difference(&before.resources) {
            if here.held.contains_key(key) {
                continue;
            }
            let Some(id) = ids.get(key).and_then(|ids| ids.first()) else {
                continue;
            };
            if let Some(recipe) = catalog.recipes.get_mut(name) {
                recipe.omit.remove(id);
            }
            let labels = catalog.labels.entry(id.clone()).or_default();
            labels.groups.insert(name.clone());
        }
        for key in before.resources.difference(&collection.resources) {
            for id in ids.get(key).into_iter().flatten() {
                if let Some(labels) = catalog.labels.get_mut(id) {
                    labels.groups.remove(name);
                }
                // A filter or another collection may bring it in.
                if let Some(recipe) = catalog.recipes.get_mut(name)
                    && !(recipe.includes.is_empty() && recipe.filters.is_empty())
                {
                    recipe.omit.insert(id.clone());
                }
            }
        }
    }
    let none = BTreeSet::new();
    for key in next
        .resources
        .keys()
        .filter(|key| !here.held.contains_key(*key))
    {
        let old = here.setup.tags.get(key).unwrap_or(&none);
        let new = next.tags.get(key).unwrap_or(&none);
        if old == new {
            continue;
        }
        for id in ids.get(key).into_iter().flatten() {
            let labels = state.catalog.labels.entry(id.clone()).or_default();
            labels
                .tags
                .retain(|tag| !old.contains(tag) || new.contains(tag));
            labels.tags.extend(new.iter().cloned());
        }
    }
    Ok(Updated {
        plan: edits.plan(state)?,
        stay,
        renamed,
        followed,
        ids,
    })
}

/// Give a collection a new name everywhere it's known by the old one.
pub(crate) fn rename(state: &mut State, from: &str, to: &str) -> Result<()> {
    state.catalog.rename(from, to)?;
    for assignment in &mut state.assignments {
        let group = &mut assignment.target.group;
        *group = crate::catalog::renamed(group, from, to);
    }
    state.journal.rename(from, to);
    state.profiles.rename_group(from, to);
    for setup in state.setups.values_mut() {
        setup.group = crate::catalog::renamed(&setup.group, from, to);
    }
    crate::library::suggest::rename(&mut state.suited, from, to);
    for repository in state.repositories.values_mut() {
        repository.rename(from, to);
    }
    Ok(())
}

/// Write the files, as one step that History can take back.
pub(super) fn write(path: &Path, state: &mut State, plan: Plan, title: String) -> Result<()> {
    if plan.operations.is_empty() {
        return crate::library::persist(path, state);
    }
    let review = plan.review.clone();
    recovery::apply(path, state, plan, &review, title)
}
