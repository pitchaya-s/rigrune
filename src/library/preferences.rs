//! Per-device preferences shared by the desktop and CLI. These never travel
//! to an SSH peer, and are independent of the catalog revision.
use super::*;
use serde_json::Map;
use std::{fs, io::Write, os::unix::fs::DirBuilderExt};

fn valid(key: &str, v: &Value) -> bool {
    let choice = |values: &[&str]| v.as_str().is_some_and(|s| values.contains(&s));
    let list = |test: fn(&Value) -> bool| v.as_array().is_some_and(|items| items.iter().all(test));
    let positive = |n: &Value| n.as_f64().is_some_and(|n| n >= 0.);
    match key {
        "theme" => choice(&["light", "dark", "system"]),
        "accent" => choice(&["Blue", "Rose", "Violet", "Teal"]),
        "motion" => choice(&["system", "off", "subtle", "full"]),
        "editor:fontSize" => matches!(v.as_u64(), Some(12 | 14 | 16 | 18)),
        "discover:sort" => choice(&["", "name", "publisher", "installs"]),
        "discover:view" | "deploy:view" => choice(&["grid", "list"]),
        "sidebar:sort" => choice(&["name", "size", "used", "custom"]),
        "deploy:group" => choice(&["collection", "location"]),
        "discover:relatedCount" => v.as_u64().is_some_and(|n| n > 0 && n <= 9007199254740991),
        "sidebar:closed-sections" => {
            list(|s| matches!(s.as_str(), Some("Library" | "Pinned" | "Collections")))
        }
        "sidebar:counts"
        | "editor:wrap"
        | "editor:private"
        | "library:details"
        | "library:compact"
        | "library:confirm-delete"
        | "secrets:hide"
        | "sessions:search"
        | "suggestions:update"
        | "discover:hideOwned"
        | "discover:skills.sh"
        | "discover:skillsmp"
        | "discover:agentskills"
        | "discover:aitmpl"
        | "discover:claudeskills"
        | "discover:mcpRegistry"
        | "discover:copilot"
        | "discover:plugins"
        | "discover:githubMcp"
        | "discover:docker"
        | "accounts:details"
        | "accounts:switching" => v.is_boolean(),
        "usage:interval" => choice(&["Daily", "Weekly"]),
        "usage:budget" => positive(v),
        "usage:threshold" => v.as_f64().is_some_and(|n| n > 0. && n <= 100.),
        "usage:prices" => v.as_object().is_some_and(|prices| {
            prices.values().all(|p| {
                ["input", "output", "cached"]
                    .iter()
                    .all(|&field| positive(&p[field]))
            })
        }),
        "deploy:place" => v.is_string(),
        "deploy:suggestions" => choice(&["few", "normal", "many"]),
        "harness:order"
        | "sidebar:closed-folders"
        | "deploy:hidden-harnesses"
        | "deploy:where"
        | "deploy:hidden-collections" => list(Value::is_string),
        "accounts:local-identities" => list(|x| x["tool"].is_string() && x["name"].is_string()),
        "machines" => list(|m| {
            m["alias"].as_str().is_some_and(|s| !s.is_empty())
                && m["identity"]
                    .as_str()
                    .is_some_and(|id| id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit()))
        }),
        "library:column-widths"
        | "mcp:column-widths"
        | "memory:column-widths"
        | "sessions:column-widths" => v
            .as_array()
            .is_some_and(|a| a.len() == 2 && a.iter().all(positive)),
        "resource:icon-colors-by-type" | "deploy:ask" | "library:test-models" => v.is_object(),
        _ if key.starts_with("account:identity-label:") || key.starts_with("account:label:") => {
            v.is_string()
        }
        _ if key.starts_with("pending:") => v.is_string(),
        _ if key.starts_with("baseline:") || key.starts_with("offline:") => v.is_object(),
        _ => false,
    }
}

impl Library {
    /// Whether to take secrets out of what a server wrote, and point them out
    /// in what someone shares.
    pub(crate) fn hides_secrets(&self) -> Result<bool> {
        Ok(self.preferences(None)?["secrets:hide"] != false)
    }
    pub(crate) fn preferences(&self, changes: Option<Map<String, Value>>) -> Result<Value> {
        let path = self.root.join("preferences.json");
        if changes.is_none() && !path.try_exists()? {
            return Ok(json!({}));
        }
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.root)?;
        ensure!(
            self.root.canonicalize()? == self.root,
            "Linked state directory"
        );
        let lock = fs::File::open(&self.root)?;
        lock.lock()?;
        let mut saved: Map<String, Value> = if path.try_exists()? {
            ensure!(
                path.symlink_metadata()?.is_file(),
                "Invalid preferences file"
            );
            serde_json::from_slice(&fs::read(&path)?)?
        } else {
            Map::new()
        };
        if let Some(changes) = changes {
            let forget = changes.get("sessions:search") == Some(&json!(false));
            for (key, value) in changes {
                if value.is_null() {
                    saved.remove(&key);
                } else {
                    ensure!(
                        valid(&key, &value),
                        "Unknown preference or invalid value for {key}"
                    );
                    saved.insert(key, value);
                }
            }
            let mut file = tempfile::NamedTempFile::new_in(&self.root)?;
            serde_json::to_writer_pretty(&mut file, &saved)?;
            file.flush()?;
            file.as_file().sync_all()?;
            file.persist(path)?;
            lock.sync_all()?;
            if forget {
                super::sessions::forget(&self.root)?;
            }
        }
        Ok(Value::Object(saved))
    }
}
