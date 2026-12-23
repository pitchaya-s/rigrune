//! Bounded file reads and MCP configuration discovery.
use super::{Inventory, Resource};
use anyhow::{Result, bail, ensure};
use rustix::fs::{Mode, OFlags, open};
use serde_json::Value;
use std::{collections::BTreeMap, fs, io::Read, path::Path};

pub fn read_text(path: &Path) -> Result<String> {
    Ok(String::from_utf8(read_bytes(path)?)?)
}

pub(crate) fn read_bytes(path: &Path) -> Result<Vec<u8>> {
    ensure!(
        fs::symlink_metadata(path)?.is_file(),
        "expected a regular file"
    );
    let fd = open(
        path,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK,
        Mode::empty(),
    )?;
    let file = fs::File::from(fd);
    ensure!(file.metadata()?.is_file(), "unsupported file");
    let mut text = Vec::new();
    file.take(2_000_001).read_to_end(&mut text)?;
    ensure!(text.len() <= 2_000_000, "file exceeds 2 MB");
    Ok(text)
}

pub fn parse_config(path: &Path) -> Result<Value> {
    let text = read_text(path).map_err(|_| anyhow::anyhow!("unreadable or oversized config"))?;
    parse_text(path, &text)
}

/// Parse config text as the file at `path` would be parsed.
pub fn parse_text(path: &Path, text: &str) -> Result<Value> {
    let text = text.to_owned();
    let invalid = || anyhow::anyhow!("cannot parse configuration");
    if path.extension().is_some_and(|s| s == "toml") {
        let doc = crate::mcp::toml_table(&text)?;
        return serde_json::to_value(doc).map_err(|_| invalid());
    }
    if crate::mcp::blank_json(&text) {
        return Ok(Value::Object(Default::default()));
    }
    crate::mcp::unique_json(&text)?;
    jsonc_parser::parse_to_serde_value(&text, &Default::default())
        .map_err(|_| invalid())?
        .ok_or_else(invalid)
}

impl Inventory {
    pub(super) fn servers(
        &mut self,
        path: &Path,
        scope: &str,
        h: &'static str,
        key: &str,
    ) -> Result<()> {
        if !path.try_exists()? {
            return Ok(());
        }
        ensure!(path.canonicalize()? == path, super::LINKED);
        let doc = parse_config(path)?;
        let Some(map) = doc.get(key) else {
            return Ok(());
        };
        let Some(map) = map.as_object() else {
            bail!("invalid MCP table")
        };
        for (name, server) in servers_in(map, key) {
            self.items.push(Resource {
                links: vec![],
                locations: BTreeMap::new(),
                id: format!("mcp:{}#{name}", path.display()),
                name: name.clone(),
                kind: "MCP",
                path: path.to_owned(),
                readers: mcp_readers(h, scope == "Project"),
                scope: scope.to_string(),
                description: String::new(),
                server: Some(server.clone()),
                hook: None,
            })
        }
        Ok(())
    }
}

/// Whether a member of OpenCode's `mcp` table is one of OpenCode 2's
/// `servers` or `timeout` tables rather than a server with that name.
pub(crate) fn container(name: &str, value: &Value) -> bool {
    matches!(name, "servers" | "timeout")
        && !value.as_object().is_some_and(|m| {
            ["type", "command", "url"]
                .iter()
                .any(|k| m.contains_key(*k))
        })
}

/// Servers in a harness's MCP table.
/// OpenCode 2 nests them under `mcp.servers` and accepts both layouts.
fn servers_in<'a>(
    map: &'a serde_json::Map<String, Value>,
    key: &str,
) -> Vec<(&'a String, &'a Value)> {
    let mut found = vec![];
    for (name, server) in map {
        if key == "mcp" && container(name, server) {
            if name == "servers"
                && let Some(nested) = server.as_object()
            {
                found.extend(nested.iter().filter(|(_, v)| v.is_object()));
            }
            continue;
        }
        if server.is_object() {
            found.push((name, server));
        }
    }
    found
}

pub(super) fn mcp_readers(h: &'static str, project: bool) -> Vec<&'static str> {
    match h {
        "Claude Code" if project => vec![h, "Copilot CLI", "Grok"],
        "Claude Code" | "Cursor" => vec![h, "Grok"],
        _ => vec![h],
    }
}
