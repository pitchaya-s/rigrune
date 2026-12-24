//! Notes that Claude Code keeps for itself in each project, which it calls
//! auto memory: one Markdown file for each note, and `MEMORY.md`, an index it
//! reads when a session starts. The files are the only record. RigRune reads
//! them, and plans an edit of a note together with its line in the index.
pub(crate) mod index;
mod promote;
mod store;

use crate::{
    State,
    deploy::{Operation, Plan, hash},
    inventory::links,
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};
pub(crate) use store::{Folder, Note, Store};

/// The index of a project's notes.
pub(crate) const INDEX: &str = "MEMORY.md";

#[derive(Deserialize, Serialize)]
#[serde(tag = "operation", rename_all = "lowercase")]
pub enum Request {
    List,
    /// Change a note or an index.
    Save {
        file: PathBuf,
        /// The revision the edit started from.
        expected: String,
        text: String,
        #[serde(default)]
        review: Option<String>,
    },
    Delete {
        files: BTreeSet<PathBuf>,
        #[serde(default)]
        review: Option<String>,
    },
    /// Add a note to the index, so that Claude Code learns about it.
    Relist {
        file: PathBuf,
        #[serde(default)]
        review: Option<String>,
    },
    /// Add a note to the instructions of these harnesses.
    Promote(Promotion),
}

impl Request {
    pub fn review(&self) -> &Option<String> {
        match self {
            Self::List => &None,
            Self::Save { review, .. }
            | Self::Delete { review, .. }
            | Self::Relist { review, .. }
            | Self::Promote(Promotion { review, .. }) => review,
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Promotion {
    pub file: PathBuf,
    /// What to add. The note's own text when this is missing.
    #[serde(default)]
    pub text: Option<String>,
    pub harnesses: BTreeSet<String>,
    /// Only in the note's project, and not everywhere.
    #[serde(default)]
    pub project: bool,
    /// Delete the note, now that the instructions say it.
    #[serde(default)]
    pub remove: bool,
    #[serde(default)]
    pub review: Option<String>,
}

/// Files as they are and as they will be, by the path someone knows them by.
#[derive(Default)]
pub(crate) struct Edits(BTreeMap<PathBuf, (Option<String>, Option<String>)>);

impl Edits {
    /// What the file holds after the edits so far.
    fn text(&mut self, path: &Path) -> Result<Option<String>> {
        if let Some((_, after)) = self.0.get(path) {
            return Ok(after.clone());
        }
        let there = path.is_symlink() || path.try_exists()?;
        there
            .then(|| links::read_settings(path).with_context(|| path.display().to_string()))
            .transpose()
    }

    /// Give the file this text, or remove it.
    fn put(&mut self, path: &Path, text: Option<String>) -> Result<()> {
        let limit = |text: &String| text.len() <= 2_000_000 && !text.contains('\0');
        ensure!(
            text.as_ref().is_none_or(limit),
            "Expected text under 2 MB for {}",
            path.display()
        );
        let before = self.text(path)?;
        let entry = self.0.entry(path.to_owned()).or_insert((before, None));
        entry.1 = text;
        Ok(())
    }

    /// Write them as one step, through links.
    fn plan(self, state: &State, plan: &mut Plan) -> Result<()> {
        let mut texts = vec![];
        for (path, (before, after)) in self.0 {
            if before == after {
                continue;
            }
            let real =
                links::target(&state.catalog, &path).with_context(|| path.display().to_string())?;
            if let Some(real) = &real {
                plan.changes.push(links::note(&path, real));
            }
            let path = real.unwrap_or(path);
            if before.is_some() {
                crate::mcp::writable(&path).with_context(|| path.display().to_string())?;
            }
            let expected = before.map(hash);
            texts.push(json!([path, expected, after]));
            plan.operations.push(Operation::Put {
                path,
                expected,
                body: after.map(String::into_bytes),
            });
        }
        plan.next.clone_from(&state.assignments);
        plan.review = hash(serde_json::to_vec(&(&plan.changes, &texts, state.version))?);
        Ok(())
    }
}

/// Remove a note and its line in the index.
fn remove(store: &Store, file: &Path, edits: &mut Edits, plan: &mut Plan) -> Result<()> {
    let (folder, note) = store.note(file)?;
    ensure!(
        note.name != INDEX,
        "This is the index of the notes in {}. Delete the notes instead",
        folder.name
    );
    edits.put(file, None)?;
    plan.changes
        .push(format!("Delete · {} in {}", note.title, folder.name));
    let at = folder.path.join(INDEX);
    if let Some(text) = edits.text(&at)? {
        let shorter = index::without(&text, &note.name);
        if shorter != text {
            edits.put(&at, Some(shorter))?;
            let line = format!("Edit · the index of {}", folder.name);
            if !plan.changes.contains(&line) {
                plan.changes.push(line);
            }
        }
    }
    Ok(())
}

/// Bring a note's line in the index in step with its new description. A
/// session starts with the index alone.
fn describe(
    folder: &Folder,
    note: &Note,
    text: &str,
    edits: &mut Edits,
    plan: &mut Plan,
) -> Result<()> {
    let about = |text: &str| store::field(text, "description");
    let (Some(old), Some(new)) = (about(&note.text), about(text)) else {
        return Ok(());
    };
    let at = folder.path.join(INDEX);
    let Some(index) = edits.text(&at)?.filter(|_| old != new) else {
        return Ok(());
    };
    if let Some(changed) = index::described(&index, &note.name, &old, &new) {
        edits.put(&at, Some(changed))?;
        plan.changes
            .push(format!("Edit · the index of {}", folder.name));
    } else if let Some(line) = index::line_of(&index, &note.name).filter(|l| l.about != new) {
        plan.changes.push(format!(
            "Not changed · the index of {} describes it as: {}",
            folder.name, line.about
        ));
    }
    Ok(())
}

/// The change someone reviews, and what History calls it. None for a request
/// that changes nothing.
pub(crate) fn plan(home: &Path, state: &State, request: &Request) -> Result<(Plan, String)> {
    let store = Store::read(home, &state.catalog);
    let mut plan = Plan::default();
    let mut edits = Edits::default();
    let title = match request {
        Request::List => anyhow::bail!("Nothing to change"),
        Request::Save {
            file,
            expected,
            text,
            ..
        } => {
            let (folder, note) = store.note(file)?;
            ensure!(
                note.revision() == *expected,
                "This note changed. Reopen it and compare before saving"
            );
            edits.put(file, Some(text.clone()))?;
            plan.changes.push(format!("Edit · {}", file.display()));
            if note.name != INDEX {
                describe(folder, note, text, &mut edits, &mut plan)?;
            }
            format!("Edit {} in {}", note.title, folder.name)
        }
        Request::Delete { files, .. } => {
            ensure!(!files.is_empty(), "Choose at least one note");
            for file in files {
                remove(&store, file, &mut edits, &mut plan)?;
            }
            match files.first().filter(|_| files.len() == 1) {
                Some(file) => {
                    let (folder, note) = store.note(file)?;
                    format!("Delete the note {} in {}", note.title, folder.name)
                }
                None => format!("Delete {} notes", files.len()),
            }
        }
        Request::Relist { file, .. } => {
            let (folder, note) = store.note(file)?;
            ensure!(note.name != INDEX, "This is the index itself");
            let at = folder.path.join(INDEX);
            let text = edits.text(&at)?.unwrap_or_default();
            edits.put(&at, Some(index::with(&text, &note.name, &note.line())))?;
            plan.changes.push(format!(
                "Edit · {}, a line for {}",
                at.display(),
                note.title
            ));
            format!("List {} in the index of {}", note.title, folder.name)
        }
        Request::Promote(wanted) => {
            let (_, note) = store.note(&wanted.file)?;
            promote::plan(home, state, &store, wanted, &mut edits, &mut plan)?;
            if wanted.remove && plan.blocked.is_empty() {
                remove(&store, &wanted.file, &mut edits, &mut plan)?;
            }
            format!("Add {} to the instructions", note.title)
        }
    };
    edits.plan(state, &mut plan)?;
    Ok((plan, title))
}

pub(crate) fn list(home: &Path, state: &State) -> Value {
    let store = Store::read(home, &state.catalog);
    json!({
        "projects": store.folders.iter().map(store::Folder::shown).collect::<Vec<_>>(),
        "problems": store.problems,
        "off": store.off,
        "harnesses": promote::targets(home, &state.catalog),
    })
}
