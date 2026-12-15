//! Skill discovery and resolution of links to known sources.
use super::{Inventory, Resource, read_text};
use anyhow::{Context, Result, ensure};
use std::{
    collections::BTreeMap,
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
    field(text, "description:")
        .unwrap_or_default()
        .chars()
        .take(400)
        .collect()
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
                .insert(root.to_owned(), (location.to_owned(), readers));
            return Ok(());
        }
        let mut paths = vec![];
        if root.join("SKILL.md").is_file() {
            paths.push(root.to_owned())
        } else {
            // Hermes also groups skills by category. Share the scan limit
            // across categories and never descend through a symlink.
            let mut folders = vec![root.to_owned()];
            let mut remaining = 5000;
            while let Some(folder) = folders.pop() {
                for entry in fs::read_dir(&folder)? {
                    ensure!(remaining > 0, "folder exceeds 5,000 entries");
                    remaining -= 1;
                    let entry = entry?;
                    let kind = entry.file_type()?;
                    if kind.is_symlink() {
                        self.pending_links
                            .insert(entry.path(), (location.to_owned(), readers.clone()));
                    } else if kind.is_dir() {
                        if folder == root
                            && readers == ["Hermes"]
                            && !entry.file_name().as_encoded_bytes().starts_with(b".")
                            && !entry.path().join("SKILL.md").exists()
                        {
                            folders.push(entry.path());
                        } else {
                            paths.push(entry.path());
                        }
                    }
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
            });
        }
        Ok(())
    }
    // A link provides visibility into an already indexed skill. It never grants
    // permission to scan a new directory or manage someone else's symlink.
    pub(super) fn resolve_links(&mut self) {
        let mut known = BTreeMap::<PathBuf, Vec<usize>>::new();
        for (i, item) in self
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.kind == "Skill")
        {
            known.entry(item.path.clone()).or_default().push(i);
            if let Some(parent) = item.path.parent() {
                known.entry(parent.to_owned()).or_default().push(i);
            }
        }
        for (link, (location, readers)) in std::mem::take(&mut self.pending_links) {
            let Ok(target) = link.canonicalize() else {
                self.warnings
                    .push(format!("{} · linked target unavailable", link.display()));
                continue;
            };
            let Some(indices) = known.get(&target) else {
                self.warnings.push(format!(
                    "{} · linked to {}. Use Add folder to index this location if you trust it.",
                    link.display(),
                    target.display()
                ));
                continue;
            };
            for &index in indices {
                let item = &mut self.items[index];
                let alias = if item.path == target {
                    link.clone()
                } else {
                    link.join(&item.name)
                };
                item.links.push(alias);
                item.add_location(&location, &readers);
            }
        }
    }
}
