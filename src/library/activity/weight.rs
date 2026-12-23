//! What each harness loads before the first message. Skills, agents and
//! commands contribute their listing. Instructions and rules that always
//! apply contribute their full text.
use crate::{
    inventory::{Resource, read_text},
    native::{instructions, translate},
};
use serde_json::{Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

/// Claude Code cuts a skill's listing here.
const CLAUDE_LISTING: usize = 1536;

pub(super) fn document(item: &Resource) -> PathBuf {
    match item.kind {
        "Skill" => item.path.join("SKILL.md"),
        _ => item.path.clone(),
    }
}

pub(super) fn text(item: &Resource) -> String {
    if !matches!(
        item.kind,
        "Skill" | "Agent" | "Command" | "Rule" | instructions::KIND
    ) {
        return String::new();
    }
    read_text(&document(item)).unwrap_or_default()
}

pub(super) fn fields(item: &Resource, text: &str) -> Map<String, Value> {
    translate::fields(&document(item), text)
}

/// About four characters a token for Latin text and one for most others.
fn estimate(chars: impl Iterator<Item = char>) -> u64 {
    let (mut narrow, mut wide) = (0u64, 0u64);
    for c in chars {
        if c.is_ascii() {
            narrow += 1;
        } else {
            wide += 1;
        }
    }
    narrow.div_ceil(4) + wide
}

fn whole(path: &Path, text: &str, depth: u8, seen: &mut BTreeSet<PathBuf>) -> u64 {
    let mut total = estimate(text.chars());
    let Some(dir) = path.parent().filter(|_| depth > 0) else {
        return total;
    };
    for rel in instructions::imports(text) {
        if let Ok(file) = dir.join(rel).canonicalize()
            && file.is_file()
            && seen.insert(file.clone())
            && let Ok(text) = read_text(&file)
        {
            total += whole(&file, &text, depth - 1, seen);
        }
    }
    total
}

/// Estimated tokens for each harness that loads something from this item.
pub(super) fn tokens(
    home: &Path,
    item: &Resource,
    text: &str,
    fields: &Map<String, Value>,
) -> BTreeMap<&'static str, u64> {
    if text.is_empty() {
        return BTreeMap::new();
    }
    let field = |key: &str| fields.get(key).and_then(Value::as_str).unwrap_or_default();
    let on = |key: &str| match fields.get(key) {
        Some(Value::Bool(v)) => *v,
        Some(Value::String(v)) => v == "true",
        _ => false,
    };
    let name = match field("name") {
        "" => item
            .path
            .file_stem()
            .and_then(|n| n.to_str())
            .unwrap_or_default(),
        name => name,
    };
    let listing = |description: &str| estimate(name.chars().chain(description.chars()));
    let place = item
        .path
        .strip_prefix(home)
        .unwrap_or(&item.path)
        .to_string_lossy();
    item.readers
        .iter()
        .filter_map(|&harness| {
            let count = match (item.kind, harness) {
                ("Skill" | "Command", "Claude Code") => {
                    if on("disable-model-invocation") {
                        return None;
                    }
                    let when = field("description")
                        .chars()
                        .chain(field("when_to_use").chars());
                    estimate(name.chars().chain(when.take(CLAUDE_LISTING)))
                }
                // Codex lists names and locations since 0.176.
                ("Skill", "Codex") => listing(&place),
                ("Skill", _) => listing(field("description")),
                ("Agent", _) => listing(field("description")),
                // People start commands in the other harnesses.
                ("Command", _) => return None,
                ("Rule", "Codex") => return None,
                ("Rule", "Cursor") if item.path.extension().is_some_and(|e| e == "mdc") => {
                    if on("alwaysApply") {
                        estimate(text.chars())
                    } else if field("description").is_empty() {
                        return None;
                    } else {
                        listing(field("description"))
                    }
                }
                ("Rule", "Kiro") if !matches!(field("inclusion"), "" | "always") => return None,
                ("Rule", "GitHub Copilot") if field("applyTo") != "**" => return None,
                // Rules for certain paths load once a matching file is open.
                ("Rule", _) if fields.contains_key("paths") => return None,
                ("Rule", _) => estimate(text.chars()),
                (_, "Claude Code") => whole(&item.path, text, 4, &mut BTreeSet::new()),
                (_, _) => estimate(text.chars()),
            };
            // Resources outside every harness folder load nothing.
            (count > 0 && !matches!(harness, "Library" | "Local folder"))
                .then_some((harness, count))
        })
        .collect()
}
