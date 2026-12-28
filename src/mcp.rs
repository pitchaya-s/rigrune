pub(crate) mod add;
mod native;
pub(crate) mod shared;
use native::native;
pub(crate) use native::remove_native;
mod definition;
mod variables;
use crate::{
    deploy::{Operation, Owned, hash},
    inventory::{links, read_settings, read_text},
};
use anyhow::{Context, Result, bail, ensure};
pub use definition::{
    by_name, canonical, command_line, deployable, environment, fill, launch, names_secret,
    personal, portable, reads, translate,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    os::unix::fs::MetadataExt,
    path::Path,
};
pub(crate) use variables::harmless;

pub fn writable(path: &Path) -> Result<()> {
    own_file(path)?;
    ensure!(
        fs::symlink_metadata(path)?.mode() & 0o111 == 0,
        "This file is executable, so RigRune won't edit it"
    );
    Ok(())
}

/// Whether an edit can put the file back the way it was, but for its content.
pub fn own_file(path: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(path)?;
    // A link's target may be kept somewhere RigRune has no reason to touch.
    ensure!(
        !meta.is_symlink(),
        "This is a link. RigRune only edits regular files, so replace the link with the file it points to"
    );
    ensure!(meta.is_file(), "This isn't a regular file");
    ensure!(
        meta.nlink() == 1,
        "This file has hard links, which an edit would break"
    );
    ensure!(
        meta.uid() == rustix::process::geteuid().as_raw(),
        "Another account owns this file"
    );
    ensure!(!meta.permissions().readonly(), "This file is read-only");
    ensure!(
        meta.mode() & 0o7000 == 0,
        "This file has special permissions, so RigRune won't edit it"
    );
    let mut names = [0u8; 4096];
    let len = rustix::fs::listxattr(path, &mut names[..])?;
    // SELinux and macOS label files by themselves. Anything else would be
    // lost in the edit.
    ensure!(
        names[..len].split(|b| *b == 0).all(|name| matches!(
            name,
            b"" | b"security.selinux"
                | b"com.apple.provenance"
                | b"com.apple.quarantine"
                | b"com.apple.macl"
                | b"com.apple.lastuseddate#PS"
                | b"com.apple.TextEncoding"
        )),
        "This file has extended attributes, which an edit would lose"
    );
    Ok(())
}

/// Parse TOML. Errors name the line and never quote it, since settings can
/// hold secrets.
pub(crate) fn toml_table(text: &str) -> Result<toml::Table> {
    toml::from_str(text).map_err(|error: toml::de::Error| match error.span() {
        Some(span) => {
            let line = text[..span.start].matches('\n').count() + 1;
            anyhow::anyhow!("Invalid TOML on line {line}")
        }
        None => anyhow::anyhow!("Invalid TOML"),
    })
}

/// Whether a JSON file holds nothing yet, or only comments.
pub(crate) fn blank_json(text: &str) -> bool {
    crate::jsonc::ast(text, &Default::default()).is_ok_and(|doc| doc.value.is_none())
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
            ..crate::jsonc::OPTIONS
        },
    )
    .map_err(|error| anyhow::anyhow!("Invalid JSON on line {}", error.line_display()))?
    .value
    .context("This file is empty")?;
    visit(&value)?;
    Ok(value)
}

fn server_key(h: &str) -> &'static str {
    match h {
        "Codex" | "Grok" => "mcp_servers",
        "OpenCode" | "Kilo Code" => "mcp",
        "Copilot · VS Code" => "servers",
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

/// The file as it was before RigRune turned off or replaced servers in it.
pub(crate) fn kept(state: &crate::State, path: &Path) -> Option<String> {
    let Some(Owned::Native {
        baseline: Some((backup, digest)),
        ..
    }) = state.owned.get(path)
    else {
        return None;
    };
    read_text(backup).ok().filter(|t| hash(t) == *digest)
}

/// What a server started before RigRune took it out of a settings file, whose
/// deployments are off. In the library's form, unless it can't be copied.
pub(crate) fn paused(
    state: &crate::State,
    h: Option<&'static str>,
    path: &Path,
    id: &str,
    name: &str,
) -> Option<Value> {
    let own = || {
        let doc = crate::inventory::parse_text(path, &kept(state, path)?).ok()?;
        entry(&doc, h?, name).cloned()
    };
    let server = match shared::lookup(&state.sharing, id) {
        None => own()?,
        // The shared config with the entry's own harness settings.
        Some(shared) => {
            let mut config = shared.config().ok()?;
            let extras = own().map(|own| definition::extras(&own));
            config.as_object_mut()?.extend(extras.unwrap_or_default());
            config
        }
    };
    Some(definition::library(h?, &server).unwrap_or(server))
}

fn insert(
    base: Option<&str>,
    h: &str,
    servers: &BTreeMap<String, Value>,
) -> Result<(String, usize, usize)> {
    let key = server_key(h);
    if key == "mcp_servers" {
        let text = base.unwrap_or("");
        let existing = toml_table(text)?;
        // One blank line before each table, whatever the file ends with.
        let mut fragment = String::from(match text {
            "" => "",
            _ if text.ends_with("\n\n") => "",
            _ if text.ends_with('\n') => "\n",
            _ => "\n\n",
        });
        for (i, (name, server)) in servers.iter().enumerate() {
            ensure!(
                existing
                    .get("mcp_servers")
                    .and_then(|v| v.get(name))
                    .is_none(),
                "Conflicting native MCP name"
            );
            if i > 0 {
                fragment.push('\n');
            }
            // Tables inside the server, such as env, need its whole name too.
            let table = json!({"mcp_servers": {(name): server}});
            let table = toml::Table::try_from(&table).context("Invalid TOML data")?;
            fragment.push_str(&toml::to_string(&table)?);
        }
        let result = format!("{text}{fragment}");
        ensure!(
            toml::from_str::<toml::Table>(&result).is_ok(),
            "This file lists mcp_servers on one line. Write each server as its own [mcp_servers.NAME] table, then try again"
        );
        return Ok((result, text.len(), fragment.len()));
    }
    // Some harnesses create their settings file empty.
    if let Some(text) = base
        && blank_json(text)
    {
        let gap = if text.is_empty() || text.ends_with('\n') {
            ""
        } else {
            "\n"
        };
        let addition = format!("{gap}{}\n", insert(None, h, servers)?.0);
        return Ok((format!("{text}{addition}"), text.len(), addition.len()));
    }
    let text = base.unwrap_or("{}");
    let value = unique_json(text)?;
    let root = value.as_object().context("Expected an object")?;
    // OpenCode 2 files keep servers in mcp.servers. Add new ones beside them.
    let doc: Value = crate::jsonc::value(text).ok().flatten().unwrap_or_default();
    let nested = root
        .get_object(key)
        .and_then(|mcp| mcp.get_object("servers"))
        .filter(|_| key == "mcp" && crate::inventory::container("servers", &doc["mcp"]["servers"]));
    let (parent, addition) = if let Some(map) = nested {
        if let Some(name) = servers.keys().find(|name| map.get(name).is_some()) {
            bail!("MCP server '{name}' already exists. Rename one entry before deploying.");
        }
        (map, json!(servers))
    } else if let Some(obj) = root.get(key) {
        let map = obj.value.as_object().context("Expected a server map")?;
        if let Some(name) = servers.keys().find(|name| map.get(name).is_some()) {
            bail!("MCP server '{name}' already exists. Rename one entry before deploying.");
        }
        (map, json!(servers))
    } else {
        (root, json!({(key):servers}))
    };
    let at = parent.range.start + 1;
    let data = properties(text, root, parent, &addition)?;
    let mut result = text.to_owned();
    result.insert_str(at, &data);
    unique_json(&result)?;
    Ok((result, at, data.len()))
}

/// New properties for the start of `parent`, indented like the file around it.
fn properties(
    text: &str,
    root: &jsonc_parser::ast::Object,
    parent: &jsonc_parser::ast::Object,
    addition: &Value,
) -> Result<String> {
    // The whitespace a line starts with, when nothing else comes before `at`.
    let margin = |at: usize| {
        let line = text[..at].rfind('\n')? + 1;
        let margin = &text[line..at];
        margin.trim().is_empty().then_some(margin)
    };
    let first = |object: &jsonc_parser::ast::Object| {
        margin(object.properties.first()?.range.start).map(str::to_owned)
    };
    let unit = first(root)
        .filter(|unit| !unit.is_empty())
        .unwrap_or("  ".into());
    let line = text[..parent.range.start].rfind('\n').map_or(0, |i| i + 1);
    let outer = &text[line..][..text[line..].len() - text[line..].trim_start().len()];
    let inner = first(parent).unwrap_or(format!("{outer}{unit}"));
    let mut pretty = Vec::new();
    let format = serde_json::ser::PrettyFormatter::with_indent(unit.as_bytes());
    serde::Serialize::serialize(
        addition,
        &mut serde_json::Serializer::with_formatter(&mut pretty, format),
    )?;
    let pretty = String::from_utf8(pretty)?;
    let lines = pretty.lines().collect::<Vec<_>>();
    let mut data = String::new();
    for line in lines.get(1..lines.len() - 1).unwrap_or_default() {
        data.push('\n');
        data.push_str(&inner);
        data.push_str(line.strip_prefix(&unit).unwrap_or(line));
    }
    let rest = &text[parent.range.start + 1..parent.range.end];
    if !parent.properties.is_empty() {
        data.push(',');
    } else if !rest.contains('\n') {
        data.push('\n');
        data.push_str(outer);
    }
    Ok(data)
}

fn digest_of(server: &Value) -> String {
    hash(server.to_string())
}

/// The digests to keep for servers RigRune wrote, as they read back.
fn written<'a>(
    path: &Path,
    text: &str,
    h: &str,
    names: impl Iterator<Item = &'a String>,
) -> Result<BTreeMap<String, String>> {
    let doc = crate::inventory::parse_text(path, text)?;
    names
        .map(|name| {
            let server = entry(&doc, h, name).context("Missing deployed server")?;
            Ok((name.clone(), digest_of(server)))
        })
        .collect()
}

/// Whether someone changed this server after RigRune wrote it.
pub(crate) fn edited(receipt: &Owned, name: &str, server: &Value) -> bool {
    let (Owned::Patch { values, .. } | Owned::Native { values, .. }) = receipt else {
        return false;
    };
    values
        .get(name)
        .is_some_and(|digest| *digest != digest_of(server))
}

/// Whether every server RigRune wrote is still there as deployed. The rest
/// of the file belongs to its harness, which may rewrite it at any time.
pub(crate) fn intact(path: &Path, text: &str, receipt: &Owned) -> bool {
    let (digest, values) = match receipt {
        Owned::Patch { hooks, .. }
            if !crate::hooks::contains(
                text,
                &hooks.values().flatten().cloned().collect::<Vec<_>>(),
            ) && !hooks.is_empty() =>
        {
            return false;
        }
        Owned::Patch { digest, values, .. } | Owned::Native { digest, values, .. } => {
            (digest, values)
        }
        _ => return false,
    };
    if values.is_empty() {
        return hash(text) == *digest
            || matches!(receipt, Owned::Patch { entries, claude_digest, .. }
                if claude_entries_match(path, text, entries, claude_digest.as_deref()));
    }
    let Ok(doc) = crate::inventory::parse_text(path, text) else {
        return false;
    };
    values.iter().all(|(name, digest)| {
        crate::native::entry::servers(&doc, name).any(|server| digest_of(server) == *digest)
    })
}

/// Older libraries kept one digest for the servers in Claude Code's profile.
fn claude_entries_match(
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

/// What became of a server since RigRune wrote it.
#[derive(Clone, Copy, PartialEq)]
enum Fate {
    Same,
    Edited,
    Gone,
}

/// The fate of each deployed server, by name. `expected` renders a server
/// again for receipts from libraries that kept no digest of their own.
fn fates(
    path: &Path,
    text: &str,
    h: &str,
    receipt: &Owned,
    expected: impl Fn(&str) -> Option<Value>,
) -> Result<BTreeMap<String, Fate>> {
    let Owned::Patch {
        digest,
        entries,
        values,
        ..
    } = receipt
    else {
        bail!("Expected an MCP deployment")
    };
    let whole = hash(text) == *digest;
    let legacy = values.is_empty() && intact(path, text, receipt);
    let doc = crate::inventory::parse_text(path, text)?;
    Ok(entries
        .iter()
        .map(|(id, name)| {
            let fate = match (entry(&doc, h, name), values.get(name)) {
                (None, _) => Fate::Gone,
                (Some(server), Some(digest)) if digest_of(server) == *digest => Fate::Same,
                (Some(_), Some(_)) => Fate::Edited,
                (Some(_), None) if whole || legacy => Fate::Same,
                (Some(server), None) if expected(id).as_ref() == Some(server) => Fate::Same,
                _ => Fate::Edited,
            };
            (name.clone(), fate)
        })
        .collect())
}

/// The file without the servers RigRune wrote. Edited ones stay. None means
/// RigRune created the file and nothing else is in it.
fn without_patch(
    path: &Path,
    text: &str,
    h: &str,
    receipt: &Owned,
    fates: &BTreeMap<String, Fate>,
) -> Result<Option<String>> {
    let Owned::Patch {
        digest,
        start,
        len,
        created,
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
    // The original byte offsets no longer apply. Take out only the entries
    // that are still RigRune's, even if it created the file.
    let names = fates
        .iter()
        .filter(|(_, fate)| **fate == Fate::Same)
        .map(|(name, _)| name);
    Ok(Some(without_servers(path, text, h, names)?))
}

/// Return the servers that earlier deployments took out of a file, except
/// where another one stands in for them now. Also says what came back.
fn put_back(
    path: &Path,
    mut text: String,
    h: &str,
    saved: &BTreeMap<String, crate::deploy::replaced::Backup>,
    staying: &BTreeSet<&String>,
) -> Result<(String, Vec<String>)> {
    let mut backups = BTreeMap::<_, Vec<&String>>::new();
    for (name, backup) in saved {
        backups.entry(backup).or_default().push(name);
    }
    let mut notes = vec![];
    for ((file, digest), names) in backups {
        let now = crate::inventory::parse_text(path, &text)?;
        let missing = names
            .iter()
            .filter(|name| !staying.contains(*name) && entry(&now, h, name).is_none())
            .copied()
            .collect::<Vec<_>>();
        let Some(before) = read_text(file).ok().filter(|text| hash(text) == *digest) else {
            continue;
        };
        if missing.is_empty() {
            continue;
        }
        if missing.len() == names.len()
            && without_servers(path, &before, h, names.into_iter())? == text
        {
            // Nothing else changed, so the file can be as it was.
            text = before;
        } else {
            let doc = crate::inventory::parse_text(path, &before)?;
            let servers = missing
                .iter()
                .filter_map(|name| Some(((*name).clone(), entry(&doc, h, name)?.clone())))
                .collect::<BTreeMap<_, _>>();
            text = insert(Some(&text), h, &servers)?.0;
        }
        notes.extend(missing.iter().map(|name| {
            format!(
                "Put back · {name} in {} as it was before this deployment",
                path.display()
            )
        }));
    }
    Ok((text, notes))
}

/// The file without some named servers. Comments and other settings stay.
fn without_servers<'a>(
    path: &Path,
    text: &str,
    h: &str,
    names: impl Iterator<Item = &'a String>,
) -> Result<String> {
    let doc = crate::inventory::parse_text(path, text)?;
    let keys = names
        .map(|name| {
            if nested(&doc, h, name) {
                vec!["mcp", "servers", name]
            } else {
                vec![server_key(h), name]
            }
        })
        .collect::<Vec<_>>();
    crate::native::delete::remove_keys(path, text, &keys)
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
        let fates = fates(path, text, harness, receipt, |_| None)?;
        ensure!(
            fates.values().all(|fate| *fate == Fate::Same),
            "Update the deployment that uses {} first. Its MCP entries changed since",
            path.display()
        );
        // Text that RigRune created still has the edit applied to it.
        without_patch(path, text, harness, receipt, &fates)?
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
            values,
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
            *values = written(path, &body, harness, servers.keys())?;
            (body, hooks)
        }
        _ => bail!("Remove the deployment before editing this managed file"),
    };
    if !hooks.is_empty() {
        let written = hooks.values().flatten().cloned().collect::<Vec<_>>();
        ensure!(
            crate::hooks::contains(&body, &written),
            "Update the deployment that uses {} first. Its hooks changed since",
            path.display()
        );
    }
    Ok(body)
}

/// Deployed servers whose source now says something else.
pub(crate) fn outdated<'a>(
    path: &'a Path,
    h: &'a str,
    receipt: &'a Owned,
    ids: &'a BTreeSet<String>,
    inventory: &'a crate::inventory::Inventory,
    registry: &'a shared::Registry,
) -> impl Iterator<Item = &'a String> {
    let entries = match receipt {
        Owned::Patch { entries, .. }
        | Owned::Native {
            imports: entries, ..
        } => Some(entries),
        _ => None,
    };
    let doc = read_settings(path)
        .and_then(|text| crate::inventory::parse_text(path, &text))
        .unwrap_or_default();
    ids.iter().filter(move |id| {
        entries.and_then(|e| e.get(*id)).is_some_and(|name| {
            let current = entry(&doc, h, name);
            // A shared server's entry only names its private config.
            if registry.contains_key(*id) || shared::lookup(registry, id).is_some() {
                return current.and_then(stranded).is_some();
            }
            let source = inventory.items.iter().find(|r| &r.id == *id);
            let next = source.and_then(|item| translate(h, item).ok());
            next.is_some() && current != next.as_ref()
        })
    })
}

/// Where a settings file looks for RigRune, when nothing is there any more.
pub(crate) fn lost_program(path: &Path, receipt: &Owned) -> Option<String> {
    if !matches!(receipt, Owned::Patch { .. } | Owned::Native { .. }) {
        return None;
    }
    let text = read_settings(path).ok()?;
    let doc = crate::inventory::parse_text(path, &text).ok()?;
    stranded(&doc).map(str::to_owned)
}

/// The program an entry connects to a shared server with, when it is gone.
/// Moving from a Cargo install to a package leaves these behind.
fn stranded(value: &Value) -> Option<&str> {
    if let Some(command) = value.get("command")
        && native::connects(value)
    {
        let program = command.get(0).unwrap_or(command).as_str()?;
        let path = Path::new(program);
        return (path.is_absolute() && !path.exists()).then_some(program);
    }
    match value {
        Value::Object(map) => map.values().find_map(stranded),
        _ => None,
    }
}

pub struct Change {
    pub op: Option<Operation>,
    pub fingerprints: Vec<String>,
    pub message: Option<String>,
    /// What happens to servers that were edited or removed by hand.
    pub notes: Vec<String>,
}

pub fn reconcile(
    path: &Path,
    h: &str,
    receipt: Option<&Owned>,
    claims: BTreeSet<&String>,
    render: &shared::Render,
) -> Result<Change> {
    let current = match fs::symlink_metadata(path) {
        // Nothing is left to take out of a file whose link leads nowhere.
        Ok(_) if claims.is_empty() && !path.exists() => None,
        Ok(_) => {
            writable(&links::resolve(path)?)?;
            Some(read_settings(path)?)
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
        return native(path, h, receipt, claims, render);
    }
    let digest = current.as_ref().map(hash);
    let mut fingerprints = vec![digest.clone().unwrap_or_default()];
    let mut original = current.clone();
    let mut servers = BTreeMap::new();
    let mut names = BTreeMap::new();
    // Changed servers another deployment still claims. Leave them for its
    // own review and remember what RigRune wrote.
    let mut carried = BTreeMap::new();
    let mut notes = vec![];
    let mut owned_hooks = BTreeMap::new();
    let mut created_hooks = false;
    let mut had_servers = false;
    if let Some(receipt) = receipt {
        match receipt {
            Owned::Patch {
                entries,
                hooks,
                values,
                ..
            } => {
                owned_hooks = hooks.clone();
                had_servers = !entries.is_empty();
                let expected = |id: &str| {
                    let item = render.inventory.items.iter().find(|r| r.id == id)?;
                    render.server(item, h).ok()
                };
                let fates = match &current {
                    Some(text) => fates(path, text, h, receipt, expected)?,
                    None => entries.values().map(|n| (n.clone(), Fate::Gone)).collect(),
                };
                let doc = match &current {
                    Some(text) => {
                        original = without_patch(path, text, h, receipt, &fates)?;
                        crate::inventory::parse_text(path, text)?
                    }
                    None => Value::Null,
                };
                for (id, name) in entries {
                    let replaced = render.replacing.iter().any(|r| &r.name == name);
                    let fate = fates[name];
                    if !claims.contains(id) {
                        if fate == Fate::Edited && !replaced {
                            notes.push(format!(
                                "Left in place · {name} in {} was edited since it was deployed",
                                path.display()
                            ));
                        }
                        continue;
                    }
                    let own = render.renewing.contains(id) || render.changing(id);
                    match fate {
                        Fate::Same if !render.changing(id) => {
                            let prior = entry(&doc, h, name).context("Missing owned entry")?;
                            // Keep the reviewed version while its source is
                            // offline or under someone else's review.
                            let moved = stranded(prior).is_some();
                            if render.renewing.contains(id)
                                && (moved || shared::lookup(render.registry, id).is_none())
                                && expected(id).is_some_and(|next| next != *prior)
                            {
                                let why = if moved {
                                    "start RigRune from where it is now"
                                } else {
                                    "match its source"
                                };
                                notes.push(format!(
                                    "Update server · {name} in {} to {why}",
                                    path.display()
                                ));
                                continue;
                            }
                            servers.insert(name.clone(), prior.clone());
                            names.insert(id.clone(), name.clone());
                        }
                        Fate::Gone if own => notes.push(format!(
                            "Add again · {name} is no longer in {}",
                            path.display()
                        )),
                        Fate::Edited if own && !replaced => bail!(
                            "{name} was edited since it was deployed. Remove this deployment to keep the edit"
                        ),
                        Fate::Edited | Fate::Gone if !own => {
                            carried.insert(name.clone(), values.get(name).cloned());
                            names.insert(id.clone(), name.clone());
                        }
                        _ => {}
                    }
                }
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
    if let (Some(text), Some(_), Some(saved)) = (&original, &current, render.originals) {
        let staying = names.values().collect();
        let (text, back) = put_back(path, text.clone(), h, saved, &staying)?;
        original = Some(text);
        notes.extend(back);
    }
    let mut text = original.clone();
    if !hooks.is_empty() {
        let written = hooks.values().flatten().cloned().collect::<Vec<_>>();
        text = Some(crate::hooks::insert(
            text.as_deref().unwrap_or("{}"),
            &written,
        )?);
    }
    let (body, after) = if !servers.is_empty() || !carried.is_empty() {
        let (text, start, len) = if servers.is_empty() {
            (text.unwrap_or("{}".into()), 0, 0)
        } else {
            insert(text.as_deref(), h, &servers)?
        };
        ensure!(text.len() <= 2_000_000, "Result exceeds 2 MB");
        let mut values = written(path, &text, h, servers.keys())?;
        for (name, digest) in carried {
            // Without a digest of its own, only a changed one can be true.
            values.insert(name, digest.unwrap_or_default());
        }
        let next = Owned::Patch {
            digest: hash(&text),
            start,
            len,
            created: original.is_none(),
            claude_digest: None,
            entries: names,
            values,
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
    let mut message = Some(format!("{action} · {}", path.display()));
    if current == body && after.is_none() {
        // Nothing RigRune wrote is left to take out.
        message = notes
            .is_empty()
            .then(|| format!("Already gone · {what} in {}", path.display()));
    }
    let op = if current == body {
        // The file stays as it is, but RigRune may own more or less of it.
        match (receipt, after) {
            (Some(_), None) => Some(Operation::Forget(path.into())),
            (Some(was), Some(now)) if serde_json::to_value(was)? != serde_json::to_value(&now)? => {
                Some(Operation::Remember(path.into(), now))
            }
            _ => None,
        }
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
        message,
        notes,
    })
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    #[test]
    fn empty_files_take_servers_and_errors_never_quote_the_file() {
        let servers = BTreeMap::from([("docs".to_owned(), json!({"command": "docs"}))]);
        for text in ["", "\n", "// mine"] {
            let (body, start, len) = insert(Some(text), "Cursor", &servers).unwrap();
            unique_json(&body).unwrap();
            assert!(body[start..start + len].contains("docs"));
            assert_eq!(format!("{}{}", &body[..start], &body[start + len..]), text);
        }
        let error = unique_json("{\n \"key\": \"canary\" 1\n}").err().unwrap();
        assert_eq!(error.to_string(), "Invalid JSON on line 2");
        let error = toml_table("a = 1\nkey = canary").unwrap_err();
        assert_eq!(error.to_string(), "Invalid TOML on line 2");
    }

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
