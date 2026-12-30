//! Settings files and harness folders that are links, as dotfiles managers set
//! them up. RigRune keeps the harness's own path as a settings file's name,
//! and reads and edits the file it leads to. What it deploys into a linked
//! folder goes by its real path, so harnesses whose folders lead to the same
//! place share one copy. Every review names where a link leads.
use super::read_text;
use crate::Catalog;
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs,
    path::{Component, Path, PathBuf},
};

/// Where a path leads. A file that isn't there yet goes into the folder its
/// path leads to.
pub fn resolve(path: &Path) -> Result<PathBuf> {
    if let Ok(real) = path.canonicalize() {
        return Ok(real);
    }
    if let Ok(to) = fs::read_link(path) {
        bail!("This is a link to {}, which isn't there", to.display());
    }
    let folder = resolve(path.parent().context("Invalid path")?)?;
    Ok(folder.join(path.file_name().context("Invalid path")?))
}

/// The file behind a settings path, when a link leads there. A project may
/// come from someone else, so its links have to stay inside it.
pub fn target(catalog: &Catalog, path: &Path) -> Result<Option<PathBuf>> {
    let real = resolve(path)?;
    if real == path {
        return Ok(None);
    }
    let project = catalog
        .projects
        .iter()
        .filter(|project| path.starts_with(project))
        .max_by_key(|project| project.as_os_str().len());
    ensure!(
        project.is_none_or(|project| real.starts_with(project)),
        "This is a link to {}, outside the project, so RigRune neither reads nor changes it",
        real.display()
    );
    Ok(Some(real))
}

/// The folder that a harness's folder leads to. When a link can't be followed,
/// this is the folder itself, which planning refuses with the reason.
pub fn folder(catalog: &Catalog, path: &Path) -> PathBuf {
    let real = target(catalog, path).ok().flatten();
    real.unwrap_or_else(|| path.to_owned())
}

/// Where something in a harness's folder goes. What is there now can be a link
/// that RigRune made, so only its folder is followed.
pub fn place(catalog: &Catalog, path: &Path) -> PathBuf {
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => folder(catalog, parent).join(name),
        _ => path.to_owned(),
    }
}

/// What the link at `path` names. Links inside a project are relative to where
/// they sit.
pub fn leads_to(path: &Path, source: &Path) -> PathBuf {
    let mut full = path.parent().unwrap_or(path).to_owned();
    for part in source.components() {
        match part {
            Component::ParentDir => _ = full.pop(),
            Component::CurDir => (),
            part => full.push(part),
        }
    }
    full
}

/// Why a harness wouldn't load a link, so it needs a copy. `leaves` says that
/// the link would lead out of the project it is in. Each of these was tried
/// with the harness itself, and the rest load their links.
pub fn unread(harness: &str, kind: &str, project: bool, leaves: bool) -> Option<String> {
    let skipped = match (harness, kind) {
        // It takes a link in its agents folder for something that isn't a file.
        ("Gemini CLI", "Agent") => return Some("Gemini CLI doesn't load linked agents".into()),
        ("Kilo Code", _) => true,
        ("Antigravity", "Skill" | "Agent") => true,
        ("Cursor", "Agent") => true,
        ("GitHub Copilot", "Instructions" | "Rule") => true,
        ("Claude Code", "Rule") => true,
        _ => false,
    };
    (skipped && project && leaves)
        .then(|| format!("{harness} doesn't load links that lead out of a project"))
}

/// Read a settings file, through a link if it is one.
pub fn read_settings(path: &Path) -> Result<String> {
    read_text(&resolve(path)?)
}

/// What a review says about a file it changes through a link.
pub fn note(path: &Path, real: &Path) -> String {
    format!(
        "Linked file · {}. That file changes and the link stays",
        leads(path, real)
    )
}

/// What a review says about a folder it reaches through a link, which can be
/// the folder itself or one above it.
pub fn folder_note(path: &Path) -> Option<String> {
    let link = path.ancestors().find(|folder| folder.is_symlink())?;
    Some(format!(
        "Linked folder · {}. The changes go there and the link stays",
        leads(link, &resolve(link).ok()?)
    ))
}

fn leads(path: &Path, real: &Path) -> String {
    let repository = real
        .ancestors()
        .find(|folder| folder.join(".git").exists())
        .map(|folder| format!(", in the Git repository {}", folder.display()))
        .unwrap_or_default();
    format!("{} leads to {}{repository}", path.display(), real.display())
}
