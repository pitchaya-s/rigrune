//! The commands that agents ran lately, and which rule each harness has for
//! them. Only how a command starts leaves the logs, and nothing is kept.
use super::{DAYS, logs::ran, shell};
use crate::{Catalog, permissions};
use anyhow::Result;
use serde_json::{Map, Value, json};
use std::{path::Path, time::SystemTime};
use time::OffsetDateTime;

/// Enough to find everything worth a rule, also in a year of scripts.
const SHOWN: usize = 1000;

pub(crate) fn report(
    home: &Path,
    catalog: &Catalog,
    harnesses: Option<&[String]>,
    now: SystemTime,
) -> Result<Value> {
    let today = OffsetDateTime::from(now).date();
    let since = (today - time::Duration::days(DAYS as i64 - 1)).to_string();
    let found = ran::read(home, catalog, harnesses, &since, now);
    let rules = permissions::Known::read(home, catalog);
    let mut commands = found
        .commands
        .into_iter()
        .filter(|(command, _)| permissions::words(command).is_ok())
        .map(|(command, harnesses)| {
            let risk = shell::risk(&command);
            let count = harnesses.values().map(|(count, _)| count).sum::<u64>();
            let last = harnesses.values().map(|(_, last)| last).max().cloned();
            // One that nothing decides about yet comes first.
            let open = harnesses.keys().any(|h| rules.lacks(h, &command));
            let cells = harnesses.iter().map(|(harness, (count, _))| {
                let decision = rules.decide(harness, &command);
                let cell = json!({"count": count, "decision": decision});
                (harness.to_string(), cell)
            });
            let row = json!({
                "command": command,
                "why": risk.map(|(_, why)| why),
                "count": count,
                "last": last,
                "harnesses": cells.collect::<Map<_, _>>(),
            });
            let place = risk.map_or(usize::MAX, |(at, _)| at);
            (
                (risk.is_none(), !open, place, std::cmp::Reverse(count)),
                row,
            )
        })
        .collect::<Vec<_>>();
    commands.sort_by_key(|(order, _)| *order);
    let total = commands.len();
    let commands = commands.into_iter().take(SHOWN).map(|(_, row)| row);
    Ok(json!({
        "days": DAYS,
        "since": since,
        "recorded": found.sessions,
        "total": total,
        "commands": commands.collect::<Vec<_>>(),
    }))
}
