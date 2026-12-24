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

/// Settings that move a harness's folder.
const VARIABLES: [(&str, &str); 5] = [
    ("CLAUDE_CONFIG_DIR", ".claude"),
    ("CODEX_HOME", ".codex"),
    ("COPILOT_HOME", ".copilot"),
    ("GROK_HOME", ".grok"),
    ("KIRO_HOME", ".kiro"),
];

/// Claude Code keeps this next to its folder in Home, and inside a folder that
/// `CLAUDE_CONFIG_DIR` names.
const CLAUDE_JSON: &str = ".claude.json";

/// Whether this harness knows where someone moved the folder. The others look
/// in Home all the same.
pub fn follows(key: &str, harness: &str) -> bool {
    match key {
        ".codex" => harness == "Codex",
        ".claude" => harness == "Claude Code",
        ".config/opencode" => harness == "OpenCode",
        ".kiro" => harness == "Kiro",
        ".gemini" => matches!(harness, "Gemini CLI" | "Antigravity"),
        ".copilot" => harness == "GitHub Copilot",
        ".kilo" | ".config/kilo" | ".kilocode" => harness == "Kilo Code",
        ".cursor" => harness == "Cursor",
        ".grok" => harness == "Grok",
        _ => true,
    }
}

pub fn available(root: &Path) -> bool {
    root.is_dir() && root.canonicalize().as_deref().ok() == Some(root)
}

impl Catalog {
    pub fn resolve_path(&self, base: &Path, fixed: bool, rel: &str) -> PathBuf {
        if !fixed {
            if rel == CLAUDE_JSON
                && let Some(root) = self.moved(base).find(|(key, _)| *key == ".claude")
            {
                return root.1.join(rel);
            }
            for (key, root) in &self.roots {
                if let Ok(rest) = Path::new(rel).strip_prefix(key) {
                    return root.join(rest);
                }
            }
        }
        base.join(rel)
    }
    /// Where a harness keeps this file or folder of Home.
    pub fn at_home(&self, home: &Path, rel: &str) -> PathBuf {
        self.resolve_path(home, false, rel)
    }
    /// Folders that are somewhere else, and that Home has no link to. Only a
    /// setting such as `CLAUDE_CONFIG_DIR` leads there.
    pub fn moved<'a>(&'a self, home: &'a Path) -> impl Iterator<Item = (&'a str, &'a PathBuf)> {
        self.roots
            .iter()
            .map(|(key, root)| (key.as_str(), root))
            .filter(|(key, root)| home.join(key).canonicalize().ok().as_ref() != Some(root))
    }
    /// Whether this harness finds a path that it would read in Home.
    pub fn reaches(&self, home: &Path, path: &Path, harness: &str) -> bool {
        self.moved(home)
            .all(|(key, root)| !path.starts_with(root) || follows(key, harness))
    }
    /// Folders that the environment names and RigRune doesn't read.
    pub fn unread(&self, home: &Path, value: impl Fn(&str) -> Option<PathBuf>) -> Vec<String> {
        let notice = |(name, key): (&str, &str)| {
            let folder = value(name)?.canonicalize().ok().filter(|p| p.is_dir())?;
            let ours = self.at_home(home, key);
            (ours.canonicalize().ok().as_ref() != Some(&folder)).then(|| {
                let ours = match ours.strip_prefix(home) {
                    Ok(place) => format!("~/{}", place.display()),
                    Err(_) => ours.display().to_string(),
                };
                format!(
                    "{} · {name} leads here, but RigRune reads {ours}. Choose this folder in Settings → Home directories or with rigrune root",
                    folder.display()
                )
            })
        };
        VARIABLES.into_iter().filter_map(notice).collect()
    }
    pub fn schema_path(&self, path: &Path) -> PathBuf {
        for (key, root) in &self.roots {
            if let Ok(rest) = path.strip_prefix(root) {
                if rest == Path::new(CLAUDE_JSON) {
                    return rest.into();
                }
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
        for &key in CHOICES.iter().chain([&CLAUDE_JSON]) {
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
