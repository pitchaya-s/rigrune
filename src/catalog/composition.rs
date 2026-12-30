use crate::{
    Catalog,
    catalog::{Filter, Labels},
    inventory::{Inventory, Resource},
};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Default, Deserialize, Serialize, Clone)]
pub struct Recipe {
    #[serde(default)]
    pub includes: BTreeSet<String>,
    #[serde(default)]
    pub filters: BTreeSet<String>,
    #[serde(default)]
    pub omit: BTreeSet<String>,
}

pub type Memberships = BTreeMap<String, BTreeMap<String, BTreeSet<String>>>;

/// A path as the app shows it. Without this, a word from the home directory's
/// own path, such as the user's name, would match every resource in it.
fn shown(path: &str, home: &str) -> String {
    match path.strip_prefix(home) {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("~{rest}"),
        _ => path.to_owned(),
    }
}

impl Filter {
    fn accepts(&self, r: &Resource, meta: &Labels, home: &str) -> bool {
        // "All", or kinds separated by commas.
        if self.kind != "All" && !self.kind.split(',').any(|kind| kind == r.kind) {
            return false;
        }
        // Scopes are separated by line breaks, since paths may contain commas.
        // Readers are separated by commas. A resource matches any of them.
        let readers: Vec<&str> = if self.location.is_empty() {
            r.readers.clone()
        } else {
            let mut found = Vec::new();
            for location in self.location.split('\n') {
                for reader in r.locations.get(location).into_iter().flatten() {
                    if !found.contains(reader) {
                        found.push(*reader);
                    }
                }
            }
            if found.is_empty() {
                return false;
            }
            found
        };
        if !self.reader.is_empty() && !self.reader.split(',').any(|name| readers.contains(&name)) {
            return false;
        }
        let mut fields = vec![
            r.name.clone(),
            r.description.clone(),
            shown(&r.scope, home),
            shown(&r.path.display().to_string(), home),
            readers.join(" "),
        ];
        fields.extend(r.locations.keys().map(|p| shown(p, home)));
        fields.extend(meta.tags.iter().chain(&meta.groups).cloned());
        fields.extend(
            r.links
                .iter()
                .map(|p| shown(&p.display().to_string(), home)),
        );
        let text = fields.join(" ").to_lowercase();
        self.query
            .split_whitespace()
            .all(|word| match word.strip_prefix('#') {
                Some(tag) => meta
                    .tags
                    .iter()
                    .any(|t| t.to_lowercase() == tag.to_lowercase()),
                None => text.contains(&shown(word, home).to_lowercase()),
            })
    }
}

impl Catalog {
    // A child is an implicit dependency of its nearest named parent. Explicit
    // includes use the same cycle check, including edges back to an ancestor.
    fn dependencies(&self) -> Result<BTreeMap<String, BTreeSet<String>>> {
        let mut deps: BTreeMap<_, _> = self
            .groups
            .iter()
            .map(|g| (g.clone(), BTreeSet::new()))
            .collect();
        for g in &self.groups {
            let mut child = g.as_str();
            while let Some((parent, _)) = child.rsplit_once('/') {
                if let Some(edges) = deps.get_mut(parent) {
                    edges.insert(g.clone());
                    break;
                }
                child = parent;
            }
        }
        for (g, recipe) in &self.recipes {
            ensure!(
                self.groups.contains(g) && recipe.includes.is_subset(&self.groups),
                "Unknown collection referenced by {g}"
            );
            ensure!(
                recipe.filters.iter().all(|k| self.filters.contains_key(k)),
                "Remove the saved filter from {g} before deleting it"
            );
            deps.get_mut(g).unwrap().extend(recipe.includes.clone());
        }
        Ok(deps)
    }

    /// Collections with those they include, each after all of these.
    pub(super) fn order(&self) -> Result<Vec<(String, BTreeSet<String>)>> {
        let mut deps = self.dependencies()?;
        let mut done = BTreeSet::new();
        let mut order = Vec::new();
        while !deps.is_empty() {
            let ready = deps
                .iter()
                .filter(|(_, need)| need.is_subset(&done))
                .map(|(g, _)| g.clone())
                .collect::<Vec<_>>();
            ensure!(
                !ready.is_empty(),
                "Collection cycle detected. Remove an inclusion involving {}",
                deps.keys().cloned().collect::<Vec<_>>().join(", ")
            );
            for g in ready {
                let need = deps.remove(&g).unwrap_or_default();
                done.insert(g.clone());
                order.push((g, need));
            }
        }
        Ok(order)
    }

    pub fn resolve(&self, inv: &Inventory, home: &Path) -> Result<Memberships> {
        let home = home.to_string_lossy();
        let mut result = Memberships::new();
        let empty = Labels::default();
        let mut direct = BTreeMap::<&str, Vec<&String>>::new();
        for (id, meta) in &self.labels {
            for group in &meta.groups {
                direct.entry(group).or_default().push(id);
            }
        }
        for (g, need) in self.order()? {
            let mut members = BTreeMap::<String, BTreeSet<String>>::new();
            for id in direct.get(g.as_str()).into_iter().flatten() {
                members
                    .entry((*id).clone())
                    .or_default()
                    .insert("Direct".into());
            }
            for dep in need {
                for id in result[&dep].keys() {
                    members
                        .entry(id.clone())
                        .or_default()
                        .insert(format!("Included · {dep}"));
                }
            }
            if let Some(recipe) = self.recipes.get(&g) {
                for key in &recipe.filters {
                    for item in &inv.items {
                        let labels = self.labels.get(&item.id).unwrap_or(&empty);
                        if self.filters[key].accepts(item, labels, &home) {
                            members
                                .entry(item.id.clone())
                                .or_default()
                                .insert(format!("Filter · {key}"));
                        }
                    }
                }
                members.retain(|id, _| !recipe.omit.contains(id));
            }
            result.insert(g, members);
        }
        Ok(result)
    }
}
