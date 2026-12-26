//! What became of usage limits: when each one refilled, how much of it was
//! still unused, and what happened to saved resets. It comes from what the
//! harnesses report and from Codex's own logs, and stays in a small database
//! on this computer.
mod logs;

use crate::Catalog;
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::Path,
    time::Duration,
};
use time::OffsetDateTime;

const FILE: &str = "limits.db";
const VERSION: i64 = 1;
/// Readings of the same window give reset times that are seconds apart.
const SAME: i64 = 900;
/// A refill counts as early when it was due later than this.
const EARLY: i64 = 600;
/// Sessions that run side by side repeat an old reading for a while.
const STALE: i64 = 3600;
const DAY: i64 = 86400;

/// One limit from one refill to the next.
#[derive(Clone, Debug, Default)]
struct Period {
    tool: String,
    /// Empty when a log doesn't say.
    account: String,
    label: String,
    /// How long the window is, or 0.
    minutes: i64,
    start: i64,
    reset: i64,
    /// When it was read first and last, and the most that was used.
    first: i64,
    last: i64,
    percent: f64,
}

impl Period {
    fn long(&self) -> bool {
        match self.minutes {
            0 => self.reset - self.first > 2 * DAY,
            minutes => minutes * 60 > DAY,
        }
    }
}

/// A saved reset that is no longer there.
struct Gone {
    tool: String,
    account: String,
    expires: Option<i64>,
    /// It was used between these two.
    seen: i64,
    gone: i64,
}

pub(super) fn now() -> i64 {
    OffsetDateTime::now_utc().unix_timestamp()
}

/// Seconds since 1970 of a time such as `2026-12-26T06:30:00Z`.
pub(super) fn seconds(time: &Value) -> Option<i64> {
    use time::format_description::well_known::Rfc3339;
    let time = OffsetDateTime::parse(time.as_str()?, &Rfc3339).ok()?;
    Some(time.unix_timestamp())
}

fn list<'a>(value: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    value[key].as_array().into_iter().flatten()
}

fn list_mut<'a>(value: Option<&'a mut Value>, key: &str) -> impl Iterator<Item = &'a mut Value> {
    let list = value.and_then(|v| v.get_mut(key)?.as_array_mut());
    list.into_iter().flatten()
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

/// Add what follows from the readings to each account, and remember them.
/// Without a place to write, the accounts are still right.
pub(super) fn note(root: &Path, accounts: &mut [Value]) {
    let now = now();
    for account in accounts.iter_mut() {
        if let Some(until) = used_up(account) {
            account["usedUp"] = json!({ "until": until });
        }
        for limit in list_mut(Some(account), "limits") {
            pace(limit, now);
        }
    }
    let worth = |a: &Value| list(a, "limits").next().is_some() || a["resets"].is_object();
    if accounts.iter().any(worth) {
        let _ = remember(root, accounts, now);
    }
    for account in accounts {
        // Only this side needs these.
        if let Some(account) = account.as_object_mut() {
            account.remove("allowed");
        }
        for item in list_mut(account.get_mut("resets"), "items") {
            item.as_object_mut().map(|item| item.remove("id"));
        }
    }
}

/// Whether what the plan includes is used up, and until when if that is known.
/// Credits that cost extra don't count as room.
fn used_up(account: &Value) -> Option<Option<i64>> {
    // A limit on one model leaves the others.
    let general = |l: &&Value| {
        !matches!(
            l["label"].as_str(),
            Some("Sonnet weekly" | "Weekly model limit" | "Completions")
        )
    };
    let limits = list(account, "limits").filter(general).collect::<Vec<_>>();
    let full = limits
        .iter()
        .filter(|l| l["percent"].as_f64() >= Some(100.))
        .collect::<Vec<_>>();
    let resets = full.iter().map(|l| l["reset"].as_i64());
    if account["tool"] == "Antigravity" {
        // Every limit there is for some of the models.
        let all = !limits.is_empty() && full.len() == limits.len();
        return all.then(|| resets.flatten().min());
    }
    let blocked = match account["allowed"].as_bool() {
        Some(allowed) => !allowed,
        None => !full.is_empty(),
    };
    let known = resets.collect::<Option<Vec<_>>>().unwrap_or_default();
    blocked.then(|| known.into_iter().max())
}

/// Where a limit ends up if use goes on as it did in this window.
fn pace(limit: &mut Value, now: i64) {
    let (Some(percent), Some(minutes), Some(reset)) = (
        limit["percent"].as_f64(),
        limit["minutes"].as_i64(),
        limit["reset"].as_i64(),
    ) else {
        return;
    };
    let window = minutes * 60;
    let passed = window - (reset - now);
    // The first messages say little about the rest.
    if reset <= now || passed < window / 20 || !(3. ..100.).contains(&percent) {
        return;
    }
    let out = now + ((100. - percent) * passed as f64 / percent) as i64;
    if out < reset {
        limit["runsOut"] = out.into();
    } else {
        limit["projected"] = (percent * window as f64 / passed as f64).round().into();
    }
}

fn open(root: &Path) -> Result<Connection> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(root)?;
    let path = root.join(FILE);
    // Nobody else may read it, from before there is anything in it.
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(&path)?;
    let mut db = Connection::open(&path)?;
    // The window reads several harnesses at the same time.
    db.busy_timeout(Duration::from_secs(20))?;
    let version = |db: &Connection| -> rusqlite::Result<i64> {
        db.pragma_query_value(None, "user_version", |r| r.get(0))
    };
    if version(&db)? != VERSION {
        let setup = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if version(&setup)? == 0 {
            setup.execute_batch(&format!(
                "CREATE TABLE periods(id INTEGER PRIMARY KEY, tool TEXT, account TEXT, label TEXT,
                   minutes INTEGER, start INTEGER, reset INTEGER, first INTEGER, last INTEGER, percent REAL);
                 CREATE INDEX periods_reset ON periods(tool, label, minutes, reset);
                 CREATE TABLE sources(name TEXT PRIMARY KEY, size INTEGER) WITHOUT ROWID;
                 CREATE TABLE saved(tool TEXT, account TEXT, id TEXT, expires INTEGER, seen INTEGER,
                   gone INTEGER, PRIMARY KEY(tool, account, id)) WITHOUT ROWID;
                 CREATE TABLE attempts(tool TEXT, account TEXT, key TEXT, credit TEXT, time INTEGER,
                   PRIMARY KEY(tool, account)) WITHOUT ROWID;
                 PRAGMA user_version={VERSION};"
            ))?;
        }
        setup.commit()?;
    }
    Ok(db)
}

fn remember(root: &Path, accounts: &[Value], now: i64) -> Result<()> {
    let mut db = open(root)?;
    let write = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    for account in accounts {
        let tool = text(&account["tool"]);
        let name = text(&account["name"]).to_lowercase();
        for limit in list(account, "limits") {
            let (Some(percent), Some(reset)) = (limit["percent"].as_f64(), limit["reset"].as_i64())
            else {
                continue;
            };
            let reading = Period {
                tool: tool.clone(),
                account: name.clone(),
                label: text(&limit["label"]),
                minutes: limit["minutes"].as_i64().unwrap_or_default(),
                start: 0,
                reset,
                first: now,
                last: now,
                percent,
            };
            put(&write, &reading, true)?;
        }
        let resets = &account["resets"];
        let Some(items) = resets["items"].as_array() else {
            continue;
        };
        for item in items {
            write.execute(
                "INSERT INTO saved VALUES(?1,?2,?3,?4,?5,NULL)
                 ON CONFLICT DO UPDATE SET expires=?4, seen=?5, gone=NULL",
                params![tool, name, text(&item["id"]), item["expires"].as_i64(), now],
            )?;
        }
        // A list can be shorter than the number of resets.
        if resets["count"].as_u64() == Some(items.len() as u64) {
            write.execute(
                "UPDATE saved SET gone=?3 WHERE tool=?1 AND account=?2 AND seen<?3 AND gone IS NULL",
                params![tool, name, now],
            )?;
        }
    }
    write.commit()?;
    Ok(())
}

/// Add a reading to the period it belongs to, or start one. `live` is what a
/// harness says now, and not something from a log.
fn put(db: &Connection, reading: &Period, live: bool) -> Result<()> {
    let r = reading;
    let found = db
        .query_row(
            "SELECT id,percent FROM periods WHERE tool=?1 AND label=?2 AND minutes=?3
             AND reset BETWEEN ?4 AND ?5 AND (account=?6 OR account='' OR ?6='')
             ORDER BY start DESC, id DESC LIMIT 1",
            params![
                r.tool,
                r.label,
                r.minutes,
                r.reset - SAME,
                r.reset + SAME,
                r.account
            ],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, f64>(1)?)),
        )
        .optional()?;
    let mut start = match r.minutes {
        0 => r.first,
        minutes => r.reset - minutes * 60,
    };
    if let Some((id, percent)) = found {
        // Claude keeps the day of a weekly limit when it refills early.
        let refilled = live && r.percent <= percent / 2. && r.percent <= percent - 10.;
        if !refilled {
            db.execute(
                "UPDATE periods SET first=min(first,?2), last=max(last,?3), percent=max(percent,?4),
                 account=CASE account WHEN '' THEN ?5 ELSE account END WHERE id=?1",
                params![id, r.first, r.last, r.percent, r.account],
            )?;
            return Ok(());
        }
        start = r.first;
    } else if r.percent < 1. {
        // The reset time of an unused limit moves along with the clock.
        return Ok(());
    }
    db.execute(
        "INSERT INTO periods(tool,account,label,minutes,start,reset,first,last,percent)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        params![
            r.tool, r.account, r.label, r.minutes, start, r.reset, r.first, r.last, r.percent
        ],
    )?;
    Ok(())
}

/// The refills of the last year, the latest first.
pub(super) fn report(
    root: &Path,
    home: &Path,
    catalog: &Catalog,
    harnesses: Option<&[String]>,
) -> Result<Value> {
    let wanted = |tool: &str| harnesses.is_none_or(|list| list.iter().any(|s| s == tool));
    let now = now();
    let mut db = open(root)?;
    if wanted("Codex") {
        logs::update(&mut db, home, catalog)?;
    }
    let mut periods = db
        .prepare(
            "SELECT tool,account,label,minutes,start,reset,first,last,percent FROM periods
             WHERE last>?1 ORDER BY start, id",
        )?
        .query_map([now - 366 * DAY], |r| {
            Ok(Period {
                tool: r.get(0)?,
                account: r.get(1)?,
                label: r.get(2)?,
                minutes: r.get(3)?,
                start: r.get(4)?,
                reset: r.get(5)?,
                first: r.get(6)?,
                last: r.get(7)?,
                percent: r.get(8)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    periods.retain(|p| wanted(&p.tool));
    let mut gone = db
        .prepare("SELECT tool,account,expires,seen,gone FROM saved WHERE gone>?1")?
        .query_map([now - 366 * DAY], |r| {
            Ok(Gone {
                tool: r.get(0)?,
                account: r.get(1)?,
                expires: r.get(2)?,
                seen: r.get(3)?,
                gone: r.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    gone.retain(|g| wanted(&g.tool));
    let mut since = BTreeMap::<&str, i64>::new();
    for p in &periods {
        let first = since.entry(&p.tool).or_insert(p.first);
        *first = p.first.min(*first);
    }
    Ok(json!({"rows": events(&periods, &gone, now), "since": since}))
}

/// Both are from one account, as far as is known.
fn alike(a: &str, b: &str) -> bool {
    a.is_empty() || b.is_empty() || a == b
}

/// How each period ended. `periods` are in the order they started.
fn events(periods: &[Period], gone: &[Gone], now: i64) -> Vec<Value> {
    // A refill, with the last time that the limit was read before it.
    let mut rows = Vec::<(i64, Value)>::new();
    // The longest first, so what refills with it joins its row.
    let mut windows = periods
        .iter()
        .map(|p| (-p.minutes, p.label != "Weekly", &p.label, &p.tool))
        .collect::<Vec<_>>();
    windows.sort_unstable();
    windows.dedup();
    for (minutes, _, label, tool) in windows {
        let same = |p: &&Period| (-p.minutes, &p.label, &p.tool) == (minutes, label, tool);
        let chain = periods.iter().filter(same).collect::<Vec<_>>();
        for (i, p) in chain.iter().enumerate() {
            let next = chain[i + 1..]
                .iter()
                .find(|q| alike(&p.account, &q.account));
            // Two accounts took turns, so neither ended the other.
            if next.is_some_and(|q| p.last > q.first + STALE) {
                continue;
            }
            let (kind, at) = match next {
                Some(q) if q.start < p.reset - EARLY => ("early", q.start),
                // What refills every few hours isn't news.
                _ if p.reset > now || !p.long() => continue,
                _ => ("due", p.reset),
            };
            let limit = json!({
                "label": (!label.is_empty()).then_some(label),
                "minutes": (p.minutes > 0).then_some(p.minutes),
                "unused": 100. - p.percent.min(100.),
            });
            let together = |(_, row): &&mut (i64, Value)| {
                row["tool"] == **tool
                    && row["kind"] == kind
                    && alike(row["account"].as_str().unwrap_or_default(), &p.account)
                    && (row["at"].as_i64().unwrap_or_default() - at).abs() <= SAME
                    && list(row, "limits")
                        .all(|l| l["label"] != limit["label"] || l["minutes"] != limit["minutes"])
            };
            if let Some((_, row)) = rows.iter_mut().find(together) {
                row["limits"].as_array_mut().unwrap().push(limit);
                continue;
            }
            let mut row = json!({"tool": tool, "account": p.account, "kind": kind, "at": at, "limits": [limit]});
            if kind == "early" {
                row["early"] = (p.reset - at).into();
            }
            rows.push((p.last, row));
        }
    }
    for g in gone {
        let refill = |(before, row): &&mut (i64, Value)| {
            row["tool"] == *g.tool
                && row["kind"] == "early"
                && alike(row["account"].as_str().unwrap_or_default(), &g.account)
                && *before <= g.gone + EARLY
                && row["at"].as_i64() >= Some(g.seen - EARLY)
        };
        // The first one after it, and the rows aren't in order yet.
        let refill = rows.iter_mut().filter(|row| refill(row));
        if let Some((_, row)) = refill.min_by_key(|(_, row)| row["at"].as_i64()) {
            row["kind"] = "used".into();
            row["account"] = g.account.clone().into();
            continue;
        }
        let expired = g.expires.filter(|t| *t <= g.gone);
        let kind = if expired.is_some() { "expired" } else { "used" };
        let row = json!({"tool": g.tool, "account": g.account, "kind": kind,
            "at": expired.unwrap_or(g.gone), "limits": []});
        rows.push((0, row));
    }
    rows.sort_by_key(|(_, row)| std::cmp::Reverse(row["at"].as_i64()));
    rows.into_iter().map(|(_, row)| row).collect()
}

/// A try to use a saved reset that had no answer yet.
pub(super) struct Attempt {
    pub key: String,
    pub credit: Option<String>,
}

/// The try that is still open, or else a new one for `credit`. The second
/// value is false for a new one.
pub(super) fn attempt(
    root: &Path,
    tool: &str,
    account: &str,
    credit: Option<&str>,
) -> Result<(Attempt, bool)> {
    let mut db = open(root)?;
    let write = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let found = write
        .query_row(
            "SELECT key,credit FROM attempts WHERE tool=?1 AND account=?2 AND time>?3",
            params![tool, account, now() - DAY],
            |r| {
                Ok(Attempt {
                    key: r.get(0)?,
                    credit: r.get(1)?,
                })
            },
        )
        .optional()?;
    if let Some(open) = found {
        return Ok((open, true));
    }
    let key = uuid()?;
    write.execute(
        "INSERT OR REPLACE INTO attempts VALUES(?1,?2,?3,?4,?5)",
        params![tool, account, key, credit, now()],
    )?;
    write.commit()?;
    let credit = credit.map(str::to_owned);
    Ok((Attempt { key, credit }, false))
}

/// The try had an answer. `used` is the reset that is gone because of it.
pub(super) fn settle(root: &Path, tool: &str, account: &str, used: Option<&str>) -> Result<()> {
    let mut db = open(root)?;
    let write = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    write.execute(
        "DELETE FROM attempts WHERE tool=?1 AND account=?2",
        [tool, account],
    )?;
    if let Some(id) = used {
        let now = now();
        write.execute(
            "INSERT INTO saved VALUES(?1,?2,?3,NULL,?4,?4)
             ON CONFLICT DO UPDATE SET seen=?4, gone=?4",
            params![tool, account, id, now],
        )?;
    }
    write.commit()?;
    Ok(())
}

fn uuid() -> Result<String> {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).map_err(|_| anyhow::anyhow!("No entropy"))?;
    b[6] = b[6] & 0x0f | 0x40;
    b[8] = b[8] & 0x3f | 0x80;
    let hex = b.iter().map(|b| format!("{b:02x}")).collect::<String>();
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 3600;
    /// Weekly limits start here.
    const MONDAY: i64 = 1_797_811_200;

    fn period(account: &str, minutes: i64, start: i64, last: i64, percent: f64) -> Period {
        Period {
            tool: "Codex".into(),
            account: account.into(),
            minutes,
            start,
            reset: start + minutes * 60,
            first: start,
            last,
            percent,
            ..Default::default()
        }
    }
    fn kinds(periods: &[Period], gone: &[Gone], now: i64) -> Vec<(String, i64, usize)> {
        let rows = events(periods, gone, now);
        let row = |r: &Value| {
            let limits = r["limits"].as_array().unwrap().len();
            (text(&r["kind"]), r["at"].as_i64().unwrap(), limits)
        };
        rows.iter().map(row).collect()
    }

    #[test]
    fn a_refill_is_early_on_time_or_not_known() {
        let week = 10080;
        let now = MONDAY + 30 * DAY;
        let first = period("", week, MONDAY, MONDAY + 2 * DAY, 60.);
        // It was full again after three days, and the hours with it. Another
        // session still wrote the old reading for a minute.
        let refill = MONDAY + 3 * DAY;
        let mut early = period("", week, refill, refill + DAY, 80.);
        let hours = [
            period("", 300, refill - HOUR, refill + 60, 40.),
            period("", 300, refill, refill + HOUR, 5.),
        ];
        let mut all = vec![first.clone(), early.clone()];
        all.extend(hours);
        let found = kinds(&all, &[], refill + 2 * DAY);
        assert_eq!(found, [("early".to_owned(), refill, 2)]);
        let rows = events(&all, &[], refill + 2 * DAY);
        assert_eq!(rows[0]["early"], 4 * DAY);
        assert_eq!(rows[0]["limits"][0]["unused"], 40.0);

        // The next one starts with the first message after it was due.
        let next = period("", week, first.reset + 5 * HOUR, now, 10.);
        let found = kinds(&[first.clone(), next], &[], first.reset + DAY);
        assert_eq!(found, [("due".to_owned(), first.reset, 1)]);

        // Two accounts that take turns say nothing about each other.
        early.last = first.last;
        let turns = Period {
            last: refill + DAY,
            ..first.clone()
        };
        assert!(kinds(&[turns, early.clone()], &[], refill + 2 * DAY).is_empty());
        let (mut a, mut b) = (first, early);
        (a.account, b.account) = ("a".into(), "b".into());
        assert!(kinds(&[a, b], &[], refill + 2 * DAY).is_empty());
    }

    #[test]
    fn a_saved_reset_that_is_gone_was_used_or_expired() {
        let refill = MONDAY + 3 * DAY;
        let weeks = [
            period("", 10080, MONDAY, refill - HOUR, 60.),
            // The first message came hours after the reset.
            period("", 10080, refill + 6 * HOUR, refill + 7 * HOUR, 5.),
        ];
        let saved = |expires, seen, gone| Gone {
            tool: "Codex".into(),
            account: "me".into(),
            expires,
            seen,
            gone,
        };
        let now = refill + DAY;
        let used = saved(Some(refill + 20 * DAY), refill, refill);
        let found = kinds(&weeks, &[used], now);
        assert_eq!(found, [("used".to_owned(), refill + 6 * HOUR, 1)]);
        let old = saved(Some(MONDAY + DAY), MONDAY, MONDAY + 2 * DAY);
        let found = kinds(&weeks[..1], &[old], MONDAY + 2 * DAY);
        assert_eq!(found, [("expired".to_owned(), MONDAY + DAY, 0)]);
    }

    #[test]
    fn readings_join_the_period_they_belong_to() -> Result<()> {
        let root = tempfile::tempdir()?;
        let db = open(root.path())?;
        let read = |time: i64, reset: i64, percent: f64| {
            let reading = Period {
                tool: "Claude Code".into(),
                account: "me".into(),
                label: "Weekly".into(),
                minutes: 10080,
                reset,
                first: time,
                last: time,
                percent,
                ..Default::default()
            };
            put(&db, &reading, true)
        };
        let reset = MONDAY + 7 * DAY;
        read(MONDAY, reset + 5, 0.)?;
        read(MONDAY + DAY, reset, 30.)?;
        read(MONDAY + 2 * DAY, reset + 2, 70.)?;
        // A little less is a correction. Much less is a refill, and Claude
        // keeps the day of the next one.
        read(MONDAY + 3 * DAY, reset, 68.)?;
        read(MONDAY + 4 * DAY, reset, 3.)?;
        read(MONDAY + 5 * DAY, reset, 20.)?;
        let mut rows = db.prepare("SELECT start,percent FROM periods ORDER BY id")?;
        let rows = rows
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<Vec<(i64, f64)>>>()?;
        assert_eq!(rows, [(MONDAY, 70.), (MONDAY + 4 * DAY, 20.)]);
        Ok(())
    }

    #[test]
    fn room_is_what_the_plan_includes() {
        let now = MONDAY;
        let limit = |label: &str, percent: i64, reset: i64| json!({"label": label, "percent": percent, "reset": reset});
        let claude = |rows: Value| used_up(&json!({"tool": "Claude Code", "limits": rows}));
        let model = limit("Weekly model limit", 100, now + DAY);
        assert_eq!(claude(json!([limit("Session", 90, now + 60), model])), None);
        let both = json!([
            limit("Session", 100, now + 60),
            limit("Weekly", 100, now + DAY)
        ]);
        assert_eq!(claude(both.clone()), Some(Some(now + DAY)));
        // Codex says itself whether it would answer.
        let codex = json!({"tool": "Codex", "allowed": true, "limits": both});
        assert_eq!(used_up(&codex), None);
        let codex = json!({"tool": "Codex", "allowed": false, "limits": []});
        assert_eq!(used_up(&codex), Some(None));

        let mut fast = json!({"percent": 50, "minutes": 300, "reset": now + 4 * HOUR});
        pace(&mut fast, now);
        assert_eq!(fast["runsOut"], now + HOUR);
        let mut slow = json!({"percent": 20, "minutes": 300, "reset": now + 2 * HOUR + HOUR / 2});
        pace(&mut slow, now);
        assert_eq!(
            (&slow["runsOut"], &slow["projected"]),
            (&Value::Null, &json!(40.0))
        );
    }

    #[test]
    fn a_try_without_an_answer_keeps_its_key() -> Result<()> {
        let root = tempfile::tempdir()?;
        let root = root.path();
        let (first, again) = attempt(root, "Codex", "me", Some("a"))?;
        assert!(!again);
        // Even when another reset would be next by now.
        let (second, again) = attempt(root, "Codex", "me", Some("b"))?;
        assert!(again && second.key == first.key && second.credit.as_deref() == Some("a"));
        settle(root, "Codex", "me", Some("a"))?;
        let (third, again) = attempt(root, "Codex", "me", Some("b"))?;
        assert!(!again && third.key != first.key);
        Ok(())
    }
}
