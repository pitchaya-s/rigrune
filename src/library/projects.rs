//! Projects that Claude Code and Codex already know about. Reading their own
//! records saves people from typing folders in by hand.
use super::checkout;
use crate::{
    Catalog,
    inventory::{parse_config, read_settings},
};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

const LIMIT: usize = 30;
/// How far to look inside projects. This runs with every scan.
const DEPTH: usize = 4;
const FOLDERS: usize = 1000;

/// Folders with an agent file or a repository come first.
fn rank(path: &Path) -> usize {
    let has = |name: &str| path.join(name).exists();
    if [
        "CLAUDE.md",
        "AGENTS.md",
        ".claude",
        ".codex",
        ".cursor",
        ".mcp.json",
    ]
    .iter()
    .any(|name| has(name))
    {
        0
    } else if has(".git") {
        1
    } else {
        2
    }
}

/// Things a harness loads from a folder. Not `.claude` alone: Claude Code also
/// keeps the permissions someone gave there, in `settings.local.json`.
fn has_resources(path: &Path) -> bool {
    [
        ".claude/skills",
        ".claude/agents",
        ".claude/commands",
        ".claude/settings.json",
        ".agents/skills",
        ".codex/config.toml",
        ".codex/agents",
        ".mcp.json",
    ]
    .iter()
    .any(|name| path.join(name).exists())
}

/// Packages of a monorepo that have resources of their own. Claude Code and
/// Codex load those when someone works in the package. Goes level by level, so
/// a deep folder can't use up the limit before the packages are seen.
fn packages(projects: &BTreeSet<PathBuf>) -> Vec<PathBuf> {
    let mut found = vec![];
    let mut seen = 0;
    let mut level = projects.iter().cloned().collect::<Vec<_>>();
    for _ in 0..DEPTH {
        let mut next = vec![];
        for folder in level {
            seen += 1;
            if seen > FOLDERS {
                return found;
            }
            for entry in folder.read_dir().into_iter().flatten().flatten() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                let skipped = name.starts_with('.')
                    || ["node_modules", "target", "dist", "build", "vendor", "venv"]
                        .contains(&&*name);
                // This doesn't follow links.
                if skipped || !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                    continue;
                }
                let path = entry.path();
                if has_resources(&path) {
                    found.push(path.clone());
                }
                next.push(path);
            }
        }
        level = next;
    }
    found
}

pub(super) fn suggested(home: &Path, catalog: &Catalog) -> Vec<PathBuf> {
    let mut paths = vec![];
    if let Ok(doc) = parse_config(&catalog.at_home(home, ".claude.json")) {
        let known = doc["projects"].as_object().into_iter().flatten();
        paths.extend(known.map(|(path, _)| PathBuf::from(path)));
    }
    if let Ok(text) = read_settings(&catalog.resolve_path(home, false, ".codex/config.toml"))
        && let Ok(doc) = toml::from_str::<toml::Table>(&text)
    {
        let known = doc.get("projects").and_then(toml::Value::as_table);
        paths.extend(known.into_iter().flatten().map(|(path, _)| path.into()));
    }
    // Suggest a repository once, not each worktree an agent had for a task.
    for path in &mut paths {
        *path = checkout::main(home, path);
    }
    let temporary = std::env::temp_dir();
    paths.retain(|path| {
        path.is_absolute()
            && path.is_dir()
            && path.canonicalize().is_ok_and(|real| real == *path)
            // A folder that contains home would scan home twice.
            && !home.starts_with(path)
            && !path.starts_with(&temporary)
            && !catalog.projects.contains(path)
            && !catalog.sources.contains(path)
    });
    paths.sort_by_cached_key(|path| (rank(path), path.clone()));
    paths.dedup();
    paths.truncate(LIMIT);
    let mut packages = packages(&catalog.projects);
    packages.retain(|path| !catalog.projects.contains(path) && !catalog.sources.contains(path));
    packages.sort();
    packages.truncate(LIMIT);
    paths.retain(|path| !packages.contains(path));
    paths.extend(packages);
    paths
}
