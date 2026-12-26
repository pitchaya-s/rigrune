//! Codex writes its limits into the log of every session, so the history
//! starts before RigRune does.
use super::{Period, SAME, now, put};
use crate::{
    Catalog,
    library::{sync::each, usage::recent},
};
use anyhow::Result;
use rusqlite::{Connection, TransactionBehavior};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::{BufRead, BufReader, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::SystemTime,
};

#[derive(Deserialize)]
struct Line {
    timestamp: Value,
    payload: Payload,
}
#[derive(Deserialize)]
struct Payload {
    rate_limits: Option<Limits>,
}
#[derive(Deserialize)]
struct Limits {
    /// Some models have a limit of their own, with another name.
    limit_id: Option<String>,
    primary: Option<Window>,
    secondary: Option<Window>,
}
#[derive(Deserialize)]
struct Window {
    used_percent: f64,
    window_minutes: Option<i64>,
    resets_at: Option<i64>,
}

/// Read what is new in the logs.
pub(super) fn update(db: &mut Connection, home: &Path, catalog: &Catalog) -> Result<()> {
    let known = db
        .prepare("SELECT name,size FROM sources")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<HashMap<String, i64>>>()?;
    let mut names = HashSet::new();
    let mut new = Vec::<(PathBuf, String, i64)>::new();
    for dir in [".codex/sessions", ".codex/archived_sessions"] {
        let dir = catalog.at_home(home, dir);
        recent(&dir, 6, 366, SystemTime::now(), &mut |path| {
            let size = path.metadata().map(|m| m.len() as i64).unwrap_or_default();
            if path.extension().is_none_or(|e| e != "jsonl") {
                return;
            }
            let name = path.to_string_lossy().into_owned();
            // A log only grows, so go on where the last read ended.
            let read = known.get(&name).copied().unwrap_or_default();
            if read != size {
                let from = if read < size { read } else { 0 };
                new.push((path, name.clone(), from));
            }
            names.insert(name);
        });
    }
    let found = each(&new, |(path, _, from)| read(path, *from).ok());
    let write = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    for ((_, name, _), found) in new.iter().zip(found) {
        // Try again another time.
        let Some((end, periods)) = found else {
            continue;
        };
        for period in &periods {
            put(&write, period, false)?;
        }
        write.execute(
            "INSERT OR REPLACE INTO sources VALUES(?1,?2)",
            rusqlite::params![name, end],
        )?;
    }
    for name in known.keys().filter(|name| !names.contains(*name)) {
        write.execute("DELETE FROM sources WHERE name=?1", [name])?;
    }
    write.commit()?;
    Ok(())
}

/// The periods in one log, and where its last whole line ends.
fn read(path: &Path, from: i64) -> Result<(i64, Vec<Period>)> {
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(from as u64))?;
    let mut reader = BufReader::with_capacity(1 << 16, file);
    let (mut end, mut line, mut periods) = (from, Vec::new(), Vec::<Period>::new());
    let tag = memchr::memmem::Finder::new(b"\"token_count\"");
    loop {
        line.clear();
        let size = reader.read_until(b'\n', &mut line)?;
        if line.last() != Some(&b'\n') {
            return Ok((end, periods));
        }
        end += size as i64;
        if tag.find(&line[..line.len().min(200)]).is_none() {
            continue;
        }
        let Ok(Line { timestamp, payload }) = serde_json::from_slice(&line) else {
            continue;
        };
        let (Some(time), Some(limits)) = (super::seconds(&timestamp), payload.rate_limits) else {
            continue;
        };
        if limits.limit_id.is_some_and(|id| id != "codex") || time > now() {
            continue;
        }
        for window in [limits.primary, limits.secondary].into_iter().flatten() {
            let (Some(minutes), Some(reset)) = (window.window_minutes, window.resets_at) else {
                continue;
            };
            let mut before = periods.iter_mut().rev();
            let same = before.find(|p| p.minutes == minutes && (p.reset - reset).abs() <= SAME);
            match same {
                Some(p) => {
                    p.last = p.last.max(time);
                    p.percent = p.percent.max(window.used_percent);
                }
                None if window.used_percent >= 1. => periods.push(Period {
                    tool: "Codex".into(),
                    minutes,
                    reset,
                    first: time,
                    last: time,
                    percent: window.used_percent,
                    ..Default::default()
                }),
                None => {}
            }
        }
    }
}
