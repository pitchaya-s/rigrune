//! Find what a deployment holds whose source has moved on. The planner uses
//! the same checks, so a destination marked for an update always has one.
use super::{Owned, Target, copy_digest, hash};
use crate::{
    inventory::{Inventory, Resource, links, read_text},
    mcp::shared::Registry,
    native::translate,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub(crate) struct Sources<'a> {
    inventory: &'a Inventory,
    sharing: &'a Registry,
    /// Collections can share a skill, and reading a large one takes a while.
    digests: BTreeMap<&'a str, Option<String>>,
}

impl<'a> Sources<'a> {
    pub fn new(inventory: &'a Inventory, sharing: &'a Registry) -> Self {
        Self {
            inventory,
            sharing,
            digests: BTreeMap::new(),
        }
    }

    /// Resources claimed at `path` that no longer match what was written
    /// there. One whose source is gone has nothing to update from.
    pub fn outdated(
        &mut self,
        path: &Path,
        target: &Target,
        receipt: &Owned,
        ids: &BTreeSet<String>,
    ) -> Vec<String> {
        let harness = target.harness.as_str();
        // One that the harness doesn't load becomes a copy.
        let unread = |item: &Resource| {
            let project = target.project.as_ref();
            let leaves = project.is_some_and(|base| !item.path.starts_with(base));
            links::unread(harness, item.kind, project.is_some(), leaves).is_some()
        };
        let written =
            |item: &'a Resource, digests: &mut BTreeMap<&'a str, Option<String>>| match receipt {
                Owned::Link(_) => {
                    unread(item) || path.canonicalize().is_ok_and(|real| real != item.path)
                }
                Owned::Copy { digest, skill } => digests
                    .entry(&item.id)
                    .or_insert_with(|| copy_digest(&item.path, *skill).ok())
                    .as_ref()
                    .is_some_and(|current| current != digest),
                Owned::Document(digest) => {
                    translated(item, harness).is_some_and(|body| hash(body) != *digest)
                }
                _ => false,
            };
        let changed = ids
            .iter()
            .filter_map(|id| self.inventory.items.iter().find(|item| &item.id == id))
            .filter(|item| written(item, &mut self.digests))
            .map(|item| item.id.clone())
            .collect::<Vec<_>>();
        changed
            .into_iter()
            .chain(entries(path, harness, receipt, ids, self.inventory, self.sharing).cloned())
            .collect()
    }
}

/// Servers and hooks whose source changed since RigRune wrote their entries.
pub(super) fn entries<'a>(
    path: &'a Path,
    harness: &'a str,
    receipt: &'a Owned,
    ids: &'a BTreeSet<String>,
    inventory: &'a Inventory,
    sharing: &'a Registry,
) -> impl Iterator<Item = &'a String> {
    let hooks = match receipt {
        Owned::Hooks { entries, .. } | Owned::Patch { hooks: entries, .. } => Some(entries),
        _ => None,
    };
    let hooks = ids.iter().filter(move |id| {
        hooks.is_some_and(|written| {
            id.starts_with("hook:")
                && inventory
                    .items
                    .iter()
                    .find(|item| &item.id == *id)
                    .and_then(|item| crate::hooks::render_item(item, harness).ok())
                    .is_some_and(|rendered| written.get(*id) != Some(&rendered.entries))
        })
    });
    crate::mcp::outdated(path, harness, receipt, ids, inventory, sharing).chain(hooks)
}

/// What RigRune would write for this harness now.
fn translated(item: &Resource, harness: &str) -> Option<String> {
    if item.kind == "Hook" {
        return crate::hooks::render_item(item, harness).ok()?.file;
    }
    let owner = crate::native::owner(item);
    let to = translate::format(item.kind, harness)?;
    let text = read_text(&item.path).ok()?;
    let translation = translate::translate(item.kind, &item.path, &text, owner, to).ok()?;
    Some(translation.body)
}
