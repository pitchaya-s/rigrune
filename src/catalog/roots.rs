//! Explicit, machine-local remapping of home directories. Project and
//! source paths always retain their native layout.
use crate::{Catalog, State};
use anyhow::{Result, ensure};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

pub const CHOICES: &[&str] = &[
    ".agents",
    ".codex",
    ".claude",
    ".config/opencode",
    ".kiro",
    ".gemini",
    ".copilot",
    ".kilo",
    ".config/kilo",
    ".kilocode",
    ".cursor",
    ".grok",
];

pub fn available(root: &Path) -> bool {
    root.is_dir() && root.canonicalize().as_deref().ok() == Some(root)
}

impl Catalog {
    pub fn resolve_path(&self, base: &Path, fixed: bool, rel: &str) -> PathBuf {
        if !fixed {
            for (key, root) in &self.roots {
                if let Ok(rest) = Path::new(rel).strip_prefix(key) {
                    return root.join(rest);
                }
            }
        }
        base.join(rel)
    }
    pub fn schema_path(&self, path: &Path) -> PathBuf {
        for (key, root) in &self.roots {
            if let Ok(rest) = path.strip_prefix(root) {
                return Path::new(key).join(rest);
            }
        }
        path.into()
    }
    pub fn check_destination(&self, path: &Path) -> Result<()> {
        for root in self.roots.values() {
            if path.starts_with(root) {
                ensure!(
                    available(root),
                    "Custom root unavailable: {}",
                    root.display()
                );
            }
        }
        Ok(())
    }
    pub fn validate_roots(&self, home: &Path, state: &State) -> Result<()> {
        for (key, path) in &self.roots {
            ensure!(
                CHOICES.contains(&key.as_str()),
                "{key} isn't a folder that harnesses use. Choose one of {}",
                CHOICES.join(", ")
            );
            if state.catalog.roots.get(key) != Some(path) {
                ensure!(
                    path.is_absolute() && path != home && path != Path::new("/") && available(path),
                    "{} has to be a folder that exists, without links in its path, and not Home itself",
                    path.display()
                );
            }
        }
        let mut used = BTreeSet::new();
        for &key in CHOICES {
            let current = self.resolve_path(home, false, key);
            let prev = state.catalog.resolve_path(home, false, key);
            ensure!(
                used.insert(current.clone()),
                "Two home directories point to the same root"
            );
            if prev != current {
                ensure!(
                    !state
                        .owned
                        .keys()
                        .any(|p| p.starts_with(&prev) || p.starts_with(&current)),
                    "Remove the deployments in this directory before changing its location"
                );
            }
        }
        Ok(())
    }
}
