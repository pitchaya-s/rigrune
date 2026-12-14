//! Build the shared scan response, including warnings about owned files.
use super::Session;
use crate::{catalog::roots, deploy, inventory};
use anyhow::Result;
use serde_json::{Value, json};

impl Session<'_> {
    pub(super) fn snapshot(&self) -> Result<Value> {
        let state = &self.store.state;
        let mut inventory = self.scan();
        inventory.warnings.retain(|msg| {
            !state
                .owned
                .keys()
                .any(|d| msg.starts_with(&format!("{} · linked", d.display())))
        });
        for (path, receipt) in &state.owned {
            if !deploy::matches_receipt(path, receipt) || !path.exists() {
                inventory.warnings.push(format!(
                    "{} · missing or changed since assignment",
                    path.display()
                ));
            }
        }
        // Copy status belongs to the current scan, not the persisted assignment.
        let mut assignments = serde_json::to_value(&state.assignments)?;
        let mut digests = std::collections::BTreeMap::new();
        for (i, assignment) in state.assignments.iter().enumerate() {
            let mut copies = Vec::new();
            let mut updates = Vec::new();
            for (path, ids) in &assignment.claims {
                let Some(deploy::Owned::Copy { skill, digest }) = state.owned.get(path) else {
                    continue;
                };
                for id in ids {
                    copies.push(id);
                    let current = digests.entry(id).or_insert_with(|| {
                        let item = inventory.items.iter().find(|item| &item.id == id)?;
                        deploy::copy_digest(&item.path, *skill).ok()
                    });
                    if current.as_ref() != Some(digest) {
                        updates.push(id);
                    }
                }
            }
            if !copies.is_empty() {
                assignments[i]["copies"] = json!(copies);
                assignments[i]["copyUpdates"] = json!(updates);
            }
        }
        let imports = state
            .imported
            .iter()
            .filter(|(path, _)| state.catalog.sources.contains(*path))
            .map(|(path, item)| {
                json!({
                    "path": path,
                    "group": item.group,
                    "paths": item.paths,
                    "origin": item.origin,
                })
            })
            .collect::<Vec<_>>();
        Ok(json!({
            "version": state.version,
            "now": self.now,
            "history": state.journal.summary(),
            "imports": imports,
            "memberships": state.catalog.resolve(&inventory)?,
            "catalog": state.catalog,
            "inventory": inventory,
            "assignments": assignments,
            "harnesses": inventory::harnesses(),
            "rootChoices": roots::CHOICES,
            "rootReaders": inventory::home_readers(),
            "home": self.library.home,
        }))
    }
}
