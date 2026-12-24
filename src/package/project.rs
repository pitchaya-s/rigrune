//! Set up a project from `apm.yml`, the project file of Microsoft's Agent
//! Package Manager, and write one from a collection. RigRune reads what the
//! project asks for into a collection, which is deployed like any other.
mod file;
mod save;

use super::{
    Package,
    abilities::{self, Ability},
    contents::{self, Contents},
    directories, discovery, imports, record,
};
use crate::{
    Catalog, State,
    deploy::{Ids, difference::Difference, hash},
    inventory::{Inventory, Resource, read_text},
};
use anyhow::{Context, Result, ensure};
pub(super) use file::{MANIFEST, OWN, Source};
use file::{Server, folder};
pub(crate) use save::{Saved, save};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Deserialize, Serialize)]
#[serde(tag = "operation", rename_all = "lowercase")]
pub enum Request {
    /// Bring what the project's file asks for into a collection.
    Install {
        folder: PathBuf,
        /// The one from the last time, or one named after the project.
        #[serde(default)]
        group: Option<String>,
        #[serde(default)]
        review: Option<String>,
    },
    /// Write a collection into the project's file.
    Save {
        folder: PathBuf,
        group: String,
        /// The harnesses that a new file is for.
        #[serde(default)]
        harnesses: BTreeSet<String>,
        #[serde(default)]
        review: Option<String>,
    },
}

/// Something that stays out, and why.
#[derive(Clone, Debug, Serialize)]
pub struct Left {
    pub name: String,
    pub why: String,
    /// It doesn't stay out, but something about it does.
    pub kept: bool,
}

impl Left {
    pub fn new(name: impl ToString, why: impl Into<String>) -> Self {
        Self {
            name: name.to_string(),
            why: why.into(),
            kept: false,
        }
    }

    fn note(name: impl ToString, why: impl Into<String>) -> Self {
        Self {
            kept: true,
            ..Self::new(name, why)
        }
    }
}

/// One resource that a project file asks for.
#[derive(Clone)]
pub(super) struct Piece {
    pub package: Package,
    pub abilities: Vec<Ability>,
    /// The repository it is in. None for one of the project's own.
    pub from: Option<String>,
}

impl Piece {
    fn key(&self) -> (&'static str, String) {
        self.package.entries().remove(0)
    }
}

/// The collection that a project was set up in.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Setup {
    pub group: String,
    /// The imports that its file brought in.
    #[serde(default)]
    pub imports: BTreeSet<PathBuf>,
    /// What the two had when they were last the same: a digest of the content
    /// by kind and name, such as `Skill:review`. It tells who changed what.
    #[serde(default)]
    pub items: BTreeMap<String, String>,
}

fn label(kind: &str, name: &str) -> String {
    format!("{kind}:{name}")
}

fn digest(content: &Contents) -> Result<String> {
    let files = content.iter().map(|(path, bytes)| (path, hash(bytes)));
    Ok(hash(serde_json::to_vec(
        &files.collect::<BTreeMap<_, _>>(),
    )?))
}

fn difference(path: String, before: Option<&Vec<u8>>, after: Option<&Vec<u8>>) -> Difference {
    let text = |bytes: &Vec<u8>| {
        let text = String::from_utf8(bytes.clone()).ok();
        text.filter(|text| !text.contains('\0'))
    };
    match (before.map(text), after.map(text)) {
        (Some(None), _) | (_, Some(None)) => Difference::unreadable(path),
        (before, after) => Difference::new(path, before.flatten(), after.flatten()),
    }
}

/// A resource as a project's file can have it. Settings that stay on this
/// computer leave their names.
fn content(item: &Resource, state: &State) -> Result<Contents> {
    let content = contents::contents(item, &state.catalog)?;
    let private = state.sharing.get(&item.id).and_then(|s| s.config().ok());
    let private = private
        .as_ref()
        .and_then(|config| config["env"].as_object());
    let Some(names) = private.filter(|_| item.kind == "MCP").map(Map::keys) else {
        return Ok(content);
    };
    let mut config: Value = serde_json::from_slice(&content[""])?;
    if config.get("command").is_some() {
        let mut env = config["env"].as_object().cloned().unwrap_or_default();
        for name in names {
            env.entry(name.clone())
                .or_insert_with(|| json!(format!("${{{name}}}")));
        }
        config["env"] = Value::Object(env);
    }
    Ok(contents::server(&config))
}

/// Whether a manifest names packages that would be installed with it.
pub(super) fn needs_packages(text: &[u8]) -> bool {
    let text = String::from_utf8_lossy(text);
    file::read(&text, None).is_ok_and(|p| !p.sources.is_empty() || !p.left.is_empty())
}

/// Everything that a project's file asks for.
pub(crate) struct Wanted {
    folder: PathBuf,
    name: String,
    harnesses: Option<Vec<&'static str>>,
    pieces: Vec<Piece>,
    left: Vec<Left>,
    /// Something couldn't be read, so nothing is known to be gone.
    partial: bool,
}

/// What came from GitHub lately. An install takes the files that were just
/// reviewed, also when a branch has moved on.
type Lately = Vec<(String, Instant, discovery::Bundle)>;
static LATELY: Mutex<Lately> = Mutex::new(vec![]);
const LATELY_FOR: Duration = Duration::from_secs(600);

fn github(repo: &str, sources: &[&Source], locked: bool) -> Result<discovery::Bundle> {
    let key = format!("{repo} {sources:?} {locked}");
    let known = |all: &mut Lately| {
        all.retain(|(_, at, _)| at.elapsed() < LATELY_FOR);
        let known = all.iter().find(|(name, ..)| *name == key);
        known.map(|(.., bundle)| bundle.clone())
    };
    if let Some(bundle) = known(&mut LATELY.lock().unwrap()) {
        return Ok(bundle);
    }
    let reference = sources[0].reference.as_deref();
    let bundle = discovery::github(repo, reference, sources, locked)?;
    let mut all = LATELY.lock().unwrap();
    all.truncate(30);
    all.insert(0, (key, Instant::now(), bundle.clone()));
    Ok(bundle)
}

/// Read a project's file, and everything it names. This goes online, so it
/// never holds the library's lock.
pub(crate) fn fetch(place: &Path) -> Result<Wanted> {
    let folder = folder(place)?;
    let at = folder.join(MANIFEST);
    ensure!(
        at.is_file(),
        "There is no {MANIFEST} in {}. Write one with rigrune project save COLLECTION",
        folder.display()
    );
    let manifest = read_text(&at)?;
    let lock = folder.join(file::LOCK);
    let lock = lock.is_file().then(|| read_text(&lock)).transpose()?;
    let project = file::read(&manifest, lock.as_deref())?;
    let mut left = project.left;
    let mut pieces = vec![];
    let own = Source {
        repo: None,
        reference: None,
        path: ".".into(),
        skills: None,
    };
    let mut locals = vec![&own];
    let mut groups = vec![];
    for source in &project.sources {
        let Some(repo) = &source.repo else {
            locals.push(source);
            continue;
        };
        let same = |(name, sources): &&mut (&String, Vec<&Source>)| {
            *name == repo && sources[0].reference == source.reference
        };
        match groups.iter_mut().find(same) {
            Some((_, sources)) => sources.push(source),
            None => groups.push((repo, vec![source])),
        }
    }
    let bundle = discovery::local(&folder, &locals, project.locked)?;
    let mut partial = bundle.partial;
    pieces.extend(bundle.pieces);
    left.extend(bundle.left);
    let mut failed = vec![];
    // A few at a time, since each one is a download.
    for some in groups.chunks(4) {
        let found = std::thread::scope(|scope| {
            let run =
                |(repo, sources): &(&String, Vec<&Source>)| github(repo, sources, project.locked);
            let threads = some.iter().map(|one| scope.spawn(move || run(one)));
            let threads = threads.collect::<Vec<_>>();
            let done = threads.into_iter().map(|t| t.join());
            done.collect::<Vec<_>>()
        });
        for ((_, sources), found) in some.iter().zip(found) {
            match found.unwrap_or_else(|_| anyhow::bail!("Can't read this package")) {
                Ok(bundle) => {
                    partial |= bundle.partial;
                    pieces.extend(bundle.pieces);
                    left.extend(bundle.left);
                }
                Err(error) => {
                    for source in sources {
                        failed.push(Left::new(source.title(), format!("{error:#}")));
                    }
                }
            }
        }
    }
    for server in project.servers {
        let name = match &server {
            Server::Listed(name, _) | Server::Defined(name, _) => name.clone(),
        };
        let found = match server {
            Server::Defined(name, config) => Ok(Some((name, config))),
            Server::Listed(name, env) => listed(&name, &env),
        };
        match found {
            Ok(Some((short, config))) => match served(&short, config) {
                Ok(piece) => pieces.push(piece),
                Err(error) => {
                    partial = true;
                    left.push(Left::new(name, format!("{error:#}")));
                }
            },
            Ok(None) => left.push(Left::new(
                name,
                "The MCP registries don't list a server that RigRune can start",
            )),
            Err(error) => failed.push(Left::new(name, format!("{error:#}"))),
        }
    }
    if let (Some(first), true) = (failed.first(), pieces.is_empty()) {
        anyhow::bail!("Can't read {}. {}", first.name, first.why);
    }
    partial |= !failed.is_empty();
    left.extend(failed);
    Ok(Wanted {
        name: named(&project.name, &folder),
        folder,
        harnesses: project.harnesses,
        pieces: once(pieces, &mut left),
        left,
        partial,
    })
}

/// A collection name from what a project calls itself.
fn named(name: &str, folder: &Path) -> String {
    let plain = |name: &str| {
        let words = name.split('/').map(str::trim).filter(|s| !s.is_empty());
        let name = words.collect::<Vec<_>>().join("-");
        name.chars().filter(|c| !c.is_control()).take(60).collect()
    };
    let base = folder.file_name().map(|name| name.to_string_lossy());
    let names = [plain(name), plain(&base.unwrap_or_default())];
    let found = names.into_iter().find(|name: &String| !name.is_empty());
    found.unwrap_or_else(|| "Project".into())
}

fn served(name: &str, config: Value) -> Result<Piece> {
    let mut package = Package::empty();
    package.servers.insert(name.into(), config);
    package.check().map_err(|e| {
        // The outer message only names the server again.
        anyhow::anyhow!("{}", e.root_cause())
    })?;
    Ok(Piece {
        abilities: package.abilities(|_| false)?,
        package,
        from: None,
    })
}

/// A server that a registry describes. GitHub's is the one APM asks.
fn listed(name: &str, env: &Map<String, Value>) -> Result<Option<(String, Value)>> {
    for source in [Some("github"), None] {
        let found = directories::search(name, source.is_none(), source, 0)?;
        let results = found["results"].as_array().into_iter().flatten();
        let exact = |item: &&Value| {
            let listed = item["name"].as_str();
            listed.is_some_and(|listed| listed.eq_ignore_ascii_case(name))
        };
        let Some(item) = results.into_iter().find(exact) else {
            continue;
        };
        let mut config = match (&item["setup"]["config"], &item["url"]) {
            (Value::Null, Value::String(url)) => json!({"type": "http", "url": url}),
            (Value::Null, _) => continue,
            (config, _) => config.clone(),
        };
        if let Some(headers) = config.get_mut("headers").and_then(Value::as_object_mut) {
            headers.retain(|_, value| value.as_str().is_none_or(|v| !v.contains("${}")));
        }
        if let Some(own) = config.get_mut("env").and_then(Value::as_object_mut) {
            own.extend(env.clone());
            // Each computer has its own value.
            for (key, value) in own.iter_mut().filter(|(_, value)| *value == "") {
                *value = json!(format!("${{{key}}}"));
            }
        } else if !env.is_empty() && config.get("command").is_some() {
            config["env"] = json!(env);
        }
        return Ok(Some((file::short(name).into(), config)));
    }
    Ok(None)
}

/// A collection has room for one resource of a kind with the same name.
fn once(pieces: Vec<Piece>, left: &mut Vec<Left>) -> Vec<Piece> {
    let mut kept: Vec<Piece> = vec![];
    for piece in pieces {
        let (kind, name) = piece.key();
        let Some(first) = kept
            .iter()
            .find(|other| other.key() == (kind, name.clone()))
        else {
            kept.push(piece);
            continue;
        };
        let same = |one: &Piece| one.package.only().ok();
        if same(first) != same(&piece) {
            let place = |piece: &Piece| piece.from.clone().unwrap_or("The project".into());
            left.push(Left::new(
                format!("{name} from {}", place(&piece)),
                format!(
                    "{} has a different {} with this name",
                    place(first),
                    noun(kind)
                ),
            ));
        }
    }
    kept
}

pub(super) fn noun(kind: &str) -> String {
    match kind {
        "MCP" => "MCP server".into(),
        kind => kind.to_lowercase(),
    }
}

/// How a resource that the file asks for relates to the collection.
enum Now {
    New,
    /// The collection has it already.
    Same(String),
    /// An earlier version of the file brought in another one.
    Older(String),
    /// Someone changed the one that the file brought in.
    Edited,
    /// The collection has another one from elsewhere.
    Taken,
}

/// What an install would change.
pub(crate) struct Plan {
    folder: PathBuf,
    group: String,
    /// One for each resource, so that projects can share some of them.
    packs: Vec<Package>,
    /// Copies that the library has already, by kind and name.
    reused: BTreeMap<(&'static str, String), String>,
    /// Resources that get another ID, by kind and name.
    moved: BTreeMap<String, (&'static str, String)>,
    /// Resources that the file asked for before.
    gone: BTreeSet<String>,
    imports: BTreeSet<PathBuf>,
    /// Imports that stay, now from this commit.
    renewed: BTreeMap<PathBuf, String>,
    items: BTreeMap<String, String>,
    pub review: String,
    pub blocked: bool,
    pub shown: Value,
}

pub(crate) fn plan(
    home: &Path,
    state: &State,
    inv: &Inventory,
    wanted: Wanted,
    group: Option<String>,
) -> Result<Plan> {
    let Wanted {
        folder,
        name,
        harnesses,
        pieces,
        left,
        partial,
    } = wanted;
    let catalog = &state.catalog;
    ensure!(
        folder != home && folder != Path::new("/"),
        "Choose a project's folder. This is {}",
        if folder == home { "your home" } else { "/" }
    );
    let before = state.setups.get(&folder);
    let before = before.filter(|setup| catalog.groups.contains(&setup.group));
    let group = group.unwrap_or_else(|| before.map_or(name.clone(), |s| s.group.clone()));
    ensure!(
        !group.is_empty()
            && group.len() <= 180
            && group.split('/').all(|s| !s.is_empty() && s == s.trim()),
        "Choose a collection name"
    );
    let before = before.filter(|setup| setup.group == group);
    let imports = before.map(|setup| setup.imports.clone());
    let mut imports = imports.unwrap_or_default();
    imports.retain(|dir| catalog.sources.contains(dir));
    let import = |item: &Resource| imports.iter().find(|dir| item.path.starts_with(dir));
    let base = |id: &str| before.and_then(|setup| setup.items.get(id));

    let members = catalog.resolve(inv, home)?.remove(&group);
    let members = members.unwrap_or_default();
    let members = inv.items.iter().filter(|r| members.contains_key(&r.id));
    let members = members.collect::<Vec<_>>();
    let now = |item: &Resource| content(item, state).and_then(|c| digest(&c)).ok();
    let mut items = BTreeMap::new();
    let mut states = vec![];
    for piece in &pieces {
        let (kind, name) = piece.key();
        let id = label(kind, &name);
        let here = members.iter().filter(|r| r.kind == kind && r.name == name);
        let here = here.map(|r| (r, now(r))).collect::<Vec<_>>();
        let wanted = digest(&piece.package.only()?)?;
        let equal = here.iter().find(|(_, now)| now.as_ref() == Some(&wanted));
        let first = here.iter().find(|(r, _)| import(r).is_some());
        states.push(match (equal, first.or(here.first()), base(&id)) {
            (Some((item, _)), ..) => Now::Same(item.id.clone()),
            (_, Some((item, now)), Some(base)) if now.as_ref() == Some(base) => {
                Now::Older(item.id.clone())
            }
            (_, Some(_), Some(_)) => Now::Edited,
            (_, None, _) => Now::New,
            _ => Now::Taken,
        });
        match (states.last(), base(&id)) {
            (Some(Now::Taken), _) => None,
            // What they agreed on last stays the same.
            (Some(Now::Edited), Some(base)) => items.insert(id, base.clone()),
            _ => items.insert(id, wanted),
        };
    }

    // What the file had before leaves, unless someone made it their own.
    let mut gone = BTreeSet::new();
    for (id, base) in before.iter().flat_map(|setup| &setup.items) {
        if items.contains_key(id) {
            continue;
        }
        if partial {
            items.insert(id.clone(), base.clone());
            continue;
        }
        let same = members.iter().filter(|r| label(r.kind, &r.name) == *id);
        let same = same.filter(|r| now(r).as_ref() == Some(base));
        gone.extend(same.map(|r| r.id.clone()));
    }

    // Two projects can ask for the same thing, and need only one copy of it.
    let kept = |item: &Resource| state.imported.keys().any(|dir| item.path.starts_with(dir));
    let twin = |piece: &Piece| -> Result<Option<&Resource>> {
        let (kind, name) = piece.key();
        let wanted = digest(&piece.package.only()?)?;
        let mut same = inv
            .items
            .iter()
            .filter(|r| r.kind == kind && r.name == name);
        Ok(same.find(|r| kept(r) && now(r).as_ref() == Some(&wanted)))
    };
    let mut reused = BTreeMap::new();
    let mut moved = BTreeMap::new();
    let mut renewed = BTreeMap::new();
    let others = brought(state, &folder);
    let mut lasting = imports.clone();
    lasting.retain(|dir| !gone.iter().any(|id| within(id, dir)));
    let mut packs: Vec<Package> = vec![];
    let mut found = vec![];
    let mut can = vec![];
    let mut files = vec![];
    for (piece, now) in pieces.iter().zip(&states) {
        let (kind, name) = piece.key();
        let old = match now {
            Now::Same(id) | Now::Older(id) => inv.items.iter().find(|r| r.id == *id),
            _ => None,
        };
        if let (Now::Older(_), Some(old)) = (now, old) {
            moved.insert(old.id.clone(), (kind, name.clone()));
            lasting.retain(|dir| !old.path.starts_with(dir));
        }
        match now {
            Now::New | Now::Older(_) => match twin(piece)? {
                Some(twin) => {
                    reused.insert((kind, name.clone()), twin.id.clone());
                }
                None => packs.push(piece.package.clone()),
            },
            // The same files, now from another commit.
            Now::Same(_) => {
                let dir = old.and_then(import);
                let origin = piece.package.origin.as_ref();
                if let (Some(dir), Some(origin)) = (dir, origin)
                    && !others.contains(dir)
                    && catalog.origins.get(dir) != Some(origin)
                {
                    renewed.insert(dir.clone(), origin.clone());
                }
            }
            Now::Edited | Now::Taken => {}
        }
        if let (Now::Older(_), Some(old)) = (now, old) {
            let (before, after) = (content(old, state)?, piece.package.only()?);
            let paths = before.keys().chain(after.keys()).collect::<BTreeSet<_>>();
            for path in paths
                .into_iter()
                .filter(|p| before.get(*p) != after.get(*p))
            {
                let named = [&*name, &**path].join("/");
                let named = named.trim_end_matches('/').to_owned();
                files.push(difference(named, before.get(path), after.get(path)));
            }
        }
        if matches!(now, Now::New | Now::Older(_)) {
            let place = piece.from.clone().unwrap_or("./".into());
            can.extend(piece.abilities.iter().cloned().map(|mut ability| {
                if ability.file.contains('\0') {
                    ability.file = format!("{place}/{}", ability.file);
                }
                ability
            }));
        }
        let origin = piece.package.origin.as_deref();
        found.push(json!({
            "kind": kind,
            "name": name,
            "from": piece.from,
            "commit": origin.and_then(|text| text.split_once('@')).map(|(_, sha)| sha),
            "state": match now {
                Now::New => "new",
                Now::Same(_) => "same",
                Now::Older(_) => "updated",
                Now::Edited => "edited",
                Now::Taken => "taken",
            },
        }));
    }
    for pack in &packs {
        pack.check()?;
    }
    let title = |id: &String| {
        let item = inv.items.iter().find(|r| r.id == *id);
        item.map(|item| json!({"kind": item.kind, "name": item.name}))
    };
    let removed = gone.iter().filter_map(title).collect::<Vec<_>>();
    let digests = packs
        .iter()
        .map(Package::check)
        .collect::<Result<Vec<_>>>()?;
    let review = hash(serde_json::to_vec(&json!([
        "project",
        folder,
        group,
        state.version,
        digests,
        found,
        removed,
        renewed,
        reused.values().collect::<Vec<_>>(),
    ]))?);
    let groups = abilities::group(can, |file| {
        let (path, file) = file.split_once('\0').unwrap_or(("", file));
        (Some(path.into()), file.into())
    });
    let blocked = states.iter().any(|now| matches!(now, Now::Taken));
    let shown = json!({
        "folder": folder,
        "name": name,
        "group": group,
        // Whether the collection has other things in it.
        "shared": before.is_none() && !members.is_empty(),
        "exists": catalog.groups.contains(&group),
        "harnesses": harnesses,
        "items": found,
        "removed": removed,
        "left": left,
        "can": groups,
        "files": files,
        "blocked": blocked,
        "changes": !packs.is_empty() || !reused.is_empty() || !gone.is_empty() || !renewed.is_empty(),
        "review": review,
    });
    Ok(Plan {
        folder,
        group,
        packs,
        reused,
        moved,
        gone,
        imports: lasting,
        renewed,
        items,
        review,
        blocked,
        shown,
    })
}

/// Make the changes of a plan that someone looked at.
pub(crate) fn install(root: &Path, plan: Plan, state: &mut State) -> Result<()> {
    let Plan {
        folder,
        group,
        packs,
        reused,
        moved,
        gone,
        mut imports,
        renewed,
        items,
        ..
    } = plan;
    let old = state.setups.get(&folder).filter(|s| s.group == group);
    let old = old.map(|setup| setup.imports.clone()).unwrap_or_default();
    state.catalog.add_group(&group);
    let mut places = BTreeMap::new();
    for pack in &packs {
        let dir = record(root, pack, &group, state)?;
        for (kind, name) in pack.entries() {
            let id = contents::installed_id(&dir, kind, &name);
            places.insert((kind, name), id);
        }
        imports.insert(dir);
    }
    for (dir, origin) in renewed {
        if let Some(import) = state.imported.get_mut(&dir) {
            import.origin = Some(origin.clone());
        }
        state.catalog.origins.insert(dir, origin);
    }
    // Another project can ask for the same files, and keeps them.
    let others = brought(state, &folder);
    for ((kind, name), id) in reused {
        let shared = others.iter().find(|dir| within(&id, dir));
        imports.extend(shared.cloned());
        if let Some(recipe) = state.catalog.recipes.get_mut(&group) {
            recipe.omit.remove(&id);
        }
        let meta = state.catalog.labels.entry(id.clone()).or_default();
        meta.groups.insert(group.clone());
        places.insert((kind, name), id);
    }
    // Only what this file brought in is replaced for other collections too.
    let shared = |id: &str| {
        others.iter().any(|dir| within(id, dir)) || !old.iter().any(|dir| within(id, dir))
    };
    let mut ids = Ids::new();
    let mut groups = vec![];
    for (id, key) in moved {
        let Some(new) = places.get(&key).filter(|new| **new != id) else {
            continue;
        };
        if shared(&id) {
            leave(&mut state.catalog, &id, &group);
        } else {
            let meta = state.catalog.labels.get(new).cloned();
            groups.push((new.clone(), meta.unwrap_or_default().groups));
            ids.insert(id, new.clone());
        }
    }
    imports::follow(state, &ids);
    // The new copy can be in other collections already.
    for (id, groups) in groups {
        let meta = state.catalog.labels.entry(id).or_default();
        meta.groups.extend(groups);
    }
    for id in gone {
        leave(&mut state.catalog, &id, &group);
    }
    for dir in old.difference(&imports) {
        let used = |(id, meta): (&String, &crate::catalog::Labels)| {
            within(id, dir) && !meta.groups.is_empty()
        };
        if others.contains(dir) || state.catalog.labels.iter().any(used) {
            continue;
        }
        state.catalog.sources.remove(dir);
        state.catalog.origins.remove(dir);
        state.catalog.labels.retain(|id, _| !within(id, dir));
    }
    state.catalog.projects.insert(folder.clone());
    let setup = Setup {
        group,
        imports,
        items,
    };
    state.setups.insert(folder, setup);
    Ok(())
}

/// The imports that the files of other projects brought in.
fn brought(state: &State, folder: &Path) -> BTreeSet<PathBuf> {
    let others = state.setups.iter().filter(|(path, _)| **path != folder);
    let others = others.flat_map(|(_, setup)| setup.imports.iter().cloned());
    others.collect()
}

/// Whether a resource is in an import, by its ID.
fn within(id: &str, dir: &Path) -> bool {
    let path = ["native:", "mcp:", "hook:"]
        .iter()
        .find_map(|kind| id.strip_prefix(kind))
        .unwrap_or(id);
    Path::new(path).starts_with(dir)
}

fn leave(catalog: &mut Catalog, id: &str, group: &str) {
    if let Some(meta) = catalog.labels.get_mut(id) {
        meta.groups.remove(group);
    }
}

/// Projects with a file to set up from, and the collection each one is in.
pub(crate) fn known<'a>(state: &'a State, others: impl Iterator<Item = &'a PathBuf>) -> Vec<Value> {
    let all = state.catalog.projects.iter().chain(others);
    all.filter(|path| path.join(MANIFEST).is_file())
        .map(|path| json!({"path": path, "group": state.setups.get(path).map(|s| &s.group)}))
        .collect()
}
