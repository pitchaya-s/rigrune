use super::*;
use crate::inventory::Resource;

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
    let mut result = base.to_string();
    for name in disabled {
        let parsed = crate::jsonc::ast(
            &result,
            &jsonc_parser::CollectOptions {
                tokens: true,
                ..Default::default()
            },
        )
        .ok()
        .context("Invalid JSON")?;
        let doc: Value = crate::jsonc::value(&result)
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

/// Whether an entry only connects to a server RigRune shares.
pub(super) fn connects(server: &Value) -> bool {
    server.to_string().contains(r#""mcp","connect","#)
}

/// The original file as it would be now, after its harness or its owner
/// changed other parts of it.
struct Rebased {
    original: String,
    notes: Vec<String>,
    /// Edited servers another deployment still claims, with the digest of
    /// what RigRune wrote. They wait for that deployment's own review.
    carried: BTreeMap<String, String>,
    /// Shared servers whose entry was edited. The edit is the original now.
    edited: BTreeSet<String>,
}

/// Take out what RigRune wrote and put back the entries it had taken out.
fn rebase(
    path: &Path,
    text: &str,
    h: &str,
    baseline: Option<&str>,
    receipt: Option<&Owned>,
    claims: &BTreeSet<&String>,
    render: &shared::Render,
) -> Result<Rebased> {
    let none = (BTreeMap::new(), BTreeMap::new(), BTreeSet::new());
    let (imports, values, mut removed) = match receipt {
        Some(Owned::Native {
            values,
            imports,
            paused,
            ..
        }) => (imports.clone(), values.clone(), paused.clone()),
        Some(Owned::Patch {
            values, entries, ..
        }) => (entries.clone(), values.clone(), BTreeSet::new()),
        _ => none,
    };
    let doc = crate::inventory::parse_text(path, text)?;
    let replaced = |name: &str| render.replacing.iter().any(|r| r.name == name);
    let mut notes = vec![];
    let mut ours = BTreeSet::new();
    let mut carried = BTreeMap::new();
    for (id, name) in &imports {
        let Some(server) = entry(&doc, h, name) else {
            continue;
        };
        let digest = values.get(name);
        let same = match digest {
            Some(digest) => *digest == digest_of(server),
            // Older libraries kept no digest for each server.
            None => {
                let item = render.inventory.items.iter().find(|r| &r.id == id);
                connects(server)
                    || item
                        .and_then(|item| render.server(item, h).ok())
                        .is_some_and(|expected| expected == *server)
            }
        };
        if same || replaced(name) {
            ours.insert(name);
        } else if !claims.contains(id) {
            notes.push(format!(
                "Left in place · {name} in {} was edited since it was deployed",
                path.display()
            ));
        } else if render.renewing.contains(id) || render.changing(id) {
            bail!(
                "{name} was edited since it was deployed. Remove this deployment to keep the edit"
            );
        } else {
            ours.insert(name);
            carried.insert(name.clone(), digest.cloned().unwrap_or_default());
        }
    }
    // Shared entries stand in for the originals of the same name.
    let imported = imports.values().collect::<BTreeSet<_>>();
    let mut shared = values.keys().cloned().collect::<BTreeSet<_>>();
    if let Some(Owned::Native { entries, .. }) = receipt
        && values.is_empty()
    {
        let direct = render.direct(path).map(|(_, member, _)| &member.name);
        shared.extend(entries.values().chain(direct).cloned());
    }
    shared.retain(|name| !imported.contains(name));
    let mut edited = BTreeSet::new();
    for name in &shared {
        match (entry(&doc, h, name), values.get(name)) {
            (Some(server), Some(digest)) if digest_of(server) == *digest => {
                ours.insert(name);
            }
            (Some(server), None) if connects(server) => {
                ours.insert(name);
            }
            (Some(_), Some(_)) => {
                edited.insert(name.clone());
            }
            _ => {}
        }
    }
    // Without a digest, an entry that is still there was never taken out.
    removed.extend(
        shared
            .iter()
            .filter(|name| ours.contains(name) || values.contains_key(*name))
            .cloned(),
    );
    let mut rest = without_servers(path, text, h, ours.into_iter())?;
    let now = crate::inventory::parse_text(path, &rest)?;
    let replacing = render
        .replacing
        .iter()
        .filter(|r| entry(&now, h, &r.name).is_some())
        .copied()
        .collect::<Vec<_>>();
    if !replacing.is_empty() {
        rest = crate::native::delete::remove_entries(&rest, &replacing)?;
    }
    let before = match baseline {
        Some(text) => crate::inventory::parse_text(path, text)?,
        None => Value::Null,
    };
    let originals = removed
        .iter()
        .filter(|name| entry(&now, h, name).is_none())
        .filter_map(|name| Some((name.clone(), entry(&before, h, name)?.clone())))
        .collect::<BTreeMap<_, _>>();
    if !originals.is_empty() {
        rest = insert(Some(&rest), h, &originals)?.0;
    }
    Ok(Rebased {
        original: rest,
        notes,
        carried,
        edited,
    })
}

pub(super) fn native(
    path: &Path,
    h: &str,
    receipt: Option<&Owned>,
    claims: BTreeSet<&String>,
    render: &shared::Render,
) -> Result<Change> {
    let text = crate::inventory::read_settings(path)?;
    let expected = hash(&text);
    let (mut baseline, mut entries, previous_imports, mut original_patch) = match receipt {
        Some(Owned::Native {
            baseline,
            entries,
            imports,
            original_patch,
            ..
        }) => (
            baseline.clone(),
            entries.clone(),
            imports.clone(),
            *original_patch,
        ),
        // When adopting a native entry after a portable installation, the
        // first backup still includes the previously inserted fragment.
        Some(Owned::Patch {
            start,
            len,
            entries,
            hooks,
            ..
        }) => {
            ensure!(
                hooks.is_empty(),
                "Hooks cannot share a file with MCP entries managed where they are"
            );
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
    // The last backup no longer describes the rest of this file.
    let mut rebasing = !render.replacing.is_empty()
        || match receipt {
            Some(Owned::Patch { created: true, .. }) => true,
            Some(
                receipt @ (Owned::Native { digest, values, .. }
                | Owned::Patch { digest, values, .. }),
            ) => {
                // An edited server can sit in a file RigRune wrote since.
                *digest != expected || !(values.is_empty() || intact(path, &text, receipt))
            }
            _ => false,
        };
    if let Some((start, len)) = original_patch
        && (baseline.is_some() || !rebasing)
    {
        let end = start.checked_add(len).context("Invalid fragment")?;
        ensure!(
            original.get(start..end).is_some(),
            "Missing original fragment"
        );
        original.replace_range(start..end, "");
    }
    let (mut notes, mut carried, mut edited) = (vec![], BTreeMap::new(), BTreeSet::new());
    if rebasing {
        let saved = baseline.is_some().then_some(original.as_str());
        let rebased = rebase(path, &text, h, saved, receipt, &claims, render)?;
        original = rebased.original;
        (notes, carried, edited) = (rebased.notes, rebased.carried, rebased.edited);
        (baseline, original_patch) = (None, None);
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
    if let Some(saved) = render.originals {
        let items = render.inventory.items.iter();
        let staying = items
            .filter(|item| claims.contains(&item.id))
            .map(|item| &item.name)
            .chain(claims.iter().filter_map(|id| previous_imports.get(*id)))
            .collect();
        let (text, back) = put_back(path, original.clone(), h, saved, &staying)?;
        if !back.is_empty() {
            original = text;
            notes.extend(back);
            (baseline, original_patch) = (None, None);
            rebasing = true;
        }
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
            && !edited.contains(name)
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
        let item = render.inventory.items.iter().find(|r| &r.id == id);
        let previous = previous_imports
            .get(id)
            .filter(|name| {
                !render.changing(id) && !render.replacing.iter().any(|r| r.name == **name)
            })
            .and_then(|name| Some((name, entry(&current, h, name)?)));
        // The review of its own deployment brings a server up to date.
        // Otherwise keep the reviewed version, even if its source has
        // changed or gone offline.
        let next = item
            .filter(|_| {
                render.renewing.contains(id) && shared::lookup(render.registry, id).is_none()
            })
            .and_then(|item| render.server(item, h).ok());
        let (name, value) = if let Some((name, server)) =
            previous.filter(|(_, server)| next.as_ref().is_none_or(|next| next == *server))
        {
            (name, server.clone())
        } else {
            // One that sat in this file and was deleted from it.
            if item.is_none()
                && let Some(name) = entries.remove(id)
            {
                notes.push(format!("Already gone · {name} in {}", path.display()));
                continue;
            }
            let Some(item) = item else {
                // Another deployment lost this one. Its own review tells.
                ensure!(!render.renewing.contains(id), "Source missing");
                continue;
            };
            if let Some(name) = previous_imports.get(id).filter(|_| !render.changing(id)) {
                notes.push(if previous.is_some() {
                    format!(
                        "Update server · {name} in {} to match its source",
                        path.display()
                    )
                } else {
                    format!("Add again · {name} is no longer in {}", path.display())
                });
            }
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
    // One that someone deleted from the file isn't there to pause.
    entries.retain(|_, name| {
        let there = wrapped.contains_key(name) || entry(&before, h, name).is_some();
        if !there {
            notes.push(format!("Already gone · {name} in {}", path.display()));
        }
        there
    });
    let paused: BTreeSet<_> = entries
        .iter()
        .filter(|(id, _)| !claims.contains(id))
        .map(|(_, name)| name.clone())
        .collect();
    let omit = paused
        .iter()
        .chain(wrapped.keys())
        .filter(|name| entry(&before, h, name).is_some())
        .cloned()
        .collect();
    for name in edited.iter().filter(|name| wrapped.contains_key(*name)) {
        notes.push(format!(
            "Share again · {name} in {} was edited. Your version returns when it stops being shared",
            path.display()
        ));
    }
    let mut rendered = pause(&original, h, &omit)?;
    ensure!(
        !wrapped.keys().any(|name| servers.contains_key(name)),
        "Conflicting native MCP name"
    );
    let release = entries.is_empty() && imports.is_empty() && wrapped.is_empty();
    servers.extend(wrapped);
    let names_written = servers.keys().cloned().collect::<Vec<_>>();
    if !servers.is_empty() {
        rendered = insert(Some(&rendered), h, &servers)?.0;
        ensure!(rendered.len() <= 2_000_000, "Result exceeds 2 MB");
    }
    let digest = hash(&rendered);
    let fingerprints = vec![expected.clone(), digest.clone()];
    let names = paused.iter().cloned().collect::<Vec<_>>().join(", ");
    let mut values = written(path, &rendered, h, names_written.iter())?;
    values.extend(carried);
    let after = Owned::Native {
        baseline,
        digest,
        entries,
        paused,
        imports,
        original_patch,
        values,
    };
    let op = if rendered == text && !rebasing {
        Operation::Remember(path.into(), after)
    } else {
        Operation::Write {
            path: path.into(),
            expected: Some(expected),
            body: Some(rendered),
            after: (!release).then_some(after),
        }
    };
    let op = if rebasing {
        Operation::Rebase(original, Box::new(op))
    } else {
        op
    };
    Ok(Change {
        op: Some(op),
        fingerprints,
        message: Some(if release {
            format!("Restore original file · {}", path.display())
        } else if names.is_empty() {
            format!("Update MCP entries · {}", path.display())
        } else {
            format!(
                "Update MCP entries · {} · paused after change: {names}",
                path.display()
            )
        }),
        notes,
    })
}

/// Delete entries from a settings file whose original RigRune keeps, and from
/// that original, so that they don't return with it.
pub(crate) fn remove_native(
    path: &Path,
    text: &str,
    h: &str,
    receipt: &Owned,
    items: &[&Resource],
) -> Result<Operation> {
    let mut after = receipt.clone();
    let Owned::Native {
        digest,
        baseline,
        entries,
        paused,
        imports,
        original_patch,
        values,
    } = &mut after
    else {
        bail!("Conflicting ownership");
    };
    let (off, live): (Vec<&Resource>, Vec<&Resource>) =
        items.iter().partition(|item| item.scope == "Paused");
    ensure!(
        !live.iter().any(|item| item.kind == "MCP"
            && (values.contains_key(&item.name) || imports.values().any(|n| *n == item.name))),
        "Update the deployment that uses {} first. Its MCP entries changed since",
        path.display()
    );
    let remove = |text: &str, items: &[&Resource]| match items {
        [] => Ok(text.to_owned()),
        _ => crate::native::delete::remove_entries(text, items),
    };
    let body = remove(text, &live)?;
    let original = if let Some((file, saved)) = baseline.take() {
        let mut base = read_text(&file)?;
        ensure!(hash(&base) == saved, "Private backup changed");
        if let Some((start, len)) = original_patch.take() {
            let end = start.checked_add(len).context("Invalid fragment")?;
            ensure!(base.get(start..end).is_some(), "Missing original fragment");
            base.replace_range(start..end, "");
        }
        // The rest of a backup is out of date once the file changed. The old
        // digest stays then, so that the next review starts from the file.
        if *digest == hash(text) {
            base = remove(&base, &live)?;
            *digest = hash(&body);
        }
        let doc = crate::inventory::parse_text(path, &base)?;
        let names = off.iter().map(|item| &item.name);
        let names = names.filter(|name| entry(&doc, h, name).is_some());
        without_servers(path, &base, h, names)?
    } else {
        *digest = hash(&body);
        body.clone()
    };
    for item in &off {
        entries.remove(&item.id);
        paused.remove(&item.name);
    }
    let release = entries.is_empty() && imports.is_empty() && values.is_empty();
    let write = Operation::Write {
        path: path.into(),
        expected: Some(hash(text)),
        body: Some(body),
        after: (!release).then_some(after),
    };
    Ok(if release {
        write
    } else {
        Operation::Rebase(original, Box::new(write))
    })
}
