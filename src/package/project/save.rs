//! Write a collection into a project, for people who use APM and for RigRune
//! on other computers. What GitHub has is named with its commit. The rest is
//! copied into the project's own folder for APM.
use super::{
    file::{self, Change, Entry, LOCK, MANIFEST, OWN, Source},
    *,
};
use crate::{
    deploy::{self, Operation},
    inventory::read_bytes,
};

const HOOK: &str = "apm install stops when some harnesses get a hook, so hooks aren't saved";

type Body = Option<Vec<u8>>;

/// A project's files as they are and as they will be, by path inside it.
struct Files<'a> {
    folder: &'a Path,
    all: BTreeMap<String, (Body, Body)>,
}

impl Files<'_> {
    /// Links could lead out of the project.
    fn read(&self, path: &str) -> Result<Body> {
        let mut at = self.folder.to_owned();
        for part in path.split('/') {
            at.push(part);
            match std::fs::symlink_metadata(&at) {
                Ok(meta) => ensure!(
                    !meta.is_symlink(),
                    "{} is a link. RigRune only writes to the project's own files",
                    at.display()
                ),
                Err(_) => return Ok(None),
            }
        }
        Ok(Some(read_bytes(&at)?))
    }

    fn put(&mut self, path: String, body: Body) -> Result<()> {
        let before = self.read(&path)?;
        self.all.insert(path, (before, body));
        Ok(())
    }

    /// Give a folder these files and no others.
    fn replace(&mut self, folder: &str, files: Contents) -> Result<()> {
        let mut old = vec![];
        list(&self.folder.join(folder), folder, &mut old)?;
        for path in old {
            let name = path.strip_prefix(folder).unwrap_or(&path);
            if !files.contains_key(name.trim_start_matches('/')) {
                self.put(path, None)?;
            }
        }
        for (name, body) in files {
            self.put(format!("{folder}/{name}"), Some(body))?;
        }
        Ok(())
    }
}

fn list(at: &Path, name: &str, found: &mut Vec<String>) -> Result<()> {
    if !at.is_dir() {
        return Ok(());
    }
    for entry in std::fs::read_dir(at)? {
        let entry = entry?;
        let part = entry.file_name();
        let path = format!("{name}/{}", part.to_str().context("Unsupported file name")?);
        ensure!(found.len() < 4096, "{name} has too many files");
        match entry.file_type()?.is_dir() {
            true => list(&entry.path(), &path, found)?,
            false => found.push(path),
        }
    }
    Ok(())
}

/// Where a resource is in the project's own folder. The first is a folder.
fn own(kind: &str, name: &str) -> Option<String> {
    let stem = |ends: [&str; 2]| {
        let found = ends.iter().find_map(|end| name.strip_suffix(end));
        found.unwrap_or(name).to_owned()
    };
    Some(match kind {
        "Skill" => format!("{OWN}/skills/{name}"),
        "Agent" => format!("{OWN}/agents/{}.agent.md", stem([".agent.md", ".md"])),
        "Command" => format!("{OWN}/prompts/{}.prompt.md", stem([".prompt.md", ".md"])),
        _ => return None,
    })
}

/// The kind and name that something at this path gets in the library.
fn key(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    match discovery::document_kind(path) {
        Some(kind) => format!("{kind}:{name}"),
        None => format!("Skill:{name}"),
    }
}

/// Where a resource is in the repository that its import came from.
fn place<'a>(paths: &'a BTreeSet<String>, item: &Resource) -> Option<&'a str> {
    let named = |path: &&String| path.rsplit('/').next() == Some(&*item.name);
    let found = paths.iter().find(named);
    let root = || paths.get(".").filter(|_| item.kind == "Skill");
    found.or_else(root).map(String::as_str)
}

pub(crate) struct Saved {
    pub plan: deploy::Plan,
    pub shown: Value,
    folder: PathBuf,
    setup: Setup,
}

impl Saved {
    /// Remember what the file has now. This is saved together with the files.
    pub fn remember(&self, state: &mut State) {
        state.setups.insert(self.folder.clone(), self.setup.clone());
    }

    /// Other people on this computer can read a project's files, unlike the
    /// ones RigRune writes elsewhere.
    pub fn open(paths: &BTreeSet<PathBuf>) {
        use std::os::unix::fs::PermissionsExt;
        for path in paths {
            let Ok(meta) = std::fs::symlink_metadata(path) else {
                continue;
            };
            let mode = match meta.permissions().mode() & 0o777 {
                0o600 if meta.is_file() => 0o644,
                0o700 if meta.is_dir() => 0o755,
                _ => continue,
            };
            let _ = std::fs::set_permissions(path, PermissionsExt::from_mode(mode));
        }
    }

    /// Files and folders that aren't there yet.
    pub fn created(&self) -> BTreeSet<PathBuf> {
        let puts = self.plan.operations.iter().filter_map(|step| match step {
            Operation::Put { path, .. } => Some(path),
            _ => None,
        });
        let inside = |path: &&Path| path.starts_with(&self.folder) && !path.exists();
        let all = puts.flat_map(|path| path.ancestors().take_while(inside));
        all.map(Path::to_owned).collect()
    }
}

/// `hide` leaves out files that seem to have a password or key in them.
pub(crate) fn save(
    home: &Path,
    state: &State,
    inv: &Inventory,
    (folder, group, harnesses): (&Path, &str, &BTreeSet<String>),
    hide: bool,
) -> Result<Saved> {
    let folder = file::folder(folder)?;
    ensure!(
        folder != home && folder != Path::new("/"),
        "Choose a project's folder. This is {}",
        folder.display()
    );
    let catalog = &state.catalog;
    let members = catalog.resolve(inv, home)?.remove(group);
    let members = members.context("Unknown collection")?;
    let members = inv.items.iter().filter(|r| members.contains_key(&r.id));
    let members = members.collect::<Vec<_>>();
    ensure!(!members.is_empty(), "{group} is empty");
    let before = state.setups.get(&folder).filter(|s| s.group == group);
    let mut files = Files {
        folder: &folder,
        all: BTreeMap::new(),
    };
    let text = |bytes: Option<Vec<u8>>| bytes.map(String::from_utf8).transpose();
    let manifest = text(files.read(MANIFEST)?).with_context(|| format!("Can't read {MANIFEST}"))?;
    let lock = text(files.read(LOCK)?).with_context(|| format!("Can't read {LOCK}"))?;
    let (packages, servers) = match &manifest {
        Some(text) => file::entries(text, lock.as_deref())?,
        None => (vec![], vec![]),
    };

    // Where each import is from. Edited files are no longer what GitHub has.
    let import = |item: &Resource| {
        let mut all = state.imported.iter();
        all.find(|(dir, _)| item.path.starts_with(dir) && catalog.sources.contains(*dir))
    };
    let mut same = BTreeMap::new();
    for (dir, imported) in members.iter().filter_map(|item| import(item)) {
        same.entry(dir).or_insert_with(|| {
            imports::fingerprint(dir).is_ok_and(|now| now == imported.fingerprint)
        });
    }
    let intact = |item: &Resource| import(item).is_some_and(|(dir, _)| same[dir]);
    // The same as in the file the last time, so what the file has now is newer.
    let theirs = |item: &Resource| {
        let base = before.and_then(|s| s.items.get(&label(item.kind, &item.name)));
        base.is_some() && content(item, state).and_then(|c| digest(&c)).ok().as_ref() == base
    };
    let source = |item: &Resource| -> Option<Source> {
        let (dir, imported) = import(item).filter(|_| intact(item))?;
        let (repo, commit) = catalog.origins.get(dir)?.split_once('@')?;
        let known = discovery::valid_repo(repo) && discovery::valid_revision(commit);
        known.then_some(Source {
            repo: Some(repo.into()),
            reference: Some(commit.into()),
            path: place(&imported.paths, item)?.into(),
            skills: None,
        })
    };
    let had = |key: &str| before.is_some_and(|setup| setup.items.contains_key(key));
    let has = |key: &str| {
        let mut all = members.iter();
        all.any(|item| label(item.kind, &item.name) == key)
    };

    // Entries go when the collection no longer has all that they brought in,
    // or has another version of it.
    let covers = |entry: &Entry, item: &Resource| {
        let found = entry.source.as_ref().zip(source(item));
        found.is_some_and(|(old, new)| {
            old.covers(new.repo.as_deref().unwrap_or_default(), &new.path)
                && (theirs(item) || old.reference == new.reference)
        })
    };
    let mut change = Change::default();
    for (at, entry) in packages.iter().enumerate() {
        let Some(old) = entry.source.as_ref().filter(|s| s.repo.is_some()) else {
            continue;
        };
        let brought = before.iter().flat_map(|setup| &setup.imports);
        let missing = brought.into_iter().any(|dir| {
            let origin = catalog.origins.get(dir).and_then(|o| o.split_once('@'));
            let paths = state.imported.get(dir).map(|i| &i.paths);
            let Some(((repo, _), paths)) = origin.zip(paths) else {
                return false;
            };
            paths
                .iter()
                .filter(|path| old.covers(repo, path))
                .any(|path| {
                    let mut here = members.iter().filter(|item| item.path.starts_with(dir));
                    !here.any(|item| theirs(item) && place(paths, item) == Some(path))
                })
        });
        // One that RigRune wrote names a single resource.
        let single = key(&old.path);
        let newer = members.iter().any(|item| {
            let new = source(item);
            new.is_some_and(|new| {
                new.path == old.path
                    && old.covers(new.repo.as_deref().unwrap_or_default(), &new.path)
            }) && !covers(entry, item)
        });
        if missing || newer || had(&single) && !has(&single) {
            change.drop.insert(at);
        }
    }
    let stays = |item: &Resource| {
        let mut kept = packages.iter().enumerate();
        kept.any(|(at, entry)| !change.drop.contains(&at) && covers(entry, item))
    };

    // The project's own files, and folders that its manifest names.
    let whole = Source {
        repo: None,
        reference: None,
        path: ".".into(),
        skills: None,
    };
    let locals = packages.iter().filter_map(|entry| entry.source.as_ref());
    let locals = locals.filter(|source| source.repo.is_none());
    let locals = std::iter::once(&whole).chain(locals).collect::<Vec<_>>();
    let local = discovery::local(&folder, &locals, true)?.pieces;

    let mut items = vec![];
    let mut kept = BTreeMap::new();
    let mut left = vec![];
    let mut add = vec![];
    let mut served = Change::default();
    let mut written = BTreeSet::new();
    for item in &members {
        let (kind, name) = (item.kind, &item.name);
        let id = label(kind, name);
        if kind == "Hook" {
            left.push(Left::new(name, HOOK));
            continue;
        }
        let mut done = |how: &str, from: Option<String>| {
            items.push(json!({"kind": kind, "name": name, "how": how, "from": from}));
        };
        let content = match content(item, state) {
            Ok(content) => content,
            Err(error) => {
                left.push(Left::new(name, format!("{error:#}")));
                continue;
            }
        };
        let mine = digest(&content)?;
        // A newer version in the file is still for the next install.
        let agreed = match theirs(item) {
            true => before.and_then(|s| s.items.get(&id)).cloned(),
            false => None,
        };
        let agreed = agreed.unwrap_or(mine);
        let here = local
            .iter()
            .find(|piece| piece.key() == (kind, name.clone()));
        let equal = |piece: &&Piece| piece.package.only().is_ok_and(|c| c == content);
        if here.is_some_and(|piece| equal(&piece)) || here.is_some() && theirs(item) {
            done("there", None);
            kept.insert(id, agreed);
            continue;
        }
        if let Some(source) = source(item) {
            // APM only takes a single file when it is named for its kind.
            let file = discovery::document_kind(&source.path).is_some();
            let known = stays(item);
            if known || !file || source.path.ends_with(".agent.md") {
                done(if known { "there" } else { "github" }, source.repo.clone());
                if !known {
                    add.push(file::package(&source));
                }
                kept.insert(id, agreed);
                continue;
            }
        }
        // Someone will commit these files.
        let secret = content.values().find_map(|bytes| {
            let text = std::str::from_utf8(bytes).ok().filter(|_| hide)?;
            crate::secrets::take_out(text).1.first().copied()
        });
        if let Some((line, what)) = secret {
            let why = format!(
                "Line {line} looks like a secret ({what}), and people share a project's files"
            );
            left.push(Left::new(name, why));
            continue;
        }
        if kind == "MCP" {
            let config: Value = serde_json::from_slice(&content[""])?;
            let at = servers
                .iter()
                .position(|entry| file::short(&entry.title()) == name);
            let entry = file::defined(name, &config);
            let private = state.sharing.get(&item.id).and_then(|s| s.config().ok());
            let private = private.and_then(|c| c["env"].as_object().cloned());
            if let Some(at) = at {
                if theirs(item) || servers[at].value == entry {
                    done("there", None);
                    kept.insert(id, agreed);
                    continue;
                }
                served.drop.insert(at);
            }
            served.add.push(entry);
            for variable in private.iter().flat_map(Map::keys) {
                let why = "Its value stays on this computer. Others set their own";
                left.push(Left::note(format!("{variable} for {name}"), why));
            }
            done("file", None);
            kept.insert(id, agreed);
            continue;
        }
        let Some(path) = own(kind, name) else {
            left.push(Left::new(
                name,
                format!("{kind} files stay on each computer"),
            ));
            continue;
        };
        if !written.insert(path.clone()) {
            left.push(Left::new(name, "Another one is saved under the same name"));
            continue;
        }
        let base = before.and_then(|setup| setup.items.get(&id));
        let theirs = here.and_then(|piece| digest(&piece.package.only().ok()?).ok());
        if theirs.is_some() && theirs.as_ref() != base {
            let why = "The project has another version, which this replaces";
            left.push(Left::note(name, why));
        }
        match kind {
            "Skill" => files.replace(&path, content)?,
            _ => files.put(path, content.into_values().next())?,
        }
        done("copy", None);
        kept.insert(id, agreed);
    }
    change.add = add;
    for (at, entry) in servers.iter().enumerate() {
        let id = format!("MCP:{}", file::short(&entry.title()));
        if had(&id) && !has(&id) {
            served.drop.insert(at);
        }
    }
    // Files of what the collection no longer has.
    for id in before.iter().flat_map(|setup| setup.items.keys()) {
        let (kind, name) = id.split_once(':').unwrap_or_default();
        let Some(path) = own(kind, name).filter(|_| !has(id)) else {
            continue;
        };
        match kind {
            "Skill" => files.replace(&path, Default::default())?,
            _ if files.read(&path)?.is_some() => files.put(path, None)?,
            _ => {}
        }
    }

    let title = |all: &[Entry], change: &Change| {
        let gone = change.drop.iter().map(|at| all[*at].title());
        gone.collect::<Vec<_>>()
    };
    let mut dropped = title(&packages, &change);
    dropped.extend(title(&servers, &served));
    // A manifest is for APM's harnesses, and it can name no others.
    let mut targets = vec![];
    for harness in harnesses {
        match file::target(harness) {
            Some(target) => targets.push(target),
            None => left.push(Left::new(harness, "APM doesn't support this harness")),
        }
    }
    if manifest.is_some() && !targets.is_empty() {
        let why = format!("{MANIFEST} is there already, and its harnesses stay as they are");
        left.push(Left::note("Harnesses", why));
    }
    let changed = file::Contents {
        name: named("", &folder),
        targets,
        packages: change,
        servers: served,
        own: folder.join(OWN).is_dir() || files.all.keys().any(|path| path.starts_with(OWN)),
    };
    ensure!(!kept.is_empty(), "Nothing in {group} can be saved. {}", {
        let all = left.iter().map(|one| format!("{}: {}", one.name, one.why));
        all.collect::<Vec<_>>().join(". ")
    });
    let text = changed.text(manifest.as_deref())?;
    files.put(MANIFEST.into(), Some(text.into_bytes()))?;

    let mut plan = deploy::Plan::default();
    let mut differences = vec![];
    let mut digests = vec![];
    for (path, (old, new)) in files.all {
        if old == new {
            continue;
        }
        let verb = match (&old, &new) {
            (None, _) => "Create",
            (_, None) => "Delete",
            _ => "Edit",
        };
        // One line for each skill, not for each of its files.
        let skills = format!("{OWN}/skills/");
        let skill = path.strip_prefix(&skills).and_then(|p| p.split_once('/'));
        let line = match skill {
            Some((name, _)) => {
                let new = !folder.join(format!("{skills}{name}")).exists();
                let gone = !written.contains(&format!("{skills}{name}"));
                let verb = match (new, gone) {
                    (true, _) => "Create",
                    (_, true) => "Delete",
                    _ => "Edit",
                };
                format!("{verb} · {skills}{name}")
            }
            None => format!("{verb} · {path}"),
        };
        if !plan.changes.contains(&line) {
            plan.changes.push(line);
        }
        let real = folder.join(&path);
        if old.is_some() {
            crate::mcp::writable(&real).with_context(|| real.display().to_string())?;
        }
        let expected = old.as_ref().map(hash);
        digests.push(json!([real, expected, new.as_ref().map(hash)]));
        differences.push(difference(path, old.as_ref(), new.as_ref()));
        plan.operations.push(Operation::Put {
            path: real,
            expected,
            body: new,
        });
    }
    // The manifest says the most.
    let first = |path: &str| !path.ends_with(MANIFEST);
    plan.changes.sort_by_key(|line| first(line));
    differences.sort_by_key(|file| first(&file.path));
    plan.next.clone_from(&state.assignments);
    let facts = json!(["save", folder, group, state.version, digests]);
    plan.review = hash(serde_json::to_vec(&facts)?);
    let setup = Setup {
        group: group.into(),
        imports: before.map(|s| s.imports.clone()).unwrap_or_default(),
        items: kept,
    };
    let shown = json!({
        "folder": folder,
        "group": group,
        "new": manifest.is_none(),
        "items": items,
        "left": left,
        "dropped": dropped,
        "changes": plan.changes,
        "blocked": [],
        "files": differences,
        "review": plan.review,
    });
    Ok(Saved {
        plan,
        shown,
        folder: folder.clone(),
        setup,
    })
}
