//! What differs between two versions of one resource, file by file. Values
//! that can hold credentials are named but never shown.
use super::existing::skill_files;
use crate::inventory::{Resource, read_text};
use anyhow::Result;
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

#[derive(Clone, Serialize)]
pub struct Difference {
    /// Empty when the resource is a single file.
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    /// Shown instead of the text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<&'static str>,
}

const FILES: usize = 50;
const BYTES: usize = 200_000;

impl Difference {
    pub fn new(path: String, before: Option<String>, after: Option<String>) -> Self {
        let long = |text: &Option<String>| text.as_ref().is_some_and(|t| t.len() > BYTES);
        if long(&before) || long(&after) {
            return Self::long(path);
        }
        Self {
            path,
            before,
            after,
            note: None,
        }
    }

    pub fn long(path: String) -> Self {
        Self::noted(path, "Too long to show")
    }

    /// Binary files and other encodings have no text to compare.
    pub fn unreadable(path: String) -> Self {
        Self::noted(path, "Binary file")
    }

    fn noted(path: String, note: &'static str) -> Self {
        Self {
            path,
            before: None,
            after: None,
            note: Some(note),
        }
    }
}

pub fn texts(before: String, after: String) -> Vec<Difference> {
    if before == after {
        return vec![];
    }
    vec![Difference::new(String::new(), Some(before), Some(after))]
}

/// Files that differ between two skill folders.
pub fn skills(before: &Path, after: &Path) -> Result<Vec<Difference>> {
    let (old, new) = (skill_files(before)?, skill_files(after)?);
    let mut found = vec![];
    for path in old
        .keys()
        .chain(new.keys().filter(|p| !old.contains_key(*p)))
        .filter(|p| old.get(*p) != new.get(*p))
    {
        let name = path.display().to_string();
        let note = |note| Difference::noted(name.clone(), note);
        if found.len() == FILES {
            found.push(note("More files differ"));
            break;
        }
        let read = |root: &Path, files: &BTreeMap<PathBuf, _>| {
            files
                .contains_key(path)
                .then(|| read_text(&root.join(path)))
                .transpose()
        };
        found.push(match (read(before, &old), read(after, &new)) {
            (Ok(a), Ok(b)) if a == b => note("Only the executable permission differs"),
            (Ok(a), Ok(b)) => Difference::new(name.clone(), a, b),
            _ if !old.contains_key(path) => note("Only in the new version"),
            _ if !new.contains_key(path) => note("Only in the existing version"),
            _ => Difference::unreadable(name),
        });
    }
    Ok(found)
}

/// Hide environment values and headers, but say when they differ.
fn masked(server: &Value, other: &Value) -> Value {
    let mut shown = server.clone();
    for key in ["env", "environment", "headers", "http_headers"] {
        let Some(values) = shown.get_mut(key).and_then(Value::as_object_mut) else {
            continue;
        };
        let theirs = ["env", "environment", "headers", "http_headers"]
            .iter()
            .find_map(|key| other.get(key)?.as_object());
        for (name, value) in values.iter_mut() {
            let differs = theirs
                .and_then(|map| map.get(name))
                .is_some_and(|theirs| theirs != value);
            *value = json!(if differs {
                "(hidden, different value)"
            } else {
                "(hidden)"
            });
        }
    }
    shown
}

pub fn servers(before: &Value, after: &Value) -> Vec<Difference> {
    // Harnesses write the same server in their own shapes. Compare what runs.
    let shape = |server: &Value| {
        crate::mcp::launch(server).map_or_else(
            |_| server.clone(),
            |(config, extras)| {
                let mut all: Map<String, Value> = config.as_object().cloned().unwrap_or_default();
                all.extend(extras);
                Value::Object(all)
            },
        )
    };
    let (before, after) = (shape(before), shape(after));
    let text = |a: &Value, b: &Value| serde_json::to_string_pretty(&masked(a, b));
    match (text(&before, &after), text(&after, &before)) {
        (Ok(a), Ok(b)) => texts(a, b),
        _ => vec![],
    }
}

/// `after` replaces `before`.
pub fn resources(before: &Resource, after: &Resource) -> Result<Vec<Difference>> {
    if let (Some(a), Some(b)) = (&before.server, &after.server) {
        return Ok(servers(a, b));
    }
    if before.kind == "Skill" && after.kind == "Skill" {
        return skills(&before.path, &after.path);
    }
    Ok(texts(read_text(&before.path)?, read_text(&after.path)?))
}
