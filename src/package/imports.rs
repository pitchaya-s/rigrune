//! Track installed revisions and preserve local catalog metadata on update.
use super::{Package, discovery::FILE_LIMIT, visit_files};
use crate::{
    deploy::files::{MAX_BYTES, MAX_FILES},
    deploy::{self, difference::Difference},
    inventory::{read_text, read_up_to},
    native::instructions::KIND,
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

#[derive(Serialize, Deserialize, Clone)]
pub struct Imported {
    pub fingerprint: String,
    pub group: String,
    pub paths: BTreeSet<String>,
    pub origin: Option<String>,
}

pub(super) fn manifest(dir: &Path) -> Result<BTreeMap<String, String>> {
    ensure!(dir.canonicalize()? == dir, "Linked library path");
    let mut hashes = BTreeMap::new();
    let mut remaining = MAX_BYTES;
    for e in fs::read_dir(dir)? {
        let e = e?;
        let path = e.path();
        let name = e.file_name().into_string().ok().context("Invalid name")?;
        if e.file_type()?.is_dir() {
            let mut count = 0;
            visit_files(&path, Path::new(""), &mut |key, file| {
                count += 1;
                ensure!(count <= MAX_FILES, "Too many imported files");
                let bytes = read_up_to(file, FILE_LIMIT)?;
                remaining = remaining
                    .checked_sub(bytes.len())
                    .context("Import exceeds 256 MB")?;
                hashes.insert(format!("{name}/{key}"), deploy::hash(bytes));
                Ok(())
            })?;
        } else {
            ensure!(
                e.file_type()?.is_file() && name == ".mcp.json",
                "Unexpected file in imported collection"
            );
            hashes.insert(name, deploy::hash(read_text(&path)?));
        }
    }
    Ok(hashes)
}

/// Whether nobody edited the files of an import.
pub(crate) fn unchanged(imported: &Imported, dir: &Path) -> bool {
    fingerprint(dir).is_ok_and(|now| now == imported.fingerprint)
}

/// The files of an import became what they are at another commit.
pub(crate) fn follows(
    state: &mut crate::State,
    dir: &Path,
    origin: &str,
    paths: &BTreeSet<String>,
) -> Result<()> {
    let fingerprint = fingerprint(dir)?;
    if let Some(imported) = state.imported.get_mut(dir) {
        imported.fingerprint = fingerprint;
        imported.origin = Some(origin.into());
        imported.paths = paths.clone();
        state.catalog.origins.insert(dir.into(), origin.into());
    }
    Ok(())
}

/// Where a resource is in the repository that its import came from.
pub(crate) fn place<'a>(
    paths: &'a BTreeSet<String>,
    repo: &str,
    kind: &str,
    name: &str,
) -> Option<&'a str> {
    let named = |path: &&String| path.rsplit('/').next() == Some(name);
    // Some have the name of a folder above them.
    let called = |path: &&String| super::discovery::called(kind, path, repo) == name;
    let found = paths.iter().find(named);
    let found = found.or_else(|| paths.iter().find(called));
    let found = found.or_else(|| paths.get(".").filter(|_| kind == "Skill"));
    found.map(String::as_str)
}

/// What the files of an import are like. It differs once someone edits them.
pub(super) fn fingerprint(dir: &Path) -> Result<String> {
    Ok(deploy::hash(serde_json::to_vec(&manifest(dir)?)?))
}

pub fn record(
    root: &Path,
    pack: &Package,
    group: &str,
    state: &mut crate::State,
) -> Result<std::path::PathBuf> {
    let dir = pack.install(root, &mut state.catalog, group)?;
    let fingerprint = fingerprint(&dir)?;
    state.imported.insert(
        dir.clone(),
        Imported {
            fingerprint,
            group: group.into(),
            paths: pack.paths.clone(),
            origin: pack.origin.clone(),
        },
    );
    Ok(dir)
}

/// What `pack` would change in the files installed at `source`.
pub fn differences(source: &Path, pack: &Package) -> Result<Vec<Difference>> {
    let (old, new) = (manifest(source)?, pack.files()?);
    let changed = old
        .keys()
        .chain(new.keys().filter(|path| !old.contains_key(*path)))
        .filter(|path| new.get(*path).map(deploy::hash).as_ref() != old.get(*path));
    let text = |bytes: &[u8]| {
        String::from_utf8(bytes.to_vec())
            .ok()
            .filter(|text| !text.contains('\0'))
    };
    Ok(changed
        .map(|path| {
            let before = old
                .contains_key(path)
                .then(|| read_text(&source.join(path)).ok());
            let after = new.get(path).map(|bytes| text(bytes));
            match (before, after) {
                (Some(None), _) | (_, Some(None)) => Difference::unreadable(path.clone()),
                (before, after) => Difference::new(path.clone(), before.flatten(), after.flatten()),
            }
        })
        .collect())
}

pub fn update(root: &Path, source: &Path, pack: Package, state: &mut crate::State) -> Result<()> {
    let previous = state
        .imported
        .get(source)
        .context("Unknown import")?
        .clone();
    ensure!(
        state.catalog.sources.contains(source),
        "Source is no longer registered"
    );
    ensure!(
        previous.fingerprint == fingerprint(source)?,
        "Local edits detected. Save this revision as a separate collection."
    );
    let inv = crate::inventory::scan_source(source)?;
    let entries = inv
        .items
        .iter()
        .filter(|i| i.path.starts_with(source))
        .collect::<Vec<_>>();
    ensure!(
        entries.len()
            == pack.skills.len()
                + pack.servers.len()
                + pack.agents.len()
                + pack.commands.len()
                + pack.instructions.len()
                + pack.hooks.len(),
        "Resources changed. Save as a separate collection."
    );
    for r in &entries {
        ensure!(
            match r.kind {
                "MCP" => pack.servers.contains_key(&r.name),
                "Agent" => pack.agents.contains_key(&r.name),
                "Command" => pack.commands.contains_key(&r.name),
                KIND => pack.instructions.contains_key(&r.name),
                "Hook" => pack.hooks.contains_key(&format!("{}.json", r.name)),
                _ => pack.skills.contains_key(&r.name),
            },
            "Resource names changed. Save separately."
        );
    }
    let collection = entries
        .iter()
        .filter_map(|r| state.catalog.labels.get(&r.id))
        .flat_map(|m| m.groups.iter())
        .next()
        .cloned()
        .unwrap_or_default();
    let destination = root.join("bundles").join(pack.check()?);
    ensure!(
        destination == source || !state.catalog.sources.contains(&destination),
        "This revision is already in the library. Organize the existing copy instead."
    );
    let dest = record(root, &pack, &collection, state)?;
    if dest == source {
        return Ok(());
    }
    let mut moved = deploy::Ids::new();
    for item in entries {
        let id = item.id.replacen(
            source.to_str().context("Invalid name")?,
            dest.to_str().context("Invalid name")?,
            1,
        );
        moved.insert(item.id.clone(), id);
    }
    follow(state, &moved);
    state.catalog.sources.remove(source);
    state.catalog.origins.remove(source);
    for setup in state.setups.values_mut() {
        if setup.imports.remove(source) {
            setup.imports.insert(dest.clone());
        }
    }
    Ok(())
}

/// Give resources that replace others their labels, deployments and History.
pub(super) fn follow(state: &mut crate::State, moved: &deploy::Ids) {
    for (old, new) in moved {
        for recipe in state.catalog.recipes.values_mut() {
            if recipe.omit.remove(old) {
                recipe.omit.insert(new.clone());
            }
        }
        if let Some(meta) = state.catalog.labels.remove(old) {
            let target = state.catalog.labels.entry(new.clone()).or_default();
            target.tags.extend(meta.tags);
            target.groups = meta.groups;
            target.favorite |= meta.favorite;
            target.icon = target.icon.take().or(meta.icon);
            target.icon_color = target.icon_color.take().or(meta.icon_color);
        }
    }
    // Deployments stay as they are on disk. The next scan marks them for an
    // update, which goes through a review like any other.
    state.rekey(moved);
}
