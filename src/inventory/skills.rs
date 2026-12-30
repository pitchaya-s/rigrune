//! Skill discovery and resolution of links to known sources.
use super::{Inventory, Resource, links, read_text};
use anyhow::{Context, Result, ensure};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
};

fn field<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let mut lines = text.lines();
    if lines.next()?.trim() != "---" {
        return None;
    }
    lines
        .take(80)
        .take_while(|s| s.trim() != "---")
        .find_map(|line| line.strip_prefix(key))
        .map(|s| s.trim().trim_matches(['\'', '"']))
}

pub(crate) fn declared_name(text: &str) -> Option<&str> {
    field(text, "name:").filter(|s| !s.is_empty() && s.len() <= 200)
}

pub(super) fn description(text: &str) -> String {
    // Long descriptions often span lines, as in `description: >`.
    let fields = crate::native::translate::fields(Path::new("SKILL.md"), text);
    let full = fields
        .get("description")
        .and_then(serde_json::Value::as_str)
        .or_else(|| field(text, "description:"))
        .unwrap_or_default();
    let words = full.split_whitespace().collect::<Vec<_>>();
    crate::package::directories::clip(&words.join(" "), 400)
}

impl Inventory {
    pub(super) fn skills(
        &mut self,
        root: &Path,
        scope: &str,
        location: &str,
        readers: Vec<&'static str>,
    ) -> Result<()> {
        if !root.try_exists()? {
            return Ok(());
        }
        if root.canonicalize()? != root {
            self.pending_links
                .insert(root.to_owned(), Link::skills(location, readers));
            return Ok(());
        }
        let mut paths = vec![];
        if root.join("SKILL.md").is_file() {
            paths.push(root.to_owned())
        } else {
            // Never descend through a symlink.
            let mut remaining = 5000;
            for entry in fs::read_dir(root)? {
                ensure!(remaining > 0, "folder exceeds 5,000 entries");
                remaining -= 1;
                let entry = entry?;
                let kind = entry.file_type()?;
                if kind.is_symlink() {
                    self.pending_links
                        .insert(entry.path(), Link::skills(location, readers.clone()));
                } else if kind.is_dir() {
                    paths.push(entry.path());
                }
            }
        }
        for path in paths {
            let doc = path.join("SKILL.md");
            if !doc.try_exists()? {
                continue;
            }
            let Ok(text) = read_text(&doc) else {
                self.warnings
                    .push(format!("{} · inaccessible skill", doc.display()));
                continue;
            };
            let id = path.to_str().context("non-UTF8 path")?.to_owned();
            let name = path
                .file_name()
                .context("missing name")?
                .to_string_lossy()
                .to_string();
            if let Some(alias) = declared_name(&text)
                && alias != name
            {
                self.declared_names.insert(id.clone(), alias.to_owned());
            }
            self.items.push(Resource {
                links: vec![],
                locations: BTreeMap::new(),
                id,
                name,
                kind: "Skill",
                path,
                scope: scope.to_string(),
                readers: readers.clone(),
                description: description(&text),
                server: None,
                hook: None,
            });
        }
        Ok(())
    }
    /// Remember a linked agent, command or rule, or a linked folder of them.
    pub(crate) fn link(
        &mut self,
        path: PathBuf,
        kind: &'static str,
        location: &str,
        project: bool,
        mut readers: Vec<&'static str>,
    ) {
        let owner = readers[0];
        self.imports.filter(owner, kind, project, &mut readers);
        self.pending_links.insert(
            path,
            Link {
                location: location.to_owned(),
                readers,
                kind,
            },
        );
    }

    // A link provides visibility into an already indexed resource. It never
    // grants permission to scan a new directory or manage someone else's symlink.
    pub(super) fn resolve_links(&mut self, home: &Path, sources: &BTreeSet<PathBuf>) {
        if self.pending_links.is_empty() {
            return;
        }
        let mut known = HashMap::<PathBuf, Vec<usize>>::new();
        for (i, item) in self
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| matches!(item.kind, "Skill" | "Agent" | "Command" | "Rule"))
        {
            known.entry(item.path.clone()).or_default().push(i);
            if let Some(parent) = item.path.parent() {
                known.entry(parent.to_owned()).or_default().push(i);
            }
        }
        for (path, link) in std::mem::take(&mut self.pending_links) {
            let Ok(target) = path.canonicalize() else {
                self.warnings
                    .push(format!("{} · linked target unavailable", path.display()));
                continue;
            };
            let Some(indices) = known.get(&target) else {
                let folder = link.folder(&target).filter(|f| !home.starts_with(f));
                let notice = match folder {
                    // Added already, with nothing in it yet.
                    Some(folder) if target.is_dir() && sources.contains(folder) => continue,
                    Some(folder) if !sources.contains(folder) => format!(
                        "linked to {}. Use Add folder to index {} if you trust it.",
                        target.display(),
                        if folder == target {
                            "this location".into()
                        } else {
                            folder.display().to_string()
                        }
                    ),
                    _ => super::LINKED.into(),
                };
                self.warnings.push(format!("{} · {notice}", path.display()));
                continue;
            };
            for &index in indices {
                let item = &mut self.items[index];
                let alias = if item.path == target {
                    path.clone()
                } else {
                    path.join(&item.name)
                };
                item.links.push(alias);
                let project = Some(Path::new(&link.location)).filter(|p| p.is_absolute());
                let leaves = project.is_some_and(|project| !item.path.starts_with(project));
                let mut readers = link.readers.clone();
                readers.retain(|harness| {
                    links::unread(harness, item.kind, project.is_some(), leaves).is_none()
                });
                item.add_location(&link.location, &readers);
            }
        }
    }
}

/// A link found where a harness looks for skills, agents, commands or rules.
pub(super) struct Link {
    location: String,
    readers: Vec<&'static str>,
    kind: &'static str,
}

impl Link {
    fn skills(location: &str, readers: Vec<&'static str>) -> Self {
        Self {
            location: location.to_owned(),
            readers,
            kind: "Skill",
        }
    }

    /// The folder to add so that the library lists what the link leads to.
    fn folder<'a>(&self, target: &'a Path) -> Option<&'a Path> {
        if self.kind == "Skill" {
            return Some(target);
        }
        // An added folder holds agents and commands in Claude Code's format.
        if self.readers.first() != Some(&"Claude Code") {
            return None;
        }
        let (name, _) = crate::native::LIBRARY
            .iter()
            .find(|(_, kind)| *kind == self.kind)?;
        let documents = if target.is_dir() {
            target
        } else {
            target.extension().filter(|e| *e == "md")?;
            target.parent()?
        };
        documents.parent().filter(|_| documents.ends_with(name))
    }
}
