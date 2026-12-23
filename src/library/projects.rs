//! Projects that Claude Code and Codex already know about. Reading their own
//! records saves people from typing folders in by hand.
use super::checkout;
use crate::{
    Catalog,
    inventory::{parse_config, read_text},
};
use std::path::{Path, PathBuf};

const LIMIT: usize = 30;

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

pub(super) fn suggested(home: &Path, catalog: &Catalog) -> Vec<PathBuf> {
    let mut paths = vec![];
    if let Ok(doc) = parse_config(&home.join(".claude.json")) {
        let known = doc["projects"].as_object().into_iter().flatten();
        paths.extend(known.map(|(path, _)| PathBuf::from(path)));
    }
    if let Ok(text) = read_text(&catalog.resolve_path(home, false, ".codex/config.toml"))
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
    paths
}
