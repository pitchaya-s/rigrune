//! Show and edit one resource's entry inside a shared configuration file.
//! MCP entries keep their original text, comments included, so a save
//! changes nothing else in the file. Hook entries are shown read-only.
use crate::inventory::Resource;
use anyhow::{Context, Result, bail, ensure};
use jsonc_parser::{
    ast::{Object, ObjectProp, Value as Node},
    common::Ranged,
};
use serde_json::{Map, Value};

/// Tables that hold MCP servers, in lookup order. OpenCode 2 nests them
/// under `mcp.servers`. VS Code calls its table `servers`. A plugin can list
/// them with no table at all.
pub(super) const TABLES: [&[&str]; 6] = [
    &["mcpServers"],
    &["mcp", "servers"],
    &["mcp"],
    &["servers"],
    &["mcp_servers"],
    &[],
];

/// Every server with this name in a parsed config, in lookup order.
pub(crate) fn servers<'a>(
    doc: &'a serde_json::Value,
    name: &str,
) -> impl Iterator<Item = &'a serde_json::Value> {
    TABLES
        .iter()
        .filter_map(move |table| table.iter().try_fold(doc, |v, k| v.get(k))?.get(name))
}

fn toml_file(path: &std::path::Path) -> bool {
    path.extension().is_some_and(|e| e == "toml")
}

fn parse(text: &str) -> Result<Object<'_>> {
    jsonc_parser::parse_to_ast(text, &Default::default(), &Default::default())
        .ok()
        .and_then(|doc| doc.value)
        .and_then(|v| match v {
            Node::Object(o) => Some(o),
            _ => None,
        })
        .context("Invalid JSON or JSONC")
}

fn is_container(name: &str, prop: &ObjectProp) -> bool {
    matches!(name, "servers" | "timeout")
        && !prop.value.as_object().is_some_and(|o| {
            ["type", "command", "url"]
                .iter()
                .any(|k| o.get(k).is_some())
        })
}

fn find<'a>(root: &'a Object<'a>, name: &str) -> Option<&'a ObjectProp<'a>> {
    TABLES.iter().find_map(|path| {
        let mut table = root;
        for key in *path {
            table = table.get_object(key)?;
        }
        table.get(name).filter(|prop| match *path {
            ["mcp"] => !is_container(name, prop),
            [] => prop
                .value
                .as_object()
                .is_some_and(|o| o.get("command").is_some() || o.get("url").is_some()),
            _ => true,
        })
    })
}

/// The whitespace before a property on its line.
fn indent(text: &str, at: usize) -> &str {
    let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let lead = &text[start..at];
    if lead.trim().is_empty() { lead } else { "" }
}

fn reindent(value: &str, from: &str, to: &str) -> String {
    let mut lines = value.lines();
    let mut out = lines.next().unwrap_or_default().to_owned();
    for line in lines {
        out.push('\n');
        out.push_str(to);
        out.push_str(line.strip_prefix(from).unwrap_or(line.trim_start()));
    }
    out
}

/// The text of one MCP server entry, or None if the file has no such entry.
pub fn view(item: &Resource, text: &str) -> Result<Option<String>> {
    match item.kind {
        "MCP" if toml_file(&item.path) => toml_view(text, &item.name),
        "MCP" => {
            let root = parse(text)?;
            Ok(find(&root, &item.name).map(|prop| {
                let value = &text[prop.value.start()..prop.value.end()];
                let from = indent(text, prop.range.start);
                format!(
                    "{{\n  {}: {}\n}}\n",
                    serde_json::to_string(&item.name).unwrap_or_default(),
                    reindent(value, from, "  ")
                )
            }))
        }
        "Hook" => hook_view(item, text),
        _ => Ok(None),
    }
}

/// Write an edited MCP entry back into the file it came from.
pub fn splice(item: &Resource, text: &str, fragment: &str) -> Result<String> {
    ensure!(
        item.kind == "MCP",
        "Edit the whole file to change this resource"
    );
    if toml_file(&item.path) {
        return toml_splice(text, &item.name, fragment);
    }
    let edited = parse(fragment)?;
    ensure!(
        edited.properties.len() == 1,
        "Keep exactly one server in this entry"
    );
    let prop = &edited.properties[0];
    ensure!(
        prop.name.as_str() == item.name,
        "Keep the server name `{}`. Rename it in the whole file instead",
        item.name
    );
    let value = &fragment[prop.value.start()..prop.value.end()];
    let root = parse(text)?;
    let target = find(&root, &item.name).context("The entry is no longer in this file")?;
    let to = indent(text, target.range.start);
    let mut result = text.to_owned();
    result.replace_range(
        target.value.start()..target.value.end(),
        &reindent(value, indent(fragment, prop.range.start), to),
    );
    Ok(result)
}

fn toml_view(text: &str, name: &str) -> Result<Option<String>> {
    let doc = text
        .parse::<toml_edit::DocumentMut>()
        .ok()
        .context("Invalid TOML")?;
    let Some(item) = doc
        .get("mcp_servers")
        .and_then(|t| t.as_table_like())
        .and_then(|t| t.get(name))
    else {
        return Ok(None);
    };
    let mut out = toml_edit::DocumentMut::new();
    let mut servers = toml_edit::Table::new();
    servers.set_implicit(true);
    servers.insert(name, item.clone());
    out.insert("mcp_servers", toml_edit::Item::Table(servers));
    Ok(Some(out.to_string().trim_start().to_owned()))
}

fn toml_splice(text: &str, name: &str, fragment: &str) -> Result<String> {
    let edited = fragment
        .parse::<toml_edit::DocumentMut>()
        .ok()
        .context("Invalid TOML")?;
    let servers = edited
        .get("mcp_servers")
        .and_then(|t| t.as_table_like())
        .filter(|_| edited.len() == 1)
        .context("Keep only the [mcp_servers] entry")?;
    ensure!(
        servers.len() == 1 && servers.get(name).is_some(),
        "Keep the server name `{name}`. Rename it in the whole file instead"
    );
    let mut doc = text
        .parse::<toml_edit::DocumentMut>()
        .ok()
        .context("Invalid TOML")?;
    let table = doc
        .get_mut("mcp_servers")
        .and_then(|t| t.as_table_like_mut())
        .context("The entry is no longer in this file")?;
    let old = table
        .get(name)
        .context("The entry is no longer in this file")?;
    let mut new = servers.get(name).cloned().unwrap_or_default();
    // Keep the blank lines and comments around the table where they were.
    if let (Some(old), Some(new)) = (old.as_table(), new.as_table_mut()) {
        *new.decor_mut() = old.decor().clone();
    }
    table.insert(name, new);
    Ok(doc.to_string())
}

/// Hook handlers that run this hook's command, with the events and matchers
/// around them. Other settings in the file are left out.
fn hook_view(item: &Resource, text: &str) -> Result<Option<String>> {
    let Some(hook) = &item.hook else {
        return Ok(None);
    };
    if toml_file(&item.path) {
        return Ok(None);
    }
    let commands = hook.commands();
    let doc: Value = jsonc_parser::parse_to_serde_value(text, &Default::default())
        .ok()
        .flatten()
        .context("Invalid JSON or JSONC")?;
    let runs = |v: &Value| {
        ["command", "bash"]
            .iter()
            .any(|k| v[*k].as_str().is_some_and(|c| commands.contains(&c)))
    };
    fn prune(v: &Value, root: bool, runs: &dyn Fn(&Value) -> bool) -> Option<Value> {
        match v {
            Value::Object(map) if !root && runs(v) => Some(Value::Object(map.clone())),
            Value::Object(map) => {
                let mut kept = Map::new();
                let mut found = false;
                for (k, child) in map {
                    match child {
                        Value::Object(_) | Value::Array(_) => {
                            if let Some(c) = prune(child, false, runs) {
                                kept.insert(k.clone(), c);
                                found = true;
                            }
                        }
                        scalar if !root => {
                            kept.insert(k.clone(), scalar.clone());
                        }
                        _ => {}
                    }
                }
                found.then_some(Value::Object(kept))
            }
            Value::Array(items) => {
                let kept: Vec<_> = items.iter().filter_map(|i| prune(i, false, runs)).collect();
                (!kept.is_empty()).then_some(Value::Array(kept))
            }
            _ => None,
        }
    }
    match prune(&doc, true, &runs) {
        Some(v) => Ok(Some(serde_json::to_string_pretty(&v)? + "\n")),
        None => bail!("No entries for this hook in the file"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn mcp(path: &str, name: &str) -> Resource {
        Resource {
            id: String::new(),
            name: name.into(),
            kind: "MCP",
            path: path.into(),
            links: vec![],
            locations: BTreeMap::new(),
            readers: vec![],
            scope: String::new(),
            description: String::new(),
            server: None,
            hook: None,
        }
    }

    #[test]
    fn json_entries_round_trip_with_comments() {
        let text = "{\n  // keep\n  \"userID\": \"secret\",\n  \"mcpServers\": {\n    \"docs\": {\n      // note\n      \"command\": \"docs\"\n    },\n    \"other\": {}\n  }\n}\n";
        let item = mcp("/h/.claude.json", "docs");
        let shown = view(&item, text).unwrap().unwrap();
        assert!(!shown.contains("secret") && !shown.contains("other"));
        assert!(shown.contains("// note"));
        assert_eq!(splice(&item, text, &shown).unwrap(), text);
        let edited = shown.replace("\"docs\"\n", "\"docs\", \"args\": [\"-v\"]\n");
        let out = splice(&item, text, &edited).unwrap();
        let doc: Value = jsonc_parser::parse_to_serde_value(&out, &Default::default())
            .unwrap()
            .unwrap();
        assert_eq!(doc["mcpServers"]["docs"]["args"], serde_json::json!(["-v"]));
        assert_eq!(doc["userID"], "secret");
        assert!(splice(&item, text, "{\"renamed\": {}}").is_err());
    }

    #[test]
    fn opencode_2_and_toml_entries() {
        let text = r#"{"mcp":{"timeout":{"catalog":1},"servers":{"docs":{"type":"local","command":["d"]}}}}"#;
        let item = mcp("/h/opencode.json", "docs");
        let shown = view(&item, text).unwrap().unwrap();
        assert!(shown.contains("\"command\"") && !shown.contains("catalog"));
        assert!(
            view(&mcp("/h/opencode.json", "timeout"), text)
                .unwrap()
                .is_none()
        );

        let toml = "# prefs\nmodel = 'x'\n\n[mcp_servers.docs]\ncommand = 'd'\n\n[mcp_servers.other]\ncommand = 'o'\n";
        let item = mcp("/h/config.toml", "docs");
        let shown = view(&item, toml).unwrap().unwrap();
        assert!(shown.contains("[mcp_servers.docs]") && !shown.contains("other"));
        assert!(shown.starts_with('['), "{shown}");
        assert_eq!(splice(&item, toml, &shown).unwrap(), toml);
        let out = splice(&item, toml, &shown.replace("'d'", "'e'")).unwrap();
        assert!(out.contains("command = 'e'") && out.contains("# prefs") && out.contains("other"));
    }
}
