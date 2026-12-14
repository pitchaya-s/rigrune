//! Track installed revisions and preserve local catalog metadata on update.
use super::{Files, Package, collect};
use crate::{deploy, inventory::read_text};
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
    let mut remaining = 8_000_000;
    for e in fs::read_dir(dir)? {
        let e = e?;
        let path = e.path();
        let name = e.file_name().into_string().ok().context("Invalid name")?;
        if e.file_type()?.is_dir() {
            let mut files = Files::new();
            collect(&path, Path::new(""), &mut files, &mut remaining)?;
            for (key, value) in files {
                hashes.insert(format!("{name}/{key}"), deploy::hash(value));
            }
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

pub fn record(
    root: &Path,
    pack: &Package,
    group: &str,
    state: &mut crate::State,
) -> Result<std::path::PathBuf> {
    let dir = root.join("bundles").join(pack.check()?);
    pack.install(root, &mut state.catalog, group)?;
    let fingerprint = deploy::hash(serde_json::to_vec(&manifest(&dir)?)?);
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
        previous.fingerprint == deploy::hash(serde_json::to_vec(&manifest(source)?)?),
        "Local edits detected. Save this revision as a separate collection."
    );
    let inv = crate::inventory::scan_source(source)?;
    let entries = inv
        .items
        .iter()
        .filter(|i| i.path.starts_with(source))
        .collect::<Vec<_>>();
    ensure!(
        entries.len() == pack.skills.len() + pack.servers.len(),
        "Resources changed. Save as a separate collection."
    );
    for r in &entries {
        ensure!(
            !state
                .assignments
                .iter()
                .flat_map(|a| a.claims.values())
                .any(|ids| ids.contains(&r.id)),
            "Disable assignments using this source before replacing it."
        );
        ensure!(
            if r.kind == "MCP" {
                pack.servers.contains_key(&r.name)
            } else {
                pack.skills.contains_key(&r.name)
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
        .unwrap_or(previous.group);
    let destination = root.join("bundles").join(pack.check()?);
    ensure!(
        destination == source || !state.catalog.sources.contains(&destination),
        "This revision is already in the library. Organize the existing copy instead."
    );
    let dest = record(root, &pack, &collection, state)?;
    if dest == source {
        return Ok(());
    }
    for item in entries {
        let id = item.id.replacen(
            source.to_str().context("Invalid name")?,
            dest.to_str().context("Invalid name")?,
            1,
        );
        for recipe in state.catalog.recipes.values_mut() {
            if recipe.omit.remove(&item.id) {
                recipe.omit.insert(id.clone());
            }
        }
        if let Some(meta) = state.catalog.labels.remove(&item.id) {
            let target = state.catalog.labels.entry(id).or_default();
            target.tags.extend(meta.tags);
            target.groups = meta.groups;
            target.favorite |= meta.favorite;
            target.icon = target.icon.take().or(meta.icon);
            target.icon_color = target.icon_color.take().or(meta.icon_color);
        }
    }
    state.catalog.sources.remove(source);
    state.catalog.origins.remove(source);
    Ok(())
}
