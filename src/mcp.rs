mod native;
use native::native;
mod definition;
use crate::{
    deploy::{Operation, Owned, hash},
    inventory::{Inventory, read_text},
};
use anyhow::{Context, Result, bail, ensure};
pub use definition::canonical;
use definition::convert;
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

fn insert(
    base: Option<&str>,
    h: &str,
    servers: &BTreeMap<String, Value>,
) -> Result<(String, usize, usize)> {
    if h == "Codex" {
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
    let key = if matches!(h, "OpenCode" | "Kilo Code") {
        "mcp"
    } else {
        "mcpServers"
    };
    let text = base.unwrap_or("{}");
    let value = unique_json(text)?;
    let root = value.as_object().context("Expected an object")?;
    let (parent, addition) = if let Some(obj) = root.get(key) {
        let map = obj.value.as_object().context("Expected a server map")?;
        ensure!(
            !servers.keys().any(|name| map.get(name).is_some()),
            "Conflicting native MCP name"
        );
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
    inventory: &Inventory,
) -> Result<Change> {
    let current = match fs::symlink_metadata(path) {
        Ok(_) => {
            writable(path)?;
            Some(read_text(path)?)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    if matches!(receipt, Some(Owned::Native { .. }))
        || claims.iter().any(|id| {
            inventory
                .items
                .iter()
                .any(|item| item.id == **id && item.path == path)
        })
    {
        return native(path, h, receipt, claims, inventory);
    }
    let digest = current.as_ref().map(hash);
    let mut fingerprints = vec![digest.clone().unwrap_or_default()];
    let mut original = current.clone();
    let mut servers = BTreeMap::new();
    let mut names = BTreeMap::new();
    if let Some(receipt) = receipt {
        ensure!(
            crate::deploy::matches_receipt(path, receipt),
            "File changed outside RigRune"
        );
        match receipt {
            Owned::Patch {
                start,
                len,
                created,
                entries,
                ..
            } => {
                let doc = crate::inventory::parse_config(path)?;
                let key = match h {
                    "Codex" => "mcp_servers",
                    "OpenCode" | "Kilo Code" => "mcp",
                    _ => "mcpServers",
                };
                for (id, name) in entries {
                    if claims.contains(id) {
                        let prior = doc[key].get(name).context("Missing owned entry")?;
                        servers.insert(name.clone(), prior.clone());
                        names.insert(id.clone(), name.clone());
                    }
                }
                if *created {
                    original = None
                } else {
                    let text = original.as_mut().context("Missing file")?;
                    ensure!(
                        text.get(*start..start + len).is_some(),
                        "Invalid ownership range"
                    );
                    text.replace_range(*start..start + len, "");
                }
            }
            Owned::Document(_) => original = None,
            _ => bail!("Conflicting ownership"),
        }
    }
    for id in claims {
        if names.contains_key(id) {
            continue;
        }
        let item = inventory
            .items
            .iter()
            .find(|r| r.id == *id)
            .context("Source missing")?;
        let server = convert(h, &canonical(item)?)?;
        ensure!(
            servers.insert(item.name.clone(), server).is_none(),
            "Duplicate server name"
        );
        names.insert(id.clone(), item.name.clone());
    }
    let (body, after) = if servers.is_empty() {
        (original, None)
    } else {
        let (text, start, len) = insert(original.as_deref(), h, &servers)?;
        ensure!(text.len() <= 2_000_000, "Result exceeds 2 MB");
        let next = Owned::Patch {
            digest: hash(&text),
            start,
            len,
            created: original.is_none(),
            entries: names,
        };
        (Some(text), Some(next))
    };
    let action = match (&current, &body) {
        (None, Some(_)) => "Create",
        (Some(_), None) => "Retire",
        _ if current == body => "Retain shared",
        _ => "Update MCP entries in",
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
