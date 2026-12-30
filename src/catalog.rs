//! Collections, labels, saved filters and per-machine scan paths.
mod composition;
pub(crate) use composition::Memberships;
pub(crate) mod roots;

use crate::{State, patch};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize, Default, Clone, PartialEq)]
pub(crate) struct Labels {
    pub(crate) groups: BTreeSet<String>,
    pub(crate) tags: BTreeSet<String>,
    pub(crate) favorite: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) icon_color: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct Filter {
    pub(crate) query: String,
    pub(crate) kind: String,
    pub(crate) reader: String,
    #[serde(default)]
    pub(crate) location: String,
}

#[derive(Serialize, Deserialize, Default, Clone)]
pub(crate) struct Catalog {
    #[serde(default)]
    pub(crate) copy_deployments: bool,
    /// Links into a project only work on this machine, so teams commit copies.
    #[serde(default)]
    pub(crate) copy_into_projects: bool,
    /// Whether Git on this machine ignores what goes into a project. Copies
    /// are for committing, so nothing hides them until someone says so.
    #[serde(default)]
    pub(crate) hide_from_git: Option<bool>,
    #[serde(default)]
    pub(crate) roots: BTreeMap<String, PathBuf>,
    #[serde(default)]
    pub(crate) recipes: BTreeMap<String, composition::Recipe>,
    #[serde(default)]
    pub(crate) filters: BTreeMap<String, Filter>,
    pub(crate) groups: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) folder_colors: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) folder_icons: BTreeMap<String, String>,
    /// Collections kept at the top.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub(crate) pinned: BTreeSet<String>,
    /// The order someone dragged collections into, for "Custom order".
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) order: Vec<String>,
    pub(crate) labels: BTreeMap<String, Labels>,
    pub(crate) projects: BTreeSet<PathBuf>,
    pub(crate) sources: BTreeSet<PathBuf>,
    #[serde(default)]
    pub(crate) origins: BTreeMap<PathBuf, String>,
}

/// A collection's name once `from` is called `to`.
pub(crate) fn renamed(name: &str, from: &str, to: &str) -> String {
    match name.strip_prefix(from) {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("{to}{rest}"),
        _ => name.to_owned(),
    }
}

impl Labels {
    pub(crate) fn rename(&mut self, from: &str, to: &str) {
        self.groups = self.groups.iter().map(|g| renamed(g, from, to)).collect();
    }
}

impl Catalog {
    pub(crate) fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        ensure!(self.groups.contains(from), "Unknown collection {from}");
        ensure!(
            !to.starts_with(&format!("{from}/")),
            "Choose a name outside the collection itself."
        );
        let new = |name: &String| renamed(name, from, to);
        let groups = self.groups.iter().map(new).collect::<BTreeSet<_>>();
        ensure!(
            !self.groups.contains(to) && groups.len() == self.groups.len(),
            "A collection named {to} already exists."
        );
        self.groups = groups;
        self.add_group(to);
        for map in [&mut self.folder_colors, &mut self.folder_icons] {
            *map = std::mem::take(map)
                .into_iter()
                .map(|(name, value)| (new(&name), value))
                .collect();
        }
        self.pinned = self.pinned.iter().map(new).collect();
        self.order = self.order.iter().map(new).collect();
        for labels in self.labels.values_mut() {
            labels.rename(from, to);
        }
        self.recipes = std::mem::take(&mut self.recipes)
            .into_iter()
            .map(|(name, mut recipe)| {
                recipe.includes = recipe.includes.iter().map(new).collect();
                (new(&name), recipe)
            })
            .collect();
        Ok(())
    }

    /// Whether new deployments are copies. `inside` is for a source that is in
    /// the project itself.
    pub(crate) fn copies(&self, project: bool, inside: bool) -> bool {
        self.copy_deployments || (project && !inside && self.copy_into_projects)
    }

    pub(crate) fn hides_from_git(&self) -> bool {
        self.hide_from_git.unwrap_or(!self.copies(true, false))
    }

    pub(crate) fn add_group(&mut self, group: &str) {
        let mut name = String::new();
        for segment in group.split('/') {
            if !name.is_empty() {
                name.push('/')
            }
            name.push_str(segment);
            self.groups.insert(name.clone());
        }
    }

    /// Forget the place of collections that are gone.
    pub(crate) fn prune(&mut self) {
        self.pinned.retain(|name| self.groups.contains(name));
        self.order.retain(|name| self.groups.contains(name));
    }

    /// This catalog with a change from [`crate::patch`]. Nearly all of it is
    /// labels, so only those of the resources that changed are converted.
    pub(crate) fn changed(mut self, mut patch: Value) -> Result<Self> {
        let mut labels = std::mem::take(&mut self.labels);
        let fields = patch.get_mut("+").and_then(Value::as_object_mut);
        let change = fields.and_then(|fields| fields.remove("labels"));
        let rest = patch::apply(serde_json::to_value(&self)?, &patch)?;
        let mut next = serde_json::from_value::<Self>(rest)?;
        let Some(change) = change else {
            next.labels = labels;
            return Ok(next);
        };
        if let Some(whole) = change.get("=") {
            next.labels = Deserialize::deserialize(whole)?;
            return Ok(next);
        }
        let old = |label: Option<Labels>| label.map_or(Ok(Value::Null), serde_json::to_value);
        for (id, patch) in change["+"].as_object().into_iter().flatten() {
            let label = patch::apply(old(labels.remove(id))?, patch)?;
            labels.insert(id.clone(), serde_json::from_value(label)?);
        }
        for id in change["-"].as_array().into_iter().flatten() {
            labels.remove(id.as_str().unwrap_or_default());
        }
        next.labels = labels;
        Ok(next)
    }

    /// What is different in `next`, for [`crate::patch`].
    pub(crate) fn difference(&mut self, next: &mut Self) -> Result<Value> {
        let labels = [&mut *self, &mut *next].map(|all| std::mem::take(&mut all.labels));
        let rest = [&*self, &*next].map(serde_json::to_value);
        let [old, new] = rest;
        let mut found = patch::diff(&old?, &new?).unwrap_or_else(|| json!({}));
        if let Some(labels) = patch::fields(&labels[0], &labels[1])? {
            found["+"]["labels"] = labels;
        }
        [self.labels, next.labels] = labels;
        Ok(found)
    }

    /// Whether the same resources are in the library as with another catalog.
    pub(crate) fn finds_the_same(&self, other: &Self) -> bool {
        (&self.sources, &self.projects, &self.roots)
            == (&other.sources, &other.projects, &other.roots)
    }

    /// Whether Git ignores the same deployments as with another catalog.
    pub(crate) fn hides_the_same(&self, other: &Self) -> bool {
        let choices = |c: &Self| (c.hide_from_git, c.copy_deployments, c.copy_into_projects);
        choices(self) == choices(other)
    }

    pub(crate) fn members<'a>(&'a self, group: &'a str) -> impl Iterator<Item = &'a String> {
        let prefix = format!("{group}/");
        self.labels.iter().filter_map(move |(id, meta)| {
            meta.groups
                .iter()
                .any(|g| g == group || g.starts_with(&prefix))
                .then_some(id)
        })
    }

    pub fn validate(&self, home: &Path, state: &State) -> Result<()> {
        self.validate_roots(home, state)?;
        self.order()?;
        for group in &self.groups {
            ensure!(
                group.len() <= 180
                    && group
                        .split('/')
                        .all(|part| !part.trim().is_empty() && part == part.trim()),
                "Use a name or Parent/Child"
            );
        }
        ensure!(
            self.folder_colors
                .keys()
                .chain(self.folder_icons.keys())
                .all(|group| self.groups.contains(group)),
            "Unknown collection"
        );
        for icon in self.folder_icons.values() {
            ensure!(
                !icon.trim().is_empty() && icon.len() <= 256 && !icon.chars().any(char::is_control),
                "Invalid collection icon"
            );
        }
        for color in self.folder_colors.values().chain(
            self.labels
                .values()
                .filter_map(|label| label.icon_color.as_ref()),
        ) {
            ensure!(
                color.len() == 7
                    && color.starts_with('#')
                    && color[1..].bytes().all(|b| b.is_ascii_hexdigit()),
                "Use a color such as #335577"
            );
        }
        for label in self.labels.values() {
            ensure!(label.groups.is_subset(&self.groups), "Unknown collection");
        }
        for root in self.projects.iter().chain(&self.sources) {
            if !state.catalog.projects.contains(root) && !state.catalog.sources.contains(root) {
                ensure!(
                    root.is_absolute()
                        && root.is_dir()
                        && root.canonicalize()? == *root
                        && root != home
                        && root != Path::new("/"),
                    "Choose an absolute physical directory other than home or /"
                );
            }
        }
        for a in &state.assignments {
            ensure!(
                self.groups.contains(&a.target.group)
                    && a.target
                        .project
                        .as_ref()
                        .is_none_or(|p| self.projects.contains(p)),
                "Remove its deployments before removing a project or collection"
            );
        }
        Ok(())
    }
}
