use crate::{
    Catalog,
    catalog::{Filter, Labels},
    inventory::{Inventory, Resource},
};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Deserialize, Serialize)]
pub struct Recipe {
    #[serde(default)]
    pub includes: BTreeSet<String>,
    #[serde(default)]
    pub filters: BTreeSet<String>,
    #[serde(default)]
    pub omit: BTreeSet<String>,
}

pub type Memberships = BTreeMap<String, BTreeMap<String, BTreeSet<String>>>;

impl Filter {
    fn accepts(&self, r: &Resource, meta: &Labels) -> bool {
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
            r.scope.clone(),
            r.path.display().to_string(),
            readers.join(" "),
        ];
        fields.extend(
            r.locations
                .keys()
                .chain(&meta.tags)
                .chain(&meta.groups)
                .cloned(),
        );
        fields.extend(r.links.iter().map(|p| p.display().to_string()));
        let text = fields.join(" ").to_lowercase();
        self.query
            .to_lowercase()
            .split_whitespace()
            .all(|word| match word.strip_prefix('#') {
                Some(tag) => meta.tags.iter().any(|t| t.to_lowercase() == tag),
                None => text.contains(word),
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
    pub fn resolve(&self, inv: &Inventory) -> Result<Memberships> {
        let mut deps = self.dependencies()?;
        let mut result = Memberships::new();
        let empty = Labels::default();
        while !deps.is_empty() {
            let ready = deps
                .iter()
                .filter(|(_, need)| need.iter().all(|g| result.contains_key(g)))
                .map(|(g, _)| g.clone())
                .collect::<Vec<_>>();
            ensure!(
                !ready.is_empty(),
                "Collection cycle detected. Remove an inclusion involving {}",
                deps.keys().cloned().collect::<Vec<_>>().join(", ")
            );
            for g in ready {
                let mut members = BTreeMap::<String, BTreeSet<String>>::new();
                for (id, meta) in &self.labels {
                    if meta.groups.contains(&g) {
                        members
                            .entry(id.clone())
                            .or_default()
                            .insert("Direct".into());
                    }
                }
                for dep in deps.remove(&g).unwrap() {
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
                            if self.filters[key]
                                .accepts(item, self.labels.get(&item.id).unwrap_or(&empty))
                            {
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
        }
        Ok(result)
    }
}
