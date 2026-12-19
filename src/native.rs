//! Inspect native documents and prepare reviewed edits.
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

pub fn locate(inv: &Inventory, id: &str) -> Result<PathBuf> {
    let item = inv
        .items
        .iter()
        .find(|item| item.id == id)
        .context("Resource unavailable")?;
    let path = match item.kind {
        "Skill" => item.path.join("SKILL.md"),
        "MCP" if item.path.ends_with(".claude.json") => {
            anyhow::bail!("This file contains private account state. Use your local editor.")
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
    let editor = std::env::var_os("RIGRUNE_EDITOR")
        .unwrap_or_else(|| crate::system::tool("xdg-open").into());
    let mut child = std::process::Command::new(editor)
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
fn managed(state: &State, path: &Path) -> bool {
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
    let editable = !managed(state, path) && crate::mcp::writable(path).is_ok();
    Ok(json!({
        "path": path,
        "revision": hash(&text),
        "text": text,
        "editable": editable,
        "fields": settings::fields(&state.catalog.schema_path(path), &text),
    }))
}

pub fn edit(path: PathBuf, state: &State, expected: String, text: String) -> Result<Plan> {
    ensure!(
        !managed(state, &path),
        "Remove managed assignments before editing this file"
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
            ensure!(toml::from_str::<toml::Table>(&text).is_ok(), "Invalid TOML");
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
        blocked: vec![],
        next: state.assignments.clone(),
        sharing: None,
        operations: vec![Operation::Write {
            path,
            expected: Some(expected),
            body: Some(text),
            after,
        }],
    })
}
