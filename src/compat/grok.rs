//! Grok imports from Claude Code and Cursor independently for each resource type.
use super::{GROK, Owned, hash, read_settings};
use anyhow::{Context, Result, bail};
use std::{collections::BTreeSet, path::Path};

// Grok's agents flag controls instruction files. Custom subagents still
// appear in "grok inspect" even with every compatibility flag disabled.
pub(super) const GROK_SOURCES: [(&str, &str, &str); 2] = [
    ("claude", "Claude Code", ".claude/skills"),
    ("cursor", "Cursor", ".cursor/skills"),
];
/// What to do with the settings that stop imports.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Edit {
    Stop,
    Allow,
    /// Take out only what RigRune wrote.
    Release,
}

const GROK_KEYS: [&str; 6] = ["skills", "hooks", "agents", "rules", "mcps", "sessions"];

#[derive(Default)]
pub struct GrokSettings(BTreeSet<(&'static str, &'static str)>);

impl GrokSettings {
    pub fn load(home: &Path) -> Self {
        let mut disabled = BTreeSet::new();
        if let Some(doc) = read_settings(&home.join(GROK))
            .ok()
            .and_then(|text| toml::from_str::<toml::Table>(&text).ok())
        {
            for (tool, owner, _) in GROK_SOURCES {
                for key in GROK_KEYS {
                    if doc
                        .get("compat")
                        .and_then(|c| c.get(tool))
                        .and_then(|t| t.get(key))
                        .and_then(toml::Value::as_bool)
                        == Some(false)
                    {
                        disabled.insert((owner, key));
                    }
                }
            }
        }
        Self(disabled)
    }

    pub(super) fn empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn applied(&self) -> bool {
        self.0.len() == GROK_SOURCES.len() * GROK_KEYS.len()
    }

    pub fn skips(&self, owner: &str, kind: &str) -> bool {
        let key = match kind {
            "Skill" | "Command" => "skills",
            "Hook" => "hooks",
            "Instructions" => "agents",
            "Rule" => "rules",
            "MCP" => "mcps",
            _ => return false,
        };
        self.0.iter().any(|&(h, k)| h == owner && k == key)
    }
}

fn grok_body(text: &str, edit: Edit) -> Result<String> {
    // Never re-enable hooks or servers a user had already disabled.
    // Older versions wrote unmarked skills entries.
    const MARKER: &str = " # RigRune";
    let mut doc: toml_edit::DocumentMut = text.parse().context("Invalid TOML in Grok config")?;
    for (tool, _, _) in GROK_SOURCES {
        if edit == Edit::Stop {
            let compat = doc
                .entry("compat")
                .or_insert(toml_edit::table())
                .as_table_mut()
                .context("Grok compat is not a table")?;
            compat.set_implicit(true);
            let table = compat
                .entry(tool)
                .or_insert(toml_edit::table())
                .as_table_mut()
                .context("Grok compat entry is not a table")?;
            for key in GROK_KEYS {
                if table.get(key).and_then(toml_edit::Item::as_bool) != Some(false) {
                    let mut value = toml_edit::Value::from(false);
                    value.decor_mut().set_suffix(MARKER);
                    table[key] = toml_edit::Item::Value(value);
                }
            }
        } else if let Some(table) = doc
            .get_mut("compat")
            .and_then(|c| c.get_mut(tool))
            .and_then(|t| t.as_table_mut())
        {
            for key in GROK_KEYS {
                if let Some(value) = table.get(key).and_then(toml_edit::Item::as_value)
                    && value.as_bool() == Some(false)
                    && (key == "skills" && edit == Edit::Allow
                        || value.decor().suffix().and_then(|s| s.as_str()) == Some(MARKER))
                {
                    table.remove(key);
                }
            }
            if table.is_empty() {
                doc["compat"].as_table_mut().unwrap().remove(tool);
            }
        }
    }
    if doc
        .get("compat")
        .and_then(|c| c.as_table())
        .is_some_and(|t| t.is_empty())
    {
        doc.remove("compat");
    }
    Ok(doc.to_string())
}

// Grok appends imported MCP servers as a byte range. Edit the surrounding
// config separately so removing the servers later preserves isolation.
pub(super) fn edit_grok(
    path: &std::path::Path,
    text: &str,
    after: &mut Option<Owned>,
    edit: Edit,
) -> Result<String> {
    match after {
        Some(Owned::Patch {
            digest,
            start,
            len,
            created,
            ..
        }) if *digest == hash(text) => {
            let patch = text
                .get(*start..)
                .filter(|p| p.len() == *len)
                .context("Unexpected Grok MCP range")?;
            let mut body = grok_body(&text[..*start], edit)?;
            *start = body.len();
            *created &= body.is_empty();
            body.push_str(patch);
            *digest = hash(&body);
            Ok(body)
        }
        Some(receipt @ Owned::Patch { .. }) => {
            crate::mcp::edit_unmanaged(path, "Grok", receipt, text, |base| grok_body(base, edit))
        }
        Some(Owned::Native { digest, .. }) => {
            let body = grok_body(text, edit)?;
            // Other settings changed too. Leave the digest behind so the
            // next MCP change starts from the file as it is now.
            if *digest == hash(text) {
                *digest = hash(&body);
            }
            Ok(body)
        }
        None => grok_body(text, edit),
        _ => bail!("Grok settings are managed by another deployment"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_hook_and_server_restrictions_survive_switching() {
        let text = "[compat.claude]\nhooks = false # mine\nmcps = false\n";
        assert_eq!(
            grok_body(&grok_body(text, Edit::Stop).unwrap(), Edit::Allow).unwrap(),
            text
        );
        // Lines without RigRune's mark stay when the last deployment goes.
        let text = "[compat.claude]\nskills = false\n";
        assert_eq!(
            grok_body(&grok_body(text, Edit::Stop).unwrap(), Edit::Release).unwrap(),
            text
        );
    }

    #[test]
    fn grok_switch_round_trips() {
        let text = "model = \"x\"\n";
        let off = grok_body(text, Edit::Stop).unwrap();
        assert!(off.contains("[compat.claude]\nskills = false"));
        assert!(off.contains("[compat.cursor]\nskills = false"));
        assert_eq!(grok_body(&off, Edit::Allow).unwrap(), text);
    }
}
