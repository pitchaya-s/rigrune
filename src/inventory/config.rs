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
    read_up_to(path, 2_000_000)
}

pub(crate) fn read_up_to(path: &Path, limit: u64) -> Result<Vec<u8>> {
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
    let meta = file.metadata()?;
    ensure!(meta.is_file(), "unsupported file");
    // With room for all of it, one read is enough.
    let mut text = Vec::with_capacity(meta.len().min(limit) as usize + 64);
    file.take(limit + 1).read_to_end(&mut text)?;
    ensure!(
        text.len() as u64 <= limit,
        "file exceeds {} MB",
        limit / 1_000_000
    );
    Ok(text)
}

pub fn parse_config(path: &Path) -> Result<Value> {
    let text = super::links::read_settings(path)
        .map_err(|_| anyhow::anyhow!("unreadable or oversized config"))?;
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
    crate::jsonc::value(&text)
        .map_err(|_| invalid())?
        .ok_or_else(invalid)
}

impl Inventory {
    /// Whether to read a settings file, or why not. Remembers where a link
    /// leads, for the reviews and details that name it.
    pub(crate) fn follow(&mut self, catalog: &crate::Catalog, path: &Path) -> Result<()> {
        if let Some(real) = super::links::target(catalog, path)? {
            self.linked.insert(path.to_owned(), real);
        }
        Ok(())
    }

    pub(super) fn servers(
        &mut self,
        catalog: &crate::Catalog,
        path: &Path,
        scope: &str,
        h: &'static str,
        key: &str,
    ) -> Result<()> {
        if !path.try_exists()? {
            return Ok(());
        }
        self.follow(catalog, path)?;
        self.settings.insert(path.to_owned(), h);
        let mut doc = parse_config(path)?;
        let plugin = h == crate::native::LIBRARY_READER;
        if plugin {
            plugin_paths(&mut doc, path);
        }
        let Some(map) = doc.get(key).or_else(|| unwrapped(&doc).filter(|_| plugin)) else {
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

/// The servers in a plugin's `.mcp.json`. Many plugins list them without the
/// `mcpServers` key around them.
fn unwrapped(doc: &Value) -> Option<&Value> {
    let map = doc.as_object()?;
    let server = |value: &Value| value.get("command").is_some() || value.get("url").is_some();
    (!map.is_empty() && map.values().all(server)).then_some(doc)
}

/// Claude Code tells the servers of an installed plugin where it is. A folder
/// in the library is that place for its own servers.
pub(crate) fn plugin_paths(value: &mut Value, file: &Path) {
    match value {
        Value::String(text) if text.contains("${CLAUDE_PLUGIN_ROOT}") => {
            if let Some(root) = file.parent().and_then(Path::to_str) {
                *text = text.replace("${CLAUDE_PLUGIN_ROOT}", root);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|v| plugin_paths(v, file)),
        Value::Object(map) => map.values_mut().for_each(|v| plugin_paths(v, file)),
        _ => (),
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
        "Claude Code" if project => vec![h, "GitHub Copilot", "Grok"],
        "Claude Code" | "Cursor" => vec![h, "Grok"],
        _ => vec![h],
    }
}
