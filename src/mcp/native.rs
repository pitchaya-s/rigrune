use super::*;
// Render from the original file on every switch. Active entries and unrelated
// keys keep their original text, including comments in JSONC documents.
fn pause(base: &str, h: &str, disabled: &BTreeSet<String>) -> Result<String> {
    if disabled.is_empty() {
        return Ok(base.into());
    }
    let key = server_key(h);
    if key == "mcp_servers" {
        let mut doc = base
            .parse::<toml_edit::DocumentMut>()
            .ok()
            .context("Invalid TOML")?;
        let servers = doc
            .get_mut("mcp_servers")
            .and_then(|t| t.as_table_like_mut())
            .context("No MCP table")?;
        for key in disabled {
            ensure!(servers.remove(key).is_some(), "Missing MCP server")
        }
        let result = doc.to_string();
        let mut expected = toml::from_str::<toml::Table>(base)
            .ok()
            .context("Invalid source TOML")?;
        for key in disabled {
            expected
                .get_mut("mcp_servers")
                .and_then(|v| v.as_table_mut())
                .unwrap()
                .remove(key);
        }
        // An empty implicit parent table can disappear on serialization.
        let mut actual = toml::from_str::<toml::Table>(&result)
            .ok()
            .context("Invalid result TOML")?;
        if !actual.contains_key("mcp_servers") {
            actual.insert("mcp_servers".into(), toml::Value::Table(Default::default()));
        }
        ensure!(expected == actual, "Cannot preserve unrelated settings");
        return Ok(result);
    }
    let key = if matches!(h, "Kilo Code" | "OpenCode") {
        "mcp"
    } else {
        "mcpServers"
    };
    let mut result = base.to_string();
    for name in disabled {
        let parsed = jsonc_parser::parse_to_ast(
            &result,
            &jsonc_parser::CollectOptions {
                tokens: true,
                ..Default::default()
            },
            &Default::default(),
        )
        .ok()
        .context("Invalid JSON")?;
        let doc: Value = jsonc_parser::parse_to_serde_value(&result, &Default::default())
            .ok()
            .flatten()
            .unwrap_or_default();
        let mut obj = parsed
            .value
            .as_ref()
            .and_then(|v| v.as_object())
            .and_then(|o| o.get_object(key))
            .context("No MCP map")?;
        if nested(&doc, h, name) {
            obj = obj.get_object("servers").context("No MCP map")?;
        }
        let prop = obj.get(name).context("Missing server")?;
        let range = prop.range;
        let index = obj
            .properties
            .iter()
            .position(|v| v.range == range)
            .unwrap();
        let prev = if index > 0 {
            obj.properties[index - 1].range.end
        } else {
            obj.range.start
        };
        let next = obj
            .properties
            .get(index + 1)
            .map_or(obj.range.end, |v| v.range.start);
        let comma = parsed
            .tokens
            .unwrap()
            .into_iter()
            .filter(|t| matches!(t.token, jsonc_parser::tokens::Token::Comma))
            .map(|t| t.range)
            .rfind(|r| {
                r.start >= prev && r.end <= next && (r.end <= range.start || r.start >= range.end)
            });
        if let Some(c) = comma.filter(|r| r.start >= range.end) {
            result.replace_range(c.start..c.end, "")
        }
        result.replace_range(range.start..range.end, "");
        if let Some(c) = comma.filter(|r| r.end <= range.start) {
            result.replace_range(c.start..c.end, "")
        }
    }
    unique_json(&result)?;
    Ok(result)
}

pub(super) fn native(
    path: &Path,
    h: &str,
    receipt: Option<&Owned>,
    claims: BTreeSet<&String>,
    render: &shared::Render,
) -> Result<Change> {
    let text = read_text(path)?;
    let expected = hash(&text);
    let (baseline, mut entries, previous_imports, original_patch) = match receipt {
        Some(Owned::Native {
            baseline,
            entries,
            digest,
            imports,
            original_patch,
            ..
        }) => {
            ensure!(digest == &expected, "Native file changed outside RigRune");
            (
                baseline.clone(),
                entries.clone(),
                imports.clone(),
                *original_patch,
            )
        }
        // When adopting a native entry after a portable installation, the
        // first backup still includes the previously inserted fragment.
        Some(Owned::Patch {
            digest,
            start,
            len,
            created: false,
            entries,
            hooks,
            ..
        }) if hooks.is_empty() => {
            ensure!(digest == &expected, "File changed outside RigRune");
            (None, BTreeMap::new(), entries.clone(), Some((*start, *len)))
        }
        None => (None, BTreeMap::new(), BTreeMap::new(), None),
        _ => bail!("Conflicting ownership"),
    };
    let mut original = if let Some((file, digest)) = &baseline {
        let base = read_text(file)?;
        ensure!(&hash(&base) == digest, "Private backup changed");
        base
    } else {
        text.clone()
    };
    if let Some((start, len)) = original_patch {
        let end = start.checked_add(len).context("Invalid fragment")?;
        ensure!(
            original.get(start..end).is_some(),
            "Missing original fragment"
        );
        original.replace_range(start..end, "");
    }
    // Grok isolation can change independently of the MCP baseline. Keep
    // its current compatibility table when restoring or pausing servers.
    if h == "Grok" && baseline.is_some() {
        let mut base = original
            .parse::<toml_edit::DocumentMut>()
            .ok()
            .context("Invalid Grok baseline")?;
        let mut live = text
            .parse::<toml_edit::DocumentMut>()
            .ok()
            .context("Invalid Grok settings")?;
        if let Some(compat) = live.remove("compat") {
            base["compat"] = compat;
        } else {
            base.remove("compat");
        }
        original = base.to_string();
    }
    let mut imports = BTreeMap::new();
    let mut servers = BTreeMap::new();
    let mut wrapped = BTreeMap::new();
    let current = crate::inventory::parse_config(path)?;
    // Harness settings such as timeouts stay on each shared entry.
    let before = crate::inventory::parse_text(path, &original).unwrap_or_default();
    let keep = |name: &str| {
        entry(&before, h, name)
            .map(super::definition::extras)
            .unwrap_or_default()
    };
    // A different RigRune binary may be handling this review. Only change
    // the executable path for the group the user is actually reviewing.
    let wrapper = |id: &str, name: &str, setting: &shared::Shared| {
        if !render.changing(id)
            && (setting.standalone(id) || render.change.is_some())
            && let Some(existing) = entry(&current, h, name)
        {
            return Ok(existing.clone());
        }
        setting.wrapper(h, &keep(name))
    };
    for (id, member, setting) in render.direct(path) {
        wrapped.insert(member.name.clone(), wrapper(id, &member.name, setting)?);
    }
    for &id in &claims {
        let (name, value) =
            if let Some(name) = previous_imports.get(id).filter(|_| !render.changing(id)) {
                // Keep the reviewed version even if its source has changed or gone offline.
                (
                    name,
                    entry(&current, h, name)
                        .context("Missing imported server")?
                        .clone(),
                )
            } else {
                let item = render
                    .inventory
                    .items
                    .iter()
                    .find(|r| &r.id == id)
                    .context("Missing server")?;
                if item.path == path {
                    entries.insert(id.clone(), item.name.clone());
                    if let Some(s) = shared::lookup(render.registry, id) {
                        wrapped.insert(item.name.clone(), wrapper(id, &item.name, s)?);
                    }
                    continue;
                }
                (&item.name, render.server(item, h)?)
            };
        ensure!(
            servers.insert(name.clone(), value).is_none(),
            "Duplicate MCP name"
        );
        imports.insert(id.clone(), name.clone());
    }
    ensure!(
        !entries.values().any(|name| servers.contains_key(name)),
        "Conflicting native MCP name"
    );
    let paused: BTreeSet<_> = entries
        .iter()
        .filter(|(id, _)| !claims.contains(id))
        .map(|(_, name)| name.clone())
        .collect();
    let omit = paused.iter().chain(wrapped.keys()).cloned().collect();
    let mut rendered = pause(&original, h, &omit)?;
    ensure!(
        !wrapped.keys().any(|name| servers.contains_key(name)),
        "Conflicting native MCP name"
    );
    let release = entries.is_empty() && imports.is_empty() && wrapped.is_empty();
    servers.extend(wrapped);
    if !servers.is_empty() {
        rendered = insert(Some(&rendered), h, &servers)?.0;
        ensure!(rendered.len() <= 2_000_000, "Result exceeds 2 MB");
    }
    let digest = hash(&rendered);
    let fingerprints = vec![expected.clone(), digest.clone()];
    let names = paused.iter().cloned().collect::<Vec<_>>().join(", ");
    let after = Owned::Native {
        baseline,
        digest,
        entries,
        paused,
        imports,
        original_patch,
    };
    let op = if rendered == text {
        Operation::Remember(path.into(), after)
    } else {
        Operation::Write {
            path: path.into(),
            expected: Some(expected),
            body: Some(rendered),
            after: (!release).then_some(after),
        }
    };
    Ok(Change {
        op: Some(op),
        fingerprints,
        message: if release {
            format!("Restore original file · {}", path.display())
        } else if names.is_empty() {
            format!("Update MCP entries · {}", path.display())
        } else {
            format!(
                "Update MCP entries · {} · paused after change: {names}",
                path.display()
            )
        },
    })
}
