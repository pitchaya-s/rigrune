//! Inspect native documents and prepare reviewed edits.
pub(crate) mod delete;
pub(crate) mod entry;
pub(crate) mod instructions;
mod paths;
mod settings;
pub(crate) mod translate;
pub(crate) use paths::{
    LIBRARY, LIBRARY_READER, destination, discover, discover_library, native_readers, owner,
};

use crate::{
    State,
    deploy::{Operation, Plan, hash},
    inventory::{Inventory, read_text},
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Files that hold sign-in and account state next to settings.
fn private(path: &Path) -> bool {
    path.ends_with(".claude.json")
}

/// The file behind a resource. `private` allows files with account state,
/// which RigRune shows read-only.
pub fn locate(inv: &Inventory, id: &str, private: bool) -> Result<PathBuf> {
    let item = inv
        .items
        .iter()
        .find(|item| item.id == id)
        .context("Resource unavailable")?;
    let path = match item.kind {
        "Skill" => item.path.join("SKILL.md"),
        "MCP" if self::private(&item.path) && !private => {
            anyhow::bail!(
                "This file contains private account state. \
                 To view it here, turn on Settings → Editor → Show private files."
            )
        }
        _ => item.path.clone(),
    };
    ensure!(
        path.canonicalize()? == path && path.is_file(),
        "Choose a physical file"
    );
    Ok(path)
}

pub fn external(file: PathBuf) -> Result<Value> {
    let chosen = std::env::var_os("RIGRUNE_EDITOR");
    // Without -t, macOS has no app for some of these files.
    let as_text = crate::system::MACOS && chosen.is_none();
    let editor = chosen.unwrap_or_else(|| crate::system::opener().into());
    let mut child = std::process::Command::new(editor)
        .args(as_text.then_some("-t"))
        .arg(file)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .spawn()
        .context("Set RIGRUNE_EDITOR to a GUI editor executable")?;
    std::thread::spawn(move || child.wait());
    Ok(json!({}))
}

/// Whether RigRune owns the file itself. For hooks it owns only its own
/// entries, so the rest stays editable.
pub(crate) fn managed(state: &State, path: &Path) -> bool {
    state
        .owned
        .get(path)
        .is_some_and(|receipt| !matches!(receipt, crate::deploy::Owned::Hooks { .. }))
}

pub fn configure(
    file: &Path,
    state: &State,
    expected: &str,
    fields: std::collections::BTreeMap<String, String>,
) -> Result<Value> {
    let text = read_text(file)?;
    ensure!(
        hash(&text) == expected,
        "File changed. Reopen before editing."
    );
    ensure!(!managed(state, file), "Managed file");
    crate::mcp::writable(file)?;
    let draft = settings::draft(&state.catalog.schema_path(file), &text, fields)?;
    Ok(json!({"text":draft}))
}

pub fn inspect(path: &Path, state: &State) -> Result<Value> {
    let text = read_text(path)?;
    let editable = !private(path) && !managed(state, path) && crate::mcp::writable(path).is_ok();
    Ok(json!({
        "private": private(path),
        "path": path,
        "revision": hash(&text),
        "text": text,
        "editable": editable,
        "fields": settings::fields(&state.catalog.schema_path(path), &text),
    }))
}

pub fn edit(path: PathBuf, state: &State, expected: String, text: String) -> Result<Plan> {
    ensure!(!private(&path), "RigRune shows this file read-only");
    write(path, state, expected, text)
}

/// The resource and its physical file, for entry views.
fn item<'a>(inv: &'a Inventory, id: &str) -> Result<(&'a crate::inventory::Resource, PathBuf)> {
    let item = inv
        .items
        .iter()
        .find(|item| item.id == id && matches!(item.kind, "MCP" | "Hook"))
        .context("Resource unavailable")?;
    let path = item.path.clone();
    ensure!(
        path.canonicalize()? == path && path.is_file(),
        "Choose a physical file"
    );
    Ok((item, path))
}

/// Only this resource's entry in its file. Entries in private files can be
/// viewed and edited, since the rest of the file stays hidden.
pub fn inspect_entry(inv: &Inventory, id: &str, state: &State) -> Result<Value> {
    let (item, path) = self::item(inv, id)?;
    let text = read_text(&path)?;
    let Some(fragment) = entry::view(item, &text)? else {
        anyhow::bail!("No separate entry for this resource. Open the whole file instead.")
    };
    let editable =
        item.kind == "MCP" && !managed(state, &path) && crate::mcp::writable(&path).is_ok();
    Ok(json!({
        "entry": true,
        "private": private(&path),
        "path": path,
        "revision": hash(&text),
        "text": fragment,
        "editable": editable,
        "fields": [],
    }))
}

pub fn edit_entry(
    inv: &Inventory,
    id: &str,
    state: &State,
    expected: String,
    fragment: String,
) -> Result<Plan> {
    let (item, path) = self::item(inv, id)?;
    let text = read_text(&path)?;
    ensure!(
        hash(&text) == expected,
        "File changed. Reopen and compare before saving."
    );
    ensure!(fragment.len() <= 2_000_000, "Expected text under 2 MB");
    let full = entry::splice(item, &text, &fragment)?;
    let mut plan = write(path, state, expected, full)?;
    plan.changes = vec![format!("Edit {} in {}", item.name, item.path.display())];
    Ok(plan)
}

fn write(path: PathBuf, state: &State, expected: String, text: String) -> Result<Plan> {
    ensure!(
        !managed(state, &path),
        "Remove the deployments that use this file before editing it"
    );
    // Keep the receipt for RigRune's hook entries in this file.
    let after = state.owned.get(&path).cloned();
    crate::mcp::writable(&path)?;
    ensure!(
        text.len() <= 2_000_000 && !text.contains('\0'),
        "Expected text under 2 MB"
    );
    ensure!(
        hash(read_text(&path)?) == expected,
        "File changed. Reopen and compare before saving."
    );
    match path.extension().and_then(|s| s.to_str()) {
        Some("json" | "jsonc" | "hook") => {
            crate::mcp::unique_json(&text)?;
        }
        Some("toml") => {
            crate::mcp::toml_table(&text)?;
        }
        _ => (),
    }
    Ok(Plan {
        review: hash(serde_json::to_vec(&(
            &path,
            &text,
            &expected,
            state.version,
        ))?),
        changes: vec![format!("Edit {}", path.display())],
        next: state.assignments.clone(),
        operations: vec![Operation::Write {
            path,
            expected: Some(expected),
            body: Some(text),
            after,
        }],
        ..Default::default()
    })
}
