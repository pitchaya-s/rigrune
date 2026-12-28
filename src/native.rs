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
    inventory::{Inventory, links, read_settings},
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Files that hold sign-in and account state next to settings.
fn private(path: &Path) -> bool {
    let named = |path: &Path| path.ends_with(".claude.json");
    named(path) || links::resolve(path).is_ok_and(|real| named(&real))
}

/// Whether a resource's file is where its path says, or behind a link that
/// the scan followed.
fn reachable(inv: &Inventory, path: &Path) -> Result<bool> {
    let real = path.canonicalize()?;
    Ok(real.is_file() && (real == path || inv.linked.get(path) == Some(&real)))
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
                 To view it here, turn on Settings → Privacy → Show private files."
            )
        }
        _ => item.path.clone(),
    };
    ensure!(reachable(inv, &path)?, "Choose a physical file");
    Ok(path)
}

pub fn external(file: PathBuf) -> Result<Value> {
    let chosen = std::env::var_os("RIGRUNE_EDITOR");
    // Without -t, macOS has no app for some of these files.
    let as_text = crate::system::MACOS && chosen.is_none();
    let editor = chosen.unwrap_or_else(|| crate::system::opener().into());
    let mut child = std::process::Command::new(&editor)
        .args(as_text.then_some("-t"))
        // Some editors replace a link instead of the file it leads to.
        .arg(links::resolve(&file)?)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .spawn()
        .with_context(|| {
            format!(
                "Can't run {}. Set RIGRUNE_EDITOR to the program of an editor with a window",
                editor.display()
            )
        })?;
    // It fails right away without an app for the file. An editor may stay.
    for _ in 0..50 {
        if let Some(status) = child.try_wait()? {
            ensure!(
                status.success(),
                "No app opened it. Set RIGRUNE_EDITOR to the program of an editor with a window"
            );
            return Ok(json!({}));
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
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
    let text = read_settings(file)?;
    ensure!(
        hash(&text) == expected,
        "File changed. Reopen before editing."
    );
    ensure!(!managed(state, file), "Managed file");
    crate::mcp::writable(&links::resolve(file)?)?;
    let draft = settings::draft(&state.catalog.schema_path(file), &text, fields)?;
    Ok(json!({"text":draft}))
}

pub fn inspect(path: &Path, state: &State) -> Result<Value> {
    let text = read_settings(path)?;
    let real = links::resolve(path)?;
    let editable = !private(path) && !managed(state, path) && crate::mcp::writable(&real).is_ok();
    Ok(json!({
        "private": private(path),
        "path": path,
        "linked": (real != path).then_some(&real),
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
    ensure!(reachable(inv, &path)?, "Choose a physical file");
    Ok((item, path))
}

/// Only this resource's entry in its file. Entries in private files can be
/// viewed and edited, since the rest of the file stays hidden.
pub fn inspect_entry(inv: &Inventory, id: &str, state: &State) -> Result<Value> {
    let (item, path) = self::item(inv, id)?;
    let text = read_settings(&path)?;
    // One that is turned off is only in the backup.
    let off = item.scope == "Paused";
    let kept = off.then(|| crate::mcp::kept(state, &path)).flatten();
    let Some(fragment) = entry::view(item, kept.as_ref().unwrap_or(&text))? else {
        ensure!(
            !off,
            "This server is turned off in {}, and RigRune's backup of it is gone. Add it again",
            path.display()
        );
        anyhow::bail!("No separate entry for this resource. Open the whole file instead.")
    };
    let real = links::resolve(&path)?;
    let editable =
        item.kind == "MCP" && !managed(state, &path) && crate::mcp::writable(&real).is_ok();
    Ok(json!({
        "entry": true,
        "off": off,
        "private": private(&path),
        "path": path,
        "linked": (real != path).then_some(&real),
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
    let text = read_settings(&path)?;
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

/// Plan new text for a file that a harness and RigRune both write. Returns
/// what the review has to cover.
pub(crate) fn rewrite(
    plan: &mut Plan,
    state: &State,
    path: PathBuf,
    old: Option<String>,
    new: Option<String>,
) -> Result<Value> {
    let real = links::target(&state.catalog, &path).with_context(|| path.display().to_string())?;
    if let Some(real) = &real {
        plan.changes.push(links::note(&path, real));
    }
    if let (Some(receipt), Some(old), Some(new)) = (state.owned.get(&path), &old, &new) {
        ensure!(
            !crate::mcp::intact(&path, old, receipt) || crate::mcp::intact(&path, new, receipt),
            "{} holds deployments that this edit would disturb. Update them first",
            path.display()
        );
    }
    let path = real.unwrap_or(path);
    if old.is_some() {
        crate::mcp::writable(&path).with_context(|| path.display().to_string())?;
    }
    let expected = old.as_ref().map(hash);
    let covers = json!([path, expected, new]);
    plan.operations.push(Operation::Put {
        path,
        expected,
        body: new.map(String::into_bytes),
    });
    Ok(covers)
}

fn write(path: PathBuf, state: &State, expected: String, text: String) -> Result<Plan> {
    ensure!(
        !managed(state, &path),
        "Remove the deployments that use this file before editing it"
    );
    // Keep the receipt for RigRune's hook entries in this file.
    let after = state.owned.get(&path).cloned();
    crate::mcp::writable(&links::resolve(&path)?)?;
    ensure!(
        text.len() <= 2_000_000 && !text.contains('\0'),
        "Expected text under 2 MB"
    );
    ensure!(
        hash(read_settings(&path)?) == expected,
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
