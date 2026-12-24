//! This computer's side of a sync: what its collections hold in the form a
//! repository keeps, and the changes that arrive from there.
use super::{
    git,
    notes::{self, Notes},
    setup::{Collection, Key, Setup, checked, key, parts},
};
use crate::{
    State,
    deploy::{Ids, Operation, Plan, hash, recovery},
    inventory::{Inventory, Resource, read_bytes},
    native::{LIBRARY_READER, entry, managed},
    package::{
        self, Package,
        contents::{Contents, KINDS, contents, installed_id},
    },
};
use anyhow::{Context, Result};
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
        Some("native") => &["Agent", "Command"],
        _ => &["Skill"],
    };
    let mut keys = kinds.iter().map(|kind| key(kind, name));
    keys.find(|key| base.resources.contains_key(key))
}

/// The first secret in a resource, in words.
fn secret(files: &Contents) -> Option<String> {
    files.iter().find_map(|(path, bytes)| {
        let text = std::str::from_utf8(bytes).ok()?;
        let (line, what) = crate::secrets::take_out(text).1.into_iter().next()?;
        let article = match what {
            _ if what.starts_with("a ") => "",
            _ if what.starts_with(['A', 'a', 'n', 'x']) => "an ",
            _ => "a ",
        };
        let what = format!("{article}{what}");
        Some(if path.is_empty() {
            format!("It has {what} in it")
        } else {
            format!("{path} has {what} on line {line}")
        })
    })
}

/// Whether two sets of names cover `name`: itself, or a collection above it.
pub(super) fn covers(names: &BTreeSet<String>, name: &str) -> bool {
    names
        .iter()
        .any(|n| name == n || name.starts_with(&format!("{n}/")))
}

impl Here {
    /// Read the collections in `names`. `known` has what the repository holds
    /// already, and is not checked for secrets again.
    #[allow(clippy::too_many_arguments)]
    pub fn read(
        home: &Path,
        state: &State,
        inv: &Inventory,
        names: &BTreeSet<String>,
        notes: &Notes,
        base: &Setup,
        known: [&Setup; 2],
        hide_secrets: bool,
    ) -> Result<Self> {
        let mut here = Self::default();
        let items = inv.items.iter().map(|i| (i.id.as_str(), i));
        let items = items.collect::<BTreeMap<_, _>>();
        let catalog = &state.catalog;
        let mut found = BTreeMap::<Key, Vec<(String, Result<Contents, String>)>>::new();
        for (name, members) in catalog.resolve(inv, home)? {
            if !names.contains(&name) {
                continue;
            }
            let own = |reasons: &BTreeSet<String>| {
                // Collections inside this one sync on their own.
                let inside = format!("Included · {name}/");
                reasons.iter().any(|reason| !reason.starts_with(&inside))
            };
            let mut keys = BTreeSet::new();
            let mut owners = BTreeMap::<Key, BTreeSet<String>>::new();
            for (id, _) in members.iter().filter(|(_, reasons)| own(reasons)) {
                let key = match items.get(id.as_str()) {
                    Some(item) => {
                        let key = key(item.kind, &item.name);
                        let owner = owners.entry(key.clone()).or_default();
                        if item.scope == "Home" {
                            owner.insert(crate::native::owner(item).into());
                        }
                        let copies = found.entry(key.clone()).or_default();
                        if !copies.iter().any(|(other, _)| other == id) {
                            copies.push((id.clone(), portable(&key, item, state)));
                        }
                        key
                    }
                    None => {
                        let Some(key) = lost(id, base) else { continue };
                        let reason = "Its files aren't on this computer any more".to_owned();
                        found
                            .entry(key.clone())
                            .or_default()
                            .push((id.clone(), Err(reason)));
                        key
                    }
                };
                keys.insert(key);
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
            if keys.is_empty()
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
                    resources: keys,
                    harnesses: BTreeSet::new(),
                },
            );
        }
        for (project, folders) in &notes.folders {
            for folder in folders {
                for (file, contents) in folder.units() {
                    let at = folder.at(&file);
                    let fits = crate::mcp::own_file(&at).map_err(|error| error.to_string());
                    let copies = found.entry(key(notes::KIND, &format!("{project}/{file}")));
                    let id = at.to_string_lossy().into_owned();
                    copies.or_default().push((id, fits.map(|()| contents)));
                }
            }
        }
        for (key, copies) in found {
            let ids = copies.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>();
            let mut versions = copies.iter().filter_map(|(_, c)| c.as_ref().ok());
            let reason = match versions.next() {
                None => copies.into_iter().find_map(|(_, c)| c.err()),
                Some(first) if versions.any(|other| other != first) => Some(
                    match parts(&key).0 {
                        notes::KIND => "This project is here twice, with different versions of it",
                        _ => "Two different versions of it are in your collections. Keep one of them there",
                    }
                    .into(),
                ),
                Some(first) => {
                    let sent = known.iter().any(|s| s.resources.get(&key) == Some(first));
                    match secret(first).filter(|_| hide_secrets && !sent) {
                        Some(found) => Some(format!("{found}. Take it out to send this")),
                        None => {
                            here.setup.resources.insert(key.clone(), first.clone());
                            None
                        }
                    }
                }
            };
            if let Some(reason) = reason {
                match base.resources.get(&key) {
                    Some(old) => {
                        here.setup.resources.insert(key.clone(), old.clone());
                    }
                    None => {
                        for collection in here.setup.collections.values_mut() {
                            collection.resources.remove(&key);
                        }
                    }
                }
                here.held.insert(key.clone(), reason);
            }
            if here.setup.resources.contains_key(&key) {
                let labels = ids.iter().filter_map(|id| catalog.labels.get(id));
                let tags = labels.flat_map(|l| l.tags.clone()).collect::<BTreeSet<_>>();
                if !tags.is_empty() {
                    here.setup.tags.insert(key.clone(), tags);
                }
            }
            here.ids.insert(key, ids);
        }
        Ok(here)
    }
}

/// A resource as a repository keeps it, or why it has to stay here.
fn portable(key: &Key, item: &Resource, state: &State) -> Result<Contents, String> {
    if !KINDS.contains(&item.kind) {
        return Err(format!("{} files stay on each computer", item.kind));
    }
    contents(item, &state.catalog)
        .and_then(|files| checked(key, files))
        .map_err(|error| {
            let reason = error.root_cause().to_string();
            let known = format!("Cannot share {}. ", item.name);
            reason.strip_prefix(&known).unwrap_or(&reason).to_owned()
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
    fn replace(&mut self, item: &Resource, state: &State, new: &Contents) -> Result<bool> {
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
            let value: Value = serde_json::from_slice(&new[""])?;
            let entry = serde_json::to_string_pretty(&json!({ item.name.clone(): value }))?;
            let Ok(text) = entry::splice(item, std::str::from_utf8(&now)?, &entry) else {
                return Ok(false);
            };
            return Ok(self.put(item.path.clone(), Some(text.into_bytes())).is_ok());
        }
        if item.kind == "Hook" && !library {
            return Ok(false);
        }
        let old = contents(item, &state.catalog)?;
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
        // All of its files, or none of them.
        if changed
            .iter()
            .any(|path| old.contains_key(*path) && crate::mcp::own_file(&place(path)).is_err())
        {
            return Ok(false);
        }
        for path in changed {
            self.put(place(path), new.get(path).cloned())?;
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
                crate::mcp::own_file(&path)?;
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
    root: &Path,
    state: &mut State,
    fresh: &[(&Key, &Contents)],
    origin: &str,
) -> Result<BTreeMap<Key, String>> {
    const BYTES: usize = 4_000_000;
    let mut ids = BTreeMap::new();
    let mut rest = fresh;
    while !rest.is_empty() {
        let mut pack = Package::empty();
        pack.origin = Some(origin.chars().take(399).collect());
        let (mut size, mut count) = (0, 0);
        for (key, files) in rest {
            let more = files.values().map(Vec::len).sum::<usize>();
            if count == 200 || count > 0 && size + more > BYTES {
                break;
            }
            let (kind, name) = parts(key);
            pack.add(kind, name, files)?;
            size += more;
            count += 1;
        }
        // The same revision may be here with edits. This is another copy.
        if root.join("bundles").join(pack.check()?).exists() {
            let copy = BTreeSet::from([state.version.to_string()]);
            pack.tags.insert("copy".into(), copy);
        }
        let dest = package::record(root, &pack, "", state)?;
        for (key, _) in &rest[..count] {
            let (kind, name) = parts(key);
            ids.insert((*key).clone(), installed_id(&dest, kind, name));
        }
        rest = &rest[count..];
    }
    Ok(ids)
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
}

/// Make this computer hold `next`. `indexes` has the ones in the repository.
pub(super) fn update(
    root: &Path,
    state: &mut State,
    inv: &Inventory,
    here: &Here,
    next: &Setup,
    (notes, indexes): (&Notes, &BTreeMap<String, String>),
    (url, commit): (&str, &str),
) -> Result<Updated> {
    let mut edits = Edits::default();
    let mut ids = here.ids.clone();
    // Contents first. What can't change in place gets a new copy.
    let mut fresh = vec![];
    let mut moving = BTreeMap::<&Key, Vec<String>>::new();
    notes.update(&here.setup, next, &here.held, indexes, &mut edits)?;
    let rest = next.resources.iter();
    for (key, wanted) in rest.filter(|(key, _)| parts(key).0 != notes::KIND) {
        if here.held.contains_key(key) || here.setup.resources.get(key) == Some(wanted) {
            continue;
        }
        let (kind, name) = parts(key);
        let find = |id: &String| inv.items.iter().find(|item| &item.id == id);
        let copies = ids.get(key).cloned().unwrap_or_default();
        if copies.is_empty() {
            let same = inv.items.iter().find(|item| {
                item.kind == kind
                    && item.name == name
                    && item.scope != "Managed"
                    && portable(key, item, state).as_ref() == Ok(wanted)
            });
            match same {
                Some(item) => _ = ids.insert(key.clone(), vec![item.id.clone()]),
                None => fresh.push((key, wanted)),
            }
            continue;
        }
        let mut stuck = vec![];
        for id in &copies {
            let item = find(id).context("A resource disappeared. Sync again")?;
            if !edits.replace(item, state, wanted)? {
                stuck.push(id.clone());
            }
        }
        if !stuck.is_empty() {
            ids.get_mut(key).unwrap().retain(|id| !stuck.contains(id));
            moving.insert(key, stuck);
            fresh.push((key, wanted));
        }
    }
    let origin = format!("{}@{commit}", git::shown(url).replace('@', "-"));
    let installed = install(root, state, &fresh, &origin)?;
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
