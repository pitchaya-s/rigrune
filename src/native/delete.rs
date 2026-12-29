//! Delete only scanned resources. Stage one reversible operation per physical path.
use crate::{
    State,
    deploy::{self, Operation, Owned, Plan, hash},
    inventory::{Inventory, Resource, links, parse_text, read_settings},
};
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub fn plan(inv: &Inventory, state: &State, ids: &BTreeSet<String>) -> Result<Plan> {
    ensure!(!ids.is_empty(), "Select resources to delete");
    let mut files = BTreeMap::new();
    let mut aliases = BTreeMap::new();
    let mut changes = vec![];
    // Undo in History brings back the shared config with the entry.
    let mut sharing = state.sharing.clone();
    for id in ids {
        let item = inv
            .items
            .iter()
            .find(|r| &r.id == id)
            .context("Resource unavailable. Refresh before deleting.")?;
        let path = &item.path;
        let own = sharing.remove(id);
        ensure!(
            own.is_none_or(|s| s
                .members
                .keys()
                .all(|member| member == id && !s.standalone(id)))
                && !sharing.values().any(|s| s.members.contains_key(id)),
            "Unlink {} or switch it to Dedicated before deleting it.",
            item.name
        );
        let users = state
            .assignments
            .iter()
            .filter(|a| a.claims.values().any(|c| c.contains(id)))
            .map(|a| format!("{} ({})", a.target.group, a.target.harness))
            .collect::<BTreeSet<_>>();
        ensure!(
            users.is_empty(),
            "{} is deployed. Remove {} from Deploy & sync before deleting it.",
            item.name,
            users.into_iter().collect::<Vec<_>>().join(", ")
        );
        // They would lead nowhere. In a linked folder it's the same file, by
        // another path.
        for link in item.links.iter().filter(|link| link.is_symlink()) {
            ensure!(
                !state.owned.contains_key(link),
                "RigRune deployed the link {}. Remove its deployment before deleting {}.",
                link.display(),
                item.name
            );
            aliases.insert(link, std::fs::read_link(link)?);
        }
        // An entry can go from the file a link leads to.
        let entry = item.kind == "MCP" || (item.hook.is_some() && item.scope != "Source");
        ensure!(
            path.canonicalize()? == *path || entry && inv.linked.contains_key(path),
            "{} is a link. Delete the file it leads to instead.",
            path.display()
        );
        files.entry(path).or_insert_with(Vec::new).push(item);
        changes.push(format!("{} · {}", item.name, path.display()));
    }
    let mut operations = vec![];
    let mut fingerprints = vec![];
    for (link, to) in aliases {
        changes.push(format!("Remove link · {}", link.display()));
        fingerprints.push((link.clone(), to.to_string_lossy().into_owned()));
        operations.push(Operation::Unlink(link.clone(), to));
    }
    for (path, items) in files {
        let first = items[0];
        let mut after = state.owned.get(path).cloned();
        let scoped = items
            .iter()
            .all(|item| item.kind == "MCP" || (item.hook.is_some() && item.scope != "Source"));
        if scoped && matches!(after, Some(Owned::Native { .. })) {
            crate::mcp::writable(&links::resolve(path)?)?;
            let text = read_settings(path)?;
            fingerprints.push((path.clone(), hash(&text)));
            let h = inv.settings.get(path).copied();
            let h = h.unwrap_or_else(|| super::owner(first));
            let receipt = &state.owned[path];
            operations.push(crate::mcp::remove_native(path, &text, h, receipt, &items)?);
            continue;
        }
        if after.is_some()
            && !(scoped && matches!(after, Some(Owned::Hooks { .. } | Owned::Patch { .. })))
        {
            let groups = state
                .assignments
                .iter()
                .filter(|a| a.claims.contains_key(path))
                .map(|a| format!("{} ({})", a.target.group, a.target.harness))
                .collect::<Vec<_>>();
            ensure!(
                !groups.is_empty(),
                "{} is managed by RigRune. Remove its managed entries before deleting it.",
                path.display()
            );
            anyhow::bail!(
                "{} contains deployed entries. Remove {} from Deploy & sync before deleting the file.",
                path.display(),
                groups.join(", ")
            );
        }
        if first.kind == "Skill" && !state.catalog.sources.contains(path) {
            ensure!(
                items.len() == 1 && separate(inv, state, path),
                "This folder contains other resources or registered locations"
            );
            let digest = deploy::copy_digest(path, true)?;
            fingerprints.push((path.clone(), digest.clone()));
            operations.push(Operation::ArchiveSkill(path.clone(), digest));
            continue;
        }
        // A registered source folder may also be a repository. Keep the folder.
        let live = if first.kind == "Skill" {
            path.join("SKILL.md")
        } else {
            path.clone()
        };
        let text = read_settings(&live)?;
        let expected = hash(&text);
        let body = if scoped {
            crate::mcp::writable(&links::resolve(&live)?)?;
            Some(match &mut after {
                Some(receipt) => crate::mcp::edit_unmanaged(
                    &live,
                    super::owner(first),
                    receipt,
                    &text,
                    |base| remove_entries(base, &items),
                )?,
                None => remove_entries(&text, &items)?,
            })
        } else {
            ensure!(
                items.len() == 1
                    && !super::private(&live)
                    && !inv
                        .items
                        .iter()
                        .any(|r| r.path == *path && r.id != first.id),
                "Cannot delete a shared file"
            );
            None
        };
        fingerprints.push((live.clone(), expected.clone()));
        operations.push(Operation::Write {
            path: live,
            expected: Some(expected),
            body,
            after,
        });
    }
    Ok(Plan {
        review: hash(serde_json::to_vec(&(
            "delete",
            state.version,
            ids,
            fingerprints,
        ))?),
        changes,
        operations,
        deleted: ids.clone(),
        sharing: (sharing.len() < state.sharing.len()).then_some(sharing),
        next: state.assignments.clone(),
        ..Default::default()
    })
}

/// Whether nothing else RigRune knows is inside this skill's folder.
pub(crate) fn separate(inv: &Inventory, state: &State, path: &Path) -> bool {
    let catalog = &state.catalog;
    let known = (state.owned.keys())
        .chain(&catalog.projects)
        .chain(&catalog.sources)
        .chain(catalog.roots.values());
    let items = inv.items.iter().map(|item| &item.path);
    !known
        .chain(items.filter(|p| *p != path))
        .any(|p| p.starts_with(path))
}

#[derive(Clone, PartialOrd, Ord, PartialEq, Eq)]
enum Part {
    Key(String),
    Index(usize),
}
use Part::{Index, Key};

fn targets(item: &Resource, doc: &Value) -> Result<Vec<Vec<Part>>> {
    if item.kind == "MCP" {
        let mut matches = super::entry::TABLES.iter().filter_map(|table| {
            let parent = table.iter().try_fold(doc, |v, k| v.get(k))?;
            let value = parent.get(&item.name)?;
            let mut read = value.clone();
            if item.readers.first() == Some(&crate::native::LIBRARY_READER) {
                crate::inventory::plugin_paths(&mut read, &item.path);
            }
            if Some(&read) != item.server.as_ref()
                || (*table == ["mcp"] && crate::inventory::container(&item.name, value))
            {
                return None;
            }
            Some(
                table
                    .iter()
                    .map(|k| Key(k.to_string()))
                    .chain([Key(item.name.clone())])
                    .collect(),
            )
        });
        let path = matches.next().context("Server changed")?;
        ensure!(matches.next().is_none(), "Ambiguous MCP entry");
        return Ok(vec![path]);
    }
    let hook = item.hook.as_ref().context("Missing hook")?;
    let selected = |handler: &Value| {
        if handler.get("type").is_some_and(|t| t != "command") {
            return false;
        }
        let Some(cmd) = ["command", "bash"]
            .iter()
            .find_map(|k| handler.get(k)?.as_str())
        else {
            return false;
        };
        let cmd = cmd.trim();
        let inner = crate::hooks::unwrap(cmd);
        let command = inner.as_ref().map_or(cmd, |(_, v)| v.as_str());
        hook.bindings.iter().any(|b| b.command == command)
    };
    let mut paths = vec![];
    let mut count = 0;
    let mut events = |key: &str, map: &Value| {
        for (event, list) in map.as_object().into_iter().flatten() {
            for (i, group) in list.as_array().into_iter().flatten().enumerate() {
                let path = vec![Key(key.into()), Key(event.clone()), Index(i)];
                if let Some(list) = group["hooks"].as_array() {
                    let indexes = list
                        .iter()
                        .enumerate()
                        .filter_map(|(j, h)| selected(h).then_some(j))
                        .collect::<Vec<_>>();
                    count += indexes.len();
                    if !list.is_empty() && indexes.len() == list.len() {
                        paths.push(path);
                    } else {
                        for j in indexes {
                            let mut p = path.clone();
                            p.extend([Key("hooks".into()), Index(j)]);
                            paths.push(p);
                        }
                    }
                } else if selected(group) {
                    count += 1;
                    paths.push(path);
                }
            }
        }
    };
    match super::owner(item) {
        "Antigravity" => {
            for (k, v) in doc.as_object().into_iter().flatten() {
                if v["enabled"] != false && crate::hooks::clean_name(k) == item.name {
                    events(k, v);
                }
            }
        }
        "Kiro" => {
            for (i, v) in doc["hooks"].as_array().into_iter().flatten().enumerate() {
                if v["enabled"] != false && v["trigger"].is_string() && selected(&v["action"]) {
                    paths.push(vec![Key("hooks".into()), Index(i)]);
                    count += 1;
                }
            }
        }
        _ => events("hooks", &doc["hooks"]),
    }
    ensure!(
        count > 0 && count == hook.bindings.len(),
        "Cannot safely identify all bindings for {}",
        item.name
    );
    Ok(paths)
}

pub(crate) fn remove_entries(text: &str, items: &[&Resource]) -> Result<String> {
    let file = &items[0].path;
    let doc = parse_text(file, text)?;
    let mut paths = BTreeSet::new();
    for item in items {
        for path in targets(item, &doc)? {
            ensure!(paths.insert(path), "Overlapping entries");
        }
    }
    remove_paths(file, text, &paths)
}

/// Remove properties by their keys from the top of the file.
pub(crate) fn remove_keys(file: &Path, text: &str, keys: &[Vec<&str>]) -> Result<String> {
    let paths = keys
        .iter()
        .map(|path| path.iter().map(|k| Key(k.to_string())).collect())
        .collect();
    remove_paths(file, text, &paths)
}

fn remove_paths(file: &Path, text: &str, paths: &BTreeSet<Vec<Part>>) -> Result<String> {
    // Remove later array indices first. Preserve comments and unrelated settings.
    let result = if file.extension().is_some_and(|e| e == "toml") {
        let mut root = text
            .parse::<toml_edit::DocumentMut>()
            .ok()
            .context("Invalid TOML")?;
        for path in paths.iter().rev() {
            let (last, parents) = path.split_last().context("Empty path")?;
            let node = parents
                .iter()
                .try_fold(root.as_item_mut(), |node, key| match key {
                    Key(k) => node.get_mut(k.as_str()),
                    Index(i) => node.get_mut(*i),
                })
                .context("Missing TOML entry")?;
            match last {
                Key(k) => {
                    node.as_table_like_mut()
                        .and_then(|obj| obj.remove(k))
                        .context("Missing server")?;
                }
                Index(i) => {
                    if let Some(list) = node.as_array_of_tables_mut() {
                        list.remove(*i);
                    } else {
                        node.as_array_mut().context("Missing hooks")?.remove(*i);
                    }
                }
            }
        }
        root.to_string()
    } else {
        let root = crate::jsonc::root(text).ok().context("Invalid JSON")?;
        for path in paths.iter().rev() {
            let (last, parents) = path.split_last().context("Empty path")?;
            let node = parents
                .iter()
                .try_fold(
                    root.value().context("Missing config")?,
                    |node, key| match key {
                        Key(k) => node.as_object()?.get(k)?.value(),
                        Index(i) => node.as_array()?.elements().get(*i).cloned(),
                    },
                )
                .context("Missing config entry")?;
            match last {
                Key(k) => node
                    .as_object()
                    .and_then(|o| o.get(k))
                    .context("Missing server")?
                    .remove(),
                Index(i) => node
                    .as_array()
                    .and_then(|a| a.elements().get(*i).cloned())
                    .context("Missing hook")?
                    .remove(),
            }
        }
        root.to_string()
    };
    parse_text(file, &result)?;
    Ok(result)
}
