//! Which skills, agents, commands and MCP servers were used lately, and what
//! each one adds to the start of a session. Only names, folders and dates
//! leave the session logs.
pub(super) mod commands;
pub(super) mod logs;
mod plugins;
mod shell;
pub(super) mod weight;

use super::checkout;
use crate::{
    Catalog,
    inventory::{Inventory, Resource},
};
use anyhow::Result;
use logs::{Call, Kind};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    time::{Duration, SystemTime},
};
use time::OffsetDateTime;

/// Claude Code deletes sessions after 30 days unless told otherwise, so a
/// longer period would compare harnesses with different histories.
const DAYS: u64 = 30;

#[derive(Default, Serialize)]
struct Item {
    #[serde(skip_serializing_if = "Option::is_none")]
    last: Option<String>,
    /// Calls per harness.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    uses: BTreeMap<&'static str, u64>,
    /// Estimated tokens at the start of a session, per harness.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    tokens: BTreeMap<&'static str, u64>,
    /// Harnesses that load this in every session and never used it. A project
    /// resource costs nothing elsewhere, so only Home counts.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    unused: Vec<&'static str>,
    /// The same, for one that another harness did use.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    idle: Vec<&'static str>,
}

/// Harnesses whose logs name this kind of resource each time it's used, so one
/// that isn't there is unused. Cursor's transcripts aren't known well enough
/// for that, and OpenCode doesn't name commands.
fn recorded(kind: Kind, harness: &str) -> bool {
    match kind {
        Kind::Skill | Kind::Agent | Kind::Mcp => harness != "Cursor",
        // The others don't tell the model about commands.
        Kind::Command => matches!(harness, "Claude Code" | "Grok"),
    }
}

fn kind(item: &Resource) -> Option<Kind> {
    Some(match item.kind {
        "Skill" => Kind::Skill,
        "Agent" => Kind::Agent,
        "Command" => Kind::Command,
        "MCP" if item.scope != "Paused" => Kind::Mcp,
        _ => return None,
    })
}

/// Harnesses replace characters in server names before building tool names.
fn plain(kind: Kind, name: &str) -> String {
    match kind {
        Kind::Mcp => name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect::<String>()
            .to_lowercase(),
        _ => name.to_owned(),
    }
}

/// Whether this harness reads the item in the folder a session ran in.
fn reads(item: &Resource, harness: &str, cwd: &str) -> bool {
    item.locations.iter().any(|(place, readers)| {
        readers.contains(&harness)
            && (cwd.is_empty() || !place.starts_with('/') || Path::new(cwd).starts_with(place))
    })
}

/// Files that changed within the period may simply be too new to have a use.
fn settled(path: &Path, now: SystemTime) -> bool {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(path).is_ok_and(|m| {
        let changed = SystemTime::UNIX_EPOCH + Duration::from_secs(m.ctime().max(0) as u64);
        now.duration_since(changed)
            .is_ok_and(|age| age.as_secs() >= DAYS * 86400)
    })
}

pub(super) fn report(
    home: &Path,
    catalog: &Catalog,
    inv: &Inventory,
    harnesses: Option<&[String]>,
    now: SystemTime,
) -> Result<Value> {
    let today = OffsetDateTime::from(now).date();
    let since = (today - time::Duration::days(DAYS as i64 - 1)).to_string();
    let servers = inv
        .items
        .iter()
        .filter(|i| i.kind == "MCP")
        .map(|i| plain(Kind::Mcp, &i.name))
        .collect::<BTreeSet<_>>();
    let logs = logs::read(home, catalog, harnesses, &since, now, &servers);

    let mut named = BTreeMap::<(Kind, String), Vec<usize>>::new();
    let mut items = Vec::with_capacity(inv.items.len());
    let off = weight::Off::read(home, catalog);
    for (i, item) in inv.items.iter().enumerate() {
        let text = weight::text(item);
        let fields = weight::fields(item, &text);
        items.push(Item {
            tokens: weight::tokens(home, item, &text, &fields, &off),
            ..Default::default()
        });
        let Some(kind) = kind(item) else { continue };
        let mut names = BTreeSet::from([plain(kind, &item.name)]);
        if matches!(kind, Kind::Agent | Kind::Command) {
            let stem = item.path.file_stem().unwrap_or_default();
            let stem = stem.to_string_lossy();
            // Copilot's agents are in files such as `review.agent.md`.
            names = BTreeSet::from([stem.trim_end_matches(".agent").to_owned()]);
        }
        if matches!(kind, Kind::Agent | Kind::Skill)
            && let Some(name) = fields.get("name").and_then(Value::as_str)
        {
            names.insert(name.to_owned());
        }
        for name in names {
            named.entry((kind, name)).or_default().push(i);
        }
    }
    for (
        Call {
            harness,
            kind,
            name,
            cwd,
        },
        (count, time),
    ) in &logs.calls
    {
        // Work in a Git worktree uses what its repository has.
        let main = checkout::main(home, Path::new(cwd));
        let main = main.to_string_lossy();
        // Claude Code runs commands and skills through the same names.
        let kinds: &[Kind] = match kind {
            Kind::Skill => &[Kind::Skill, Kind::Command],
            Kind::Command => &[Kind::Command, Kind::Skill],
            other => std::slice::from_ref(other),
        };
        for kind in kinds {
            for &i in named
                .get(&(*kind, plain(*kind, name)))
                .into_iter()
                .flatten()
                .filter(|&&i| {
                    [cwd, &*main]
                        .iter()
                        .any(|dir| reads(&inv.items[i], harness, dir))
                })
            {
                *items[i].uses.entry(harness).or_default() += count;
                if items[i].last.as_ref().is_none_or(|last| last < time) {
                    items[i].last = Some(time.clone());
                }
            }
        }
    }
    let mut found = BTreeMap::new();
    for (entry, item) in items.iter_mut().zip(&inv.items) {
        if let Some(kind) = kind(item)
            // A settings file changes for reasons unrelated to one server.
            && (kind == Kind::Mcp || settled(&weight::document(item), now))
        {
            let idle = logs
                .sessions
                .iter()
                .copied()
                .filter(|h| {
                    recorded(kind, h)
                        && !entry.uses.contains_key(h)
                        // One that isn't listed costs nothing until someone starts it.
                        && (kind == Kind::Mcp || entry.tokens.contains_key(h))
                        && item.locations.get("Home").is_some_and(|r| r.contains(h))
                })
                .collect();
            match entry.uses.is_empty() {
                true => entry.unused = idle,
                false => entry.idle = idle,
            }
        }
    }
    for (entry, item) in items.into_iter().zip(&inv.items) {
        if entry.last.is_some() || !entry.tokens.is_empty() || !entry.unused.is_empty() {
            found.insert(&item.id, entry);
        }
    }
    let plugins = match harnesses {
        Some(list) if !list.iter().any(|name| name == "Claude Code") => vec![],
        _ => plugins::read(home, catalog, logs.calls.iter().map(|(c, (_, at))| (c, at))),
    };
    Ok(json!({
        "days": DAYS,
        "since": since,
        "recorded": logs.sessions,
        "items": found,
        "plugins": plugins,
    }))
}

#[cfg(test)]
mod tests;
