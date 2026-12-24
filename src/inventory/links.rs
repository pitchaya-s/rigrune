//! Settings files that are links, as dotfiles managers set them up. RigRune
//! keeps the harness's own path as the name, reads and edits the file it
//! leads to, and names that file in every review.
use super::read_text;
use crate::Catalog;
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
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

/// Read a settings file, through a link if it is one.
pub fn read_settings(path: &Path) -> Result<String> {
    read_text(&resolve(path)?)
}

/// What a review says about a file it changes through a link.
pub fn note(path: &Path, real: &Path) -> String {
    let repository = real
        .ancestors()
        .skip(1)
        .find(|folder| folder.join(".git").exists())
        .map(|folder| format!(", in the Git repository {}", folder.display()))
        .unwrap_or_default();
    format!(
        "Linked file · {} leads to {}{repository}. That file changes and the link stays",
        path.display(),
        real.display()
    )
}
