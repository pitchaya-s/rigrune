//! Portable content fingerprints. No commands or document contents are returned.
use crate::{Catalog, inventory::Inventory, package::Package};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub fn digests(inv: &Inventory, catalog: &Catalog) -> Value {
    let mut result = BTreeMap::new();
    for item in &inv.items {
        if !matches!(item.kind, "Skill" | "MCP") {
            continue;
        }
        let one = Inventory::single(item.clone());
        let digest = Package::export(&BTreeSet::from([item.id.clone()]), &one, catalog).and_then(
            |mut pack| {
                // Tags and assignments stay local. Compare only transferable payloads.
                pack.tags.clear();
                pack.check()
            },
        );
        result.insert(&item.id, digest.ok());
    }
    json!(result)
}
