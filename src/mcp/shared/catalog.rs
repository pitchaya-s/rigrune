//! Report matches and conflicts without returning arguments or credentials.
use super::{
    Mode,
    consolidate::{Member, include_missing, lookup},
    eligible, identity,
};
use crate::{
    State,
    inventory::{Inventory, Resource},
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Where a remote server lives. Its query and sign-in can hold credentials.
fn address(server: &Value) -> Option<String> {
    let url = crate::mcp::definition::URLS
        .iter()
        .find_map(|key| server.get(*key)?.as_str())?;
    let (scheme, rest) = url.split(['?', '#']).next()?.split_once("://")?;
    let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let host = host.rsplit('@').next()?;
    Some(format!("{scheme}://{host}{path}"))
}

pub fn list(mut inv: Inventory, state: &State) -> Value {
    include_missing(&mut inv, &state.sharing);
    let visible: Vec<_> = inv
        .items
        .iter()
        .filter(|r| {
            r.kind == "MCP"
                && (state.sharing.contains_key(&r.id) || lookup(&state.sharing, &r.id).is_none())
        })
        .collect();
    let mut by_command = BTreeMap::<String, Vec<&Resource>>::new();
    let mut by_name = BTreeMap::<&str, Vec<&Resource>>::new();
    for &item in &visible {
        by_name.entry(&item.name).or_default().push(item);
        if let Ok(definition) = eligible(item) {
            by_command
                .entry(identity(&definition).to_string())
                .or_default()
                .push(item);
        }
    }
    let mut rows = vec![];
    for item in visible {
        let setting = state.sharing.get(&item.id);
        let checked = eligible(item);
        let members = setting.map(|s| &s.members);
        let targets = state
            .assignments
            .iter()
            .filter(|a| {
                a.claims
                    .values()
                    .flatten()
                    .any(|id| id == &item.id || members.is_some_and(|m| m.contains_key(id)))
            })
            .map(|a| &a.target)
            .collect::<Vec<_>>();
        let mut matches = vec![];
        let mut conflicts = vec![];
        let mut compared = std::collections::BTreeSet::new();
        if let Ok(definition) = &checked {
            let own = Member::inspect(item, state);
            for &other in &by_command[&identity(definition).to_string()] {
                if item.id == other.id {
                    continue;
                }
                compared.insert(&other.id);
                let reason = if state.sharing.contains_key(&other.id) {
                    Some("Already shared. Open that server to add a match.".into())
                } else if let Err(e) = &own {
                    Some(e.to_string())
                } else {
                    Member::inspect(other, state).err().map(|e| e.to_string())
                };
                if let Some(reason) = reason {
                    conflicts.push(json!({"id":other.id,"reason":reason}));
                } else {
                    matches.push(&other.id)
                }
            }
        }
        for &other in &by_name[item.name.as_str()] {
            if item.id == other.id || compared.contains(&other.id) {
                continue;
            }
            let reason = checked
                .as_ref()
                .err()
                .map(|e| e.to_string())
                .or_else(|| eligible(other).err().map(|e| e.to_string()))
                .unwrap_or_else(|| "Command or arguments differ.".into());
            conflicts.push(json!({"id":other.id,"reason":reason}));
        }
        let config = setting.map(|s| s.config());
        let changed =
            matches!((&config, &checked), (Some(Ok(c)), Ok(d)) if identity(c) != identity(d));
        let reason = match (&config, &checked) {
            (Some(Err(e)), _) => Some(e.to_string()),
            (_, Err(e)) if setting.is_none() => Some(e.to_string()),
            _ => None,
        };
        let program = match (&config, &checked) {
            (Some(Ok(c)), _) => Some(c["command"].clone()),
            (None, Ok(d)) => Some(d["command"].clone()),
            _ => None,
        };
        rows.push(json!({
            "id": item.id,
            "name": item.name,
            "path": item.path,
            "scope": item.scope,
            "mode": setting.map_or(Mode::Dedicated, |s| s.mode),
            "idle": setting.map_or(300, |s| s.idle),
            "program": program,
            // A shared config holds its values instead.
            "variables": setting.is_none().then(|| crate::mcp::reads(item)),
            "address": setting.is_none().then(|| item.server.as_ref().and_then(address)),
            "changed": changed,
            "reason": reason,
            "targets": targets,
            "members": members,
            "matches": matches,
            "conflicts": conflicts,
        }));
    }
    Value::Array(rows)
}
