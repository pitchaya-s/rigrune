mod native;
pub(crate) mod shared;
use native::native;
mod definition;
use crate::{
    deploy::{Operation, Owned, hash},
    inventory::read_text,
};
use anyhow::{Context, Result, bail, ensure};
pub use definition::{canonical, launch};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    os::unix::fs::MetadataExt,
    path::Path,
};

pub fn writable(path: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(path)?;
    ensure!(
        meta.is_file()
            && meta.nlink() == 1
            && meta.mode() & 0o7111 == 0
            && meta.uid() == rustix::process::geteuid().as_raw()
            && !meta.permissions().readonly(),
        "Expected a writable, unlinked, non-executable file owned by this account"
    );
    ensure!(
        rustix::fs::listxattr(path, &mut [0u8; 4096][..])? == 0,
        "Extended file attributes require manual editing"
    );
    Ok(())
}

pub fn unique_json(text: &str) -> Result<jsonc_parser::ast::Value<'_>> {
    fn visit(node: &jsonc_parser::ast::Value) -> Result<()> {
        if let Some(obj) = node.as_object() {
            let mut keys = BTreeSet::new();
            for prop in &obj.properties {
                ensure!(keys.insert(prop.name.as_str()), "Duplicate JSON keys");
                visit(&prop.value)?;
            }
        }
        if let Some(array) = node.as_array() {
            for v in &array.elements {
                visit(v)?
            }
        }
        Ok(())
    }
    let value = jsonc_parser::parse_to_ast(
        text,
        &Default::default(),
        &jsonc_parser::ParseOptions {
            allow_loose_object_property_names: false,
            ..Default::default()
        },
    )
    .ok()
    .and_then(|doc| doc.value)
    .context("Invalid JSON or JSONC")?;
    visit(&value)?;
    Ok(value)
}

fn server_key(h: &str) -> &'static str {
    match h {
        "Codex" | "Grok" => "mcp_servers",
        "OpenCode" | "Kilo Code" => "mcp",
        _ => "mcpServers",
    }
}

/// Whether a named server sits in OpenCode 2's `mcp.servers` table.
fn nested(doc: &Value, h: &str, name: &str) -> bool {
    use crate::inventory::container;
    server_key(h) == "mcp"
        && doc["mcp"].get(name).is_none_or(|v| container(name, v))
        && container("servers", &doc["mcp"]["servers"])
        && doc["mcp"]["servers"].get(name).is_some()
}

/// A named server in either OpenCode layout.
fn entry<'a>(doc: &'a Value, h: &str, name: &str) -> Option<&'a Value> {
    if nested(doc, h, name) {
        doc["mcp"]["servers"].get(name)
    } else {
        doc[server_key(h)].get(name)
    }
}

fn insert(
    base: Option<&str>,
    h: &str,
    servers: &BTreeMap<String, Value>,
) -> Result<(String, usize, usize)> {
    let key = server_key(h);
    if key == "mcp_servers" {
        let text = base.unwrap_or("");
        let existing = toml::from_str::<toml::Table>(text)
            .ok()
            .context("Cannot parse TOML")?;
        let mut fragment = String::from("\n");
        for (name, server) in servers {
            ensure!(
                existing
                    .get("mcp_servers")
                    .and_then(|v| v.get(name))
                    .is_none(),
                "Conflicting native MCP name"
            );
            let values = toml::Table::try_from(server).context("Invalid TOML data")?;
            fragment.push_str(&format!(
                "\n[mcp_servers.{}]\n{}",
                serde_json::to_string(name)?,
                toml::to_string(&values)?
            ));
        }
        let result = format!("{text}{fragment}");
        ensure!(
            toml::from_str::<toml::Table>(&result).is_ok(),
            "Cannot safely extend this TOML file"
        );
        return Ok((result, text.len(), fragment.len()));
    }
    let text = base.unwrap_or("{}");
    let value = unique_json(text)?;
    let root = value.as_object().context("Expected an object")?;
    // OpenCode 2 files keep servers in mcp.servers. Add new ones beside them.
    let doc: Value = jsonc_parser::parse_to_serde_value(text, &Default::default())
        .ok()
        .flatten()
        .unwrap_or_default();
    let nested = root
        .get_object(key)
        .and_then(|mcp| mcp.get_object("servers"))
        .filter(|_| key == "mcp" && crate::inventory::container("servers", &doc["mcp"]["servers"]));
    let (parent, addition) = if let Some(map) = nested {
        if let Some(name) = servers.keys().find(|name| map.get(name).is_some()) {
            bail!("MCP server '{name}' already exists. Rename one entry before deploying.");
        }
        (map, serde_json::to_string_pretty(servers)?)
    } else if let Some(obj) = root.get(key) {
        let map = obj.value.as_object().context("Expected a server map")?;
        if let Some(name) = servers.keys().find(|name| map.get(name).is_some()) {
            bail!("MCP server '{name}' already exists. Rename one entry before deploying.");
        }
        (map, serde_json::to_string_pretty(servers)?)
    } else {
        (root, serde_json::to_string_pretty(&json!({(key):servers}))?)
    };
    let at = parent.range.start + 1;
    let mut data = addition[1..addition.len() - 1].trim_end().to_owned();
    data.push_str(if parent.properties.is_empty() {
        "\n"
    } else {
        ",\n"
    });
    let mut result = text.to_owned();
    result.insert_str(at, &data);
    unique_json(&result)?;
    Ok((result, at, data.len()))
}

/// Keep account and project state out of receipts. Only the managed MCP
/// definitions have to match after Claude Code has rewritten its profile.
pub(crate) fn claude_entries_match(
    path: &Path,
    text: &str,
    entries: &BTreeMap<String, String>,
    expected: Option<&str>,
) -> bool {
    let Some(expected) = expected else {
        return false;
    };
    if !path.ends_with(".claude.json") || entries.is_empty() {
        return false;
    }
    let Ok(doc) = crate::inventory::parse_text(path, text) else {
        return false;
    };
    let servers = entries
        .values()
        .filter_map(|name| Some((name, doc["mcpServers"].get(name)?)))
        .collect::<BTreeMap<_, _>>();
    servers.len() == entries.len()
        && serde_json::to_vec(&servers).is_ok_and(|data| hash(data) == expected)
}

fn without_patch(path: &Path, text: &str, receipt: &Owned) -> Result<Option<String>> {
    let Owned::Patch {
        digest,
        start,
        len,
        created,
        entries,
        claude_digest,
        ..
    } = receipt
    else {
        bail!("Expected an MCP deployment")
    };
    if hash(text) == *digest {
        if *created {
            return Ok(None);
        }
        let end = start
            .checked_add(*len)
            .context("Invalid deployment range")?;
        ensure!(text.get(*start..end).is_some(), "Invalid deployment range");
        let mut base = text.to_owned();
        base.replace_range(*start..end, "");
        return Ok(Some(base));
    }
    ensure!(
        claude_entries_match(path, text, entries, claude_digest.as_deref()),
        "File changed outside RigRune"
    );
    // The original byte offsets no longer apply. Remove only verified entries
    // from the current profile, even if RigRune originally created the file.
    let root = jsonc_parser::cst::CstRootNode::parse(text, &Default::default())
        .ok()
        .context("Invalid Claude Code profile")?;
    let servers = root
        .object_value()
        .and_then(|o| o.object_value("mcpServers"))
        .context("Missing server map")?;
    for name in entries.values() {
        servers
            .get(name)
            .context("Missing managed server")?
            .remove();
    }
    let base = root.to_string();
    crate::inventory::parse_text(path, &base)?;
    Ok(Some(base))
}

/// Edit entries beside a deployment. Reinsert the managed servers so their
/// byte range still describes exactly what a later undeploy should remove.
pub(crate) fn edit_unmanaged(
    path: &Path,
    harness: &str,
    receipt: &mut Owned,
    text: &str,
    edit: impl FnOnce(&str) -> Result<String>,
) -> Result<String> {
    let base = if matches!(receipt, Owned::Patch { .. }) {
        without_patch(path, text, receipt)?
    } else {
        None
    };
    let (body, hooks) = match receipt {
        Owned::Hooks { entries, .. } => (edit(text)?, entries),
        Owned::Patch {
            digest,
            start,
            len,
            created,
            entries,
            hooks,
            ..
        } => {
            let doc = crate::inventory::parse_text(path, text)?;
            let mut servers = BTreeMap::new();
            for name in entries.values() {
                let server = entry(&doc, harness, name).context("Missing deployed server")?;
                servers.insert(name.clone(), server.clone());
            }
            let edited = edit(&base.context("No unmanaged entries")?)?;
            *created = false;
            let (body, offset, size) = insert(Some(&edited), harness, &servers)?;
            ensure!(body.len() <= 2_000_000, "Result exceeds 2 MB");
            *start = offset;
            *len = size;
            *digest = hash(&body);
            (body, hooks)
        }
        _ => bail!("Remove the deployment before editing this managed file"),
    };
    if !hooks.is_empty() {
        let written = hooks.values().flatten().cloned().collect::<Vec<_>>();
        ensure!(
            crate::hooks::contains(&body, &written),
            "Cannot preserve deployed hooks"
        );
    }
    Ok(body)
}

pub struct Change {
    pub op: Option<Operation>,
    pub fingerprints: Vec<String>,
    pub message: String,
}

pub fn reconcile(
    path: &Path,
    h: &str,
    receipt: Option<&Owned>,
    claims: BTreeSet<&String>,
    render: &shared::Render,
) -> Result<Change> {
    let current = match fs::symlink_metadata(path) {
        Ok(_) => {
            writable(path)?;
            Some(read_text(path)?)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    let (hook_claims, claims): (BTreeSet<&String>, BTreeSet<&String>) =
        claims.into_iter().partition(|id| id.starts_with("hook:"));
    if render.direct(path).next().is_some()
        || matches!(receipt, Some(Owned::Native { .. }))
        || claims.iter().any(|id| {
            render
                .inventory
                .items
                .iter()
                .any(|item| item.id == **id && item.path == path)
        })
    {
        ensure!(
            hook_claims.is_empty(),
            "Hooks cannot share a file with MCP entries managed where they are"
        );
        ensure!(
            render.replacing.is_empty(),
            "RigRune manages other servers in this file where they are. Keep the existing entry"
        );
        return native(path, h, receipt, claims, render);
    }
    let digest = current.as_ref().map(hash);
    let mut fingerprints = vec![digest.clone().unwrap_or_default()];
    let mut original = current.clone();
    let mut servers = BTreeMap::new();
    let mut names = BTreeMap::new();
    let mut owned_hooks = BTreeMap::new();
    let mut created_hooks = false;
    let mut had_servers = false;
    if let Some(receipt) = receipt {
        match receipt {
            Owned::Patch { entries, hooks, .. } => {
                let text = current.as_deref().context("Missing file")?;
                original = without_patch(path, text, receipt)?;
                let doc = crate::inventory::parse_text(path, text)?;
                had_servers = !entries.is_empty();
                for (id, name) in entries {
                    if claims.contains(id) && !render.changing(id) {
                        let prior = entry(&doc, h, name).context("Missing owned entry")?;
                        servers.insert(name.clone(), prior.clone());
                        names.insert(id.clone(), name.clone());
                    }
                }
                owned_hooks = hooks.clone();
            }
            Owned::Hooks { created, entries } => {
                owned_hooks = entries.clone();
                created_hooks = *created;
            }
            Owned::Document(_) => original = None,
            _ => bail!("Conflicting ownership"),
        }
    }
    if let Some(first) = render.replacing.first() {
        let text = original.as_deref().context("Missing file")?;
        ensure!(first.path == path, "Entry moved to another file");
        original = Some(crate::native::delete::remove_entries(
            text,
            &render.replacing,
        )?);
    }
    // Hook entries come out wherever they are now. The harness may have
    // edited the rest of the file.
    if let Some(text) = &original
        && !owned_hooks.is_empty()
    {
        let written = owned_hooks.values().flatten().cloned().collect::<Vec<_>>();
        let rest = crate::hooks::remove(text, &written)?;
        original = (!(created_hooks && crate::hooks::empty(&rest))).then_some(rest);
    }
    let mut hooks = BTreeMap::new();
    for id in &hook_claims {
        // A sharing review must never refresh unrelated hook commands.
        let entries = match render
            .inventory
            .items
            .iter()
            .find(|r| render.change.is_none() && r.id == **id)
        {
            Some(item) => crate::hooks::render_item(item, h)?.entries,
            // Keep the reviewed version while its source is offline.
            None => owned_hooks
                .get(*id)
                .cloned()
                .context("Hook source missing")?,
        };
        hooks.insert((*id).clone(), entries);
    }
    let has_hooks = !hooks.is_empty() || !owned_hooks.is_empty();
    let has_servers = !claims.is_empty() || had_servers;
    for id in claims {
        if names.contains_key(id) {
            continue;
        }
        let item = render
            .inventory
            .items
            .iter()
            .find(|r| r.id == *id)
            .context("Source missing")?;
        let server = render.server(item, h)?;
        ensure!(
            servers.insert(item.name.clone(), server).is_none(),
            "Duplicate server name"
        );
        names.insert(id.clone(), item.name.clone());
    }
    let mut text = original.clone();
    if !hooks.is_empty() {
        let written = hooks.values().flatten().cloned().collect::<Vec<_>>();
        text = Some(crate::hooks::insert(
            text.as_deref().unwrap_or("{}"),
            &written,
        )?);
    }
    let (body, after) = if !servers.is_empty() {
        let (text, start, len) = insert(text.as_deref(), h, &servers)?;
        ensure!(text.len() <= 2_000_000, "Result exceeds 2 MB");
        let next = Owned::Patch {
            digest: hash(&text),
            start,
            len,
            created: original.is_none(),
            claude_digest: if path.ends_with(".claude.json") {
                Some(hash(serde_json::to_vec(&servers)?))
            } else {
                None
            },
            entries: names,
            hooks,
        };
        (Some(text), Some(next))
    } else if let Some(text) = text.filter(|_| !hooks.is_empty()) {
        ensure!(text.len() <= 2_000_000, "Result exceeds 2 MB");
        let next = Owned::Hooks {
            created: original.is_none(),
            entries: hooks,
        };
        (Some(text), Some(next))
    } else {
        (original, None)
    };
    let what = match (has_servers, has_hooks) {
        (true, true) => "MCP entries and hooks",
        (false, true) => "hooks",
        _ => "MCP entries",
    };
    let action = match (&current, &body) {
        (None, Some(_)) => "Create".to_owned(),
        (Some(_), None) => "Remove".to_owned(),
        _ if current == body => "Still in use".to_owned(),
        _ => format!("Edit {what}"),
    };
    let op = if current == body {
        None
    } else {
        if let Some(text) = &body {
            fingerprints.push(hash(text))
        }
        Some(Operation::Write {
            path: path.into(),
            expected: digest,
            body,
            after,
        })
    };
    Ok(Change {
        op,
        fingerprints,
        message: format!("{action} · {}", path.display()),
    })
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    #[test]
    fn new_servers_join_opencode_2_servers_table() {
        let servers = BTreeMap::from([(
            "docs".to_owned(),
            json!({"type":"local","command":["docs"]}),
        )]);
        let v2 = r#"{"mcp":{"timeout":{"catalog":1},"servers":{"old":{"type":"local","command":["x"]}}}}"#;
        let (text, ..) = insert(Some(v2), "OpenCode", &servers).unwrap();
        let doc: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(doc["mcp"]["servers"]["docs"]["command"], json!(["docs"]));
        assert!(doc["mcp"].get("docs").is_none());
        assert_eq!(
            entry(&doc, "OpenCode", "docs"),
            Some(&json!({"type":"local","command":["docs"]}))
        );

        let v1 = r#"{"mcp":{"old":{"type":"local","command":["x"]}}}"#;
        let (text, ..) = insert(Some(v1), "OpenCode", &servers).unwrap();
        let doc: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(doc["mcp"]["docs"]["command"], json!(["docs"]));
    }
}
