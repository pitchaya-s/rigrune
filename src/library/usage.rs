mod formats;
use super::checkout;
use crate::Catalog;
pub(super) use formats::{gemini, gemini_folder};
// Only token counters and grouping metadata leave this module.
use anyhow::Result;
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    time::SystemTime,
};
use time::OffsetDateTime;

#[derive(Default, Clone, Copy, Serialize)]
struct Tokens {
    input: u64,
    output: u64,
    cached: u64,
    /// Input written to the cache, and the part of it kept for an hour. Both
    /// cost more than other input.
    #[serde(skip_serializing_if = "is_zero")]
    written: u64,
    #[serde(skip_serializing_if = "is_zero")]
    written_hour: u64,
    reasoning: u64,
    cost: f64,
}
fn is_zero(n: &u64) -> bool {
    *n == 0
}
fn n(v: &Value) -> u64 {
    v.as_u64().unwrap_or(0)
}
impl Tokens {
    fn delta(self, prev: Self) -> Self {
        if self.input < prev.input || self.output < prev.output {
            return self;
        }
        Self {
            input: self.input - prev.input,
            output: self.output - prev.output,
            cached: self.cached.saturating_sub(prev.cached),
            written: self.written.saturating_sub(prev.written),
            written_hour: 0,
            reasoning: self.reasoning.saturating_sub(prev.reasoning),
            cost: 0.,
        }
    }
}
#[derive(Default)]
struct Report {
    home: PathBuf,
    /// Project names by the folder a session ran in.
    projects: HashMap<String, String>,
    rows: BTreeMap<(String, String, String, String, String), Tokens>,
    seen: HashSet<String>,
    skipped: usize,
    since: String,
    /// Days of history, so logs untouched for longer can be skipped.
    days: u64,
    /// Files examined and files that failed to parse, per harness.
    scanned: BTreeMap<String, (usize, usize)>,
}
fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
/// Session files that changed within `days`. Follows a link to the folder
/// itself, as when someone keeps the logs on another disk, and none in it.
pub(super) fn recent(
    dir: &Path,
    depth: u8,
    days: u64,
    now: SystemTime,
    found: &mut impl FnMut(PathBuf),
) {
    if depth == 0 {
        return;
    }
    let Ok(items) = fs::read_dir(dir) else { return };
    for entry in items.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            recent(&entry.path(), depth - 1, days, now, found);
        } else if kind.is_file()
            && !entry.metadata().and_then(|m| m.modified()).is_ok_and(|m| {
                now.duration_since(m)
                    .is_ok_and(|age| age.as_secs() > (days + 2) * 86400)
            })
        {
            found(entry.path());
        }
    }
}

impl Report {
    fn add(
        &mut self,
        tool: &str,
        time: &str,
        project: &str,
        session: &str,
        model: &str,
        t: Tokens,
    ) {
        let Some(day) = time.get(..10) else { return };
        if day < self.since.as_str() || (t.input == 0 && t.output == 0) {
            return;
        }
        let project = match self.projects.get(project) {
            Some(name) => name.clone(),
            None => {
                let name = checkout::name(&self.home, project);
                self.projects.insert(project.to_owned(), name.clone());
                name
            }
        };
        let row = self
            .rows
            .entry((
                day.into(),
                tool.into(),
                project,
                session.into(),
                if model.is_empty() {
                    "Unknown".into()
                } else {
                    model.into()
                },
            ))
            .or_default();
        row.input += t.input;
        row.output += t.output;
        row.cached += t.cached;
        row.written += t.written;
        row.written_hour += t.written_hour;
        row.reasoning += t.reasoning;
        row.cost += t.cost;
    }
    fn lines(&mut self, path: &Path, codex: bool) -> Result<()> {
        let mut reader = BufReader::new(fs::File::open(path)?);
        let mut buf = Vec::new();
        let mut prev = Tokens::default();
        let mut project = String::new();
        let mut model = String::new();
        let mut id = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let mut messages = BTreeMap::new();
        loop {
            buf.clear();
            if reader.read_until(b'\n', &mut buf)? == 0 {
                break;
            }
            let head = &buf[..buf.len().min(200)];
            let has = |tag: &[u8]| memchr::memmem::find(head, tag).is_some();
            if codex
                && !(has(b"\"token_count\"")
                    || has(b"\"session_meta\"")
                    || has(b"\"turn_context\""))
            {
                continue;
            }
            if !codex && memchr::memmem::find(&buf, b"\"usage\"").is_none() {
                continue;
            }
            let Ok(d) = serde_json::from_slice::<Value>(&buf) else {
                continue;
            };
            let p = &d["payload"];
            match text(&d["type"]) {
                "session_meta" if codex => {
                    project = text(&p["cwd"]).into();
                    if let Some(s) = p["id"].as_str() {
                        id = s.into()
                    }
                }
                "turn_context" if codex => model = text(&p["model"]).into(),
                "event_msg" if codex && p["type"] == "token_count" => {
                    let u = &p["info"]["total_token_usage"];
                    if !u.is_object() {
                        continue;
                    }
                    let total = Tokens {
                        input: n(&u["input_tokens"]),
                        cached: n(&u["cached_input_tokens"]),
                        written: n(&u["cache_write_input_tokens"]),
                        output: n(&u["output_tokens"]),
                        reasoning: n(&u["reasoning_output_tokens"]),
                        ..Default::default()
                    };
                    self.add(
                        "Codex",
                        text(&d["timestamp"]),
                        &project,
                        &id,
                        &model,
                        total.delta(prev),
                    );
                    prev = total;
                }
                "assistant" if !codex => {
                    let m = &d["message"];
                    let u = &m["usage"];
                    let Some(key) = m["id"].as_str() else {
                        continue;
                    };
                    let cache = n(&u["cache_read_input_tokens"]);
                    let written = n(&u["cache_creation_input_tokens"]);
                    let hour = n(&u["cache_creation"]["ephemeral_1h_input_tokens"]);
                    let t = Tokens {
                        input: n(&u["input_tokens"]) + cache + written,
                        cached: cache,
                        written,
                        written_hour: hour.min(written),
                        output: n(&u["output_tokens"]),
                        ..Default::default()
                    };
                    // Streaming fragments may repeat a message with updated totals.
                    messages.insert(
                        key.to_owned(),
                        (
                            text(&d["timestamp"]).to_owned(),
                            text(&d["cwd"]).to_owned(),
                            text(&m["model"]).to_owned(),
                            t,
                        ),
                    );
                }
                _ => {}
            }
        }
        for (key, (ts, p, m, t)) in messages {
            if self.seen.insert(key) {
                self.add("Claude Code", &ts, &p, &id, &m, t)
            }
        }
        Ok(())
    }
    fn gemini(&mut self, path: &Path) -> Result<()> {
        let project = gemini_folder(path);
        let (session, messages) = formats::gemini(path)?;
        for m in &messages {
            let u = &m["tokens"];
            let reasoning = n(&u["thoughts"]);
            self.add(
                "Gemini CLI",
                text(&m["timestamp"]),
                &project,
                &session,
                text(&m["model"]),
                Tokens {
                    input: n(&u["input"]) + n(&u["tool"]),
                    cached: n(&u["cached"]),
                    output: n(&u["output"]) + reasoning,
                    reasoning,
                    ..Default::default()
                },
            );
        }
        Ok(())
    }
    fn walk(&mut self, dir: &Path, tool: &str, depth: u8) {
        let mut files = vec![];
        recent(dir, depth, self.days, SystemTime::now(), &mut |path| {
            files.push(path)
        });
        for path in files {
            let result = if tool == "Gemini CLI" {
                // Subagent chats are one folder deeper.
                let chat = path
                    .ancestors()
                    .skip(1)
                    .take(2)
                    .any(|p| p.file_name().is_some_and(|n| n == "chats"));
                if !chat || path.extension().is_none_or(|e| e != "json" && e != "jsonl") {
                    continue;
                }
                self.gemini(&path)
            } else if !formats::accepts(tool, &path) {
                continue;
            } else if matches!(tool, "Codex" | "Claude Code") {
                self.lines(&path, tool == "Codex")
            } else {
                self.events(&path, tool)
            };
            self.count(tool, result.is_err());
        }
    }
    fn count(&mut self, tool: &str, failed: bool) {
        let entry = self.scanned.entry(tool.to_owned()).or_default();
        entry.0 += 1;
        if failed {
            entry.1 += 1;
            self.skipped += 1;
        }
    }
    /// Harnesses whose recent logs all failed to parse, which usually means
    /// the harness changed its file format or database schema. Logs that
    /// parse but hold no usage are not reported: idle sessions and startup-only
    /// logs look the same as a renamed event, and a false alarm costs trust.
    fn unrecognized(&self) -> Vec<Value> {
        self.scanned
            .iter()
            .filter(|(_, (files, failed))| *failed > 0 && failed == files)
            .map(|(tool, (files, failed))| json!({"tool": tool, "files": files, "failed": failed}))
            .collect()
    }
    fn opencode(&mut self, path: &Path, tool: &str) -> Result<()> {
        use rusqlite::{Connection, OpenFlags};
        let db = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        let has = |name: &str| {
            db.query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
                [name],
                |r| r.get::<_, bool>(0),
            )
        };
        // OpenCode 2 copies older sessions into its own tables under the same
        // message IDs and leaves the originals in place.
        let current = has("session_v2")? && has("session_message")?;
        let mut parts = Vec::new();
        if current {
            parts.push("SELECT date(m.time_created/1000,'unixepoch'),s.directory,m.session_id,json_extract(m.data,'$.model.id'),json_extract(m.data,'$.tokens'),json_extract(m.data,'$.cost') FROM session_message m JOIN session_v2 s ON m.session_id=s.id WHERE m.time_created>=unixepoch(?1)*1000 AND m.type IN ('assistant','compaction') AND json_type(m.data,'$.tokens')='object'".to_owned());
        }
        if !current || has("message")? {
            let copied = if current {
                " AND NOT EXISTS (SELECT 1 FROM session_message c WHERE c.id=m.id)"
            } else {
                ""
            };
            parts.push(format!("SELECT date(m.time_created/1000,'unixepoch'),s.directory,m.session_id,json_extract(m.data,'$.modelID'),json_extract(m.data,'$.tokens'),json_extract(m.data,'$.cost') FROM message m JOIN session s ON m.session_id=s.id WHERE m.time_created>=unixepoch(?1)*1000 AND json_extract(m.data,'$.role')='assistant' AND json_type(m.data,'$.tokens')='object'{copied}"));
        }
        let mut stmt = db.prepare(&parts.join(" UNION ALL "))?;
        let mut rows = stmt.query([&self.since])?;
        while let Some(r) = rows.next()? {
            let u: Value = serde_json::from_str(&r.get::<_, String>(4)?)?;
            let cached = n(&u["cache"]["read"]);
            let reasoning = n(&u["reasoning"]);
            self.add(
                tool,
                &r.get::<_, String>(0)?,
                &r.get::<_, String>(1)?,
                &r.get::<_, String>(2)?,
                &r.get::<_, String>(3).unwrap_or_default(),
                Tokens {
                    input: n(&u["input"]) + cached + n(&u["cache"]["write"]),
                    output: n(&u["output"]) + reasoning,
                    cached,
                    written: n(&u["cache"]["write"]),
                    written_hour: 0,
                    reasoning,
                    cost: r.get(5).unwrap_or(0.),
                },
            );
        }
        Ok(())
    }
}
/// Usage over the last `days` days, today included. At most a year.
pub(super) fn report(
    home: &Path,
    catalog: &Catalog,
    harnesses: Option<&[String]>,
    days: u16,
) -> Result<Value> {
    let enabled = |name: &str| harnesses.is_none_or(|list| list.iter().any(|s| s == name));
    let days = days.clamp(1, 366);
    let mut r = Report {
        since: (OffsetDateTime::now_utc().date() - time::Duration::days(i64::from(days) - 1))
            .to_string(),
        days: days.into(),
        home: home.to_owned(),
        ..Default::default()
    };
    for (dir, tool) in [
        (".codex/sessions", "Codex"),
        (".codex/archived_sessions", "Codex"),
        (".claude/projects", "Claude Code"),
        (".gemini/tmp", "Gemini CLI"),
        (".gemini/antigravity-cli/brain", "Antigravity"),
        (".copilot/session-state", "GitHub Copilot"),
        (".kiro/sessions", "Kiro"),
        (".grok/logs", "Grok"),
        (".config/tokscale/cursor-cache", "Cursor"),
    ] {
        if enabled(tool) {
            r.walk(&catalog.at_home(home, dir), tool, 6)
        }
    }
    for (dir, tool) in [
        (".local/share/opencode/opencode.db", "OpenCode"),
        (".local/share/kilo/kilo.db", "Kilo Code"),
        (".local/share/kiro-cli/data.sqlite3", "Kiro"),
        ("Library/Application Support/kiro-cli/data.sqlite3", "Kiro"),
    ] {
        let db = home.join(dir);
        if !enabled(tool) || !db.is_file() || db.is_symlink() {
            continue;
        }
        let result = if matches!(tool, "OpenCode" | "Kilo Code") {
            r.opencode(&db, tool)
        } else {
            r.database(&db, tool)
        };
        r.count(tool, result.is_err());
    }
    let unrecognized = r.unrecognized();
    let rows=r.rows.into_iter().map(|((day,tool,project,session,model),tokens)|json!({"day":day,"tool":tool,"project":project,"session":session,"model":model,"tokens":tokens})).collect::<Vec<_>>();
    Ok(json!({"rows":rows,"skipped":r.skipped,"unrecognized":unrecognized}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unreadable_logs_are_reported_per_harness() -> Result<()> {
        let home = tempfile::tempdir()?;
        // Gemini chats that no longer parse as JSON.
        for id in ["a", "b"] {
            let chats = home.path().join(".gemini/tmp").join(id).join("chats");
            std::fs::create_dir_all(&chats)?;
            std::fs::write(chats.join("session.json"), "<not json>")?;
        }
        // An idle Copilot session and a startup-only Grok log parse but
        // record nothing. Neither is a format change.
        let copilot = home.path().join(".copilot/session-state/s1");
        std::fs::create_dir_all(&copilot)?;
        std::fs::write(
            copilot.join("events.jsonl"),
            "{\"type\":\"session.start\",\"data\":{}}\n{\"type\":\"session.shutdown\",\"data\":{\"modelMetrics\":{}}}\n",
        )?;
        let grok = home.path().join(".grok/logs");
        std::fs::create_dir_all(&grok)?;
        std::fs::write(
            grok.join("unified.jsonl"),
            "{\"msg\":\"startup timing\"}\n".repeat(5000),
        )?;
        let report = report(home.path(), &Catalog::default(), None, 31)?;
        assert_eq!(
            report["unrecognized"],
            json!([{"tool":"Gemini CLI","files":2,"failed":2}])
        );
        Ok(())
    }

    #[test]
    fn usage_uses_deltas_and_deduplicates_streamed_messages() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let file = temp.path().join("test.jsonl");
        let mut r = Report::default();
        let event = |day, input| {
            json!({"timestamp":day,"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":input,"output_tokens":20,"cached_input_tokens":10}}}}).to_string()
        };
        fs::write(
            &file,
            [
                event("2026-01-01", 40),
                event("2026-01-01", 40),
                event("2026-01-02", 70),
            ]
            .join("\n"),
        )?;
        r.lines(&file, true)?;
        let rows: Vec<_> = r
            .rows
            .values()
            .map(|t| (t.input, t.output, t.cached))
            .collect();
        assert_eq!(rows, [(40, 20, 10), (30, 0, 0)]);
        let event = |out| {
            json!({"type":"assistant","timestamp":"2026-01-02","message":{"id":"same","usage":{"input_tokens":4,"cache_creation_input_tokens":2,"cache_creation":{"ephemeral_5m_input_tokens":1,"ephemeral_1h_input_tokens":1},"cache_read_input_tokens":10,"output_tokens":out}}}).to_string()
        };
        fs::write(&file, [event(5), event(8)].join("\n"))?;
        r.lines(&file, false)?;
        let t = r.rows.iter().find(|(k, _)| k.1 == "Claude Code").unwrap().1;
        assert_eq!((t.input, t.output, t.cached), (16, 8, 10));
        assert_eq!((t.written, t.written_hour), (2, 1));
        Ok(())
    }

    #[test]
    fn current_gemini_sessions_count_each_message_once() -> Result<()> {
        let home = tempfile::tempdir()?;
        let chats = home.path().join(".gemini/tmp/shop/chats");
        fs::create_dir_all(chats.join("parent"))?;
        let day = OffsetDateTime::now_utc().date().to_string();
        let message = |id: &str, input: u64| json!({"id":id,"timestamp":day,"type":"gemini","model":"m","tokens":{"input":input,"output":1,"cached":0}});
        let lines = [
            json!({"sessionId":"s","projectHash":"p"}),
            message("a", 5),
            // Written again once its tools finish, so only the last copy counts.
            message("a", 7),
            message("b", 100),
            // Rewound messages were still paid for.
            json!({"$rewindTo":"b"}),
            message("c", 20),
            json!({"$patch":{"removeIds":["c"]}}),
            json!({"$set":{"messages":[message("d", 30)]}}),
        ];
        let body = lines.map(|l| l.to_string()).join("\n");
        // A session that is still being written can end mid-line.
        fs::write(chats.join("session-1.jsonl"), body + "\n{\"id\":")?;
        fs::write(
            chats.join("parent/sub.jsonl"),
            [json!({"sessionId":"t"}), message("e", 40)]
                .map(|l| l.to_string())
                .join("\n"),
        )?;
        let report = report(home.path(), &Catalog::default(), None, 7)?;
        let rows = report["rows"].as_array().unwrap();
        let mut found: Vec<_> = rows
            .iter()
            .map(|r| (text(&r["project"]), n(&r["tokens"]["input"])))
            .collect();
        found.sort();
        assert_eq!(found, [("shop", 40), ("shop", 157)]);
        assert_eq!(report["skipped"], 0);
        Ok(())
    }

    #[test]
    fn opencode_two_sessions_are_not_counted_twice() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("test.db");
        let db = rusqlite::Connection::open(&path)?;
        db.execute_batch(r#"CREATE TABLE session_v2(id,directory); INSERT INTO session_v2 VALUES('a','/example'),('n','/new');
        CREATE TABLE session_message(id,session_id,type,time_created,data);
        INSERT INTO session_message VALUES
          ('m1','a','assistant',unixepoch('2026-01-03')*1000,'{"model":{"id":"test","providerID":"p"},"tokens":{"input":30,"cache":{"read":20,"write":0},"output":10,"reasoning":4},"cost":0.2}'),
          ('m3','n','assistant',unixepoch('2026-01-03')*1000,'{"model":{"id":"test","providerID":"p"},"tokens":{"input":5,"cache":{"read":0,"write":0},"output":1,"reasoning":0}}'),
          ('m4','n','user',unixepoch('2026-01-03')*1000,'{"text":"hi"}');"#)?;
        let read = || -> Result<Vec<_>> {
            let mut r = Report {
                since: "2026-01-01".into(),
                ..Default::default()
            };
            r.opencode(&path, "OpenCode")?;
            Ok(r.rows
                .into_iter()
                .map(|(k, t)| (k.2, k.4, t.input, t.output))
                .collect())
        };
        let new = ("new".to_owned(), "test".to_owned(), 5, 1);
        let example = |input, output| ("example".to_owned(), "test".to_owned(), input, output);
        assert_eq!(read()?, [example(50, 14), new.clone()]);
        // An upgraded database still has the old copy of m1, and m2 was never copied.
        db.execute_batch(r#"CREATE TABLE session(id,directory); INSERT INTO session VALUES('a','/example');
        CREATE TABLE message(id,time_created,session_id,data);
        INSERT INTO message VALUES
          ('m1',unixepoch('2026-01-03')*1000,'a','{"role":"assistant","modelID":"test","tokens":{"input":30,"cache":{"read":20},"output":10,"reasoning":4}}'),
          ('m2',unixepoch('2026-01-03')*1000,'a','{"role":"assistant","modelID":"test","tokens":{"input":30,"cache":{"read":20},"output":10,"reasoning":4}}');"#)?;
        assert_eq!(read()?, [example(100, 28), new]);
        Ok(())
    }

    #[test]
    fn gemini_and_opencode_preserve_cache_and_reasoning_breakdowns() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let file = temp.path().join("test.json");
        fs::write(&file,json!({"sessionId":"session","messages":[{"timestamp":"2026-01-02","tokens":{"input":50,"cached":20,"output":10,"thoughts":4}}]}).to_string())?;
        let mut r = Report {
            since: "2026-01-01".into(),
            ..Default::default()
        };
        r.gemini(&file)?;
        let path = temp.path().join("test.db");
        rusqlite::Connection::open(&path)?.execute_batch(r#"CREATE TABLE session(id,directory); INSERT INTO session VALUES('a','/example');
        CREATE TABLE message(time_created,session_id,data);
        INSERT INTO message VALUES(unixepoch('2026-01-03')*1000,'a','{"role":"assistant","modelID":"test","tokens":{"input":30,"cache":{"read":20},"output":10,"reasoning":4},"cost":0.2}');"#)?;
        r.opencode(&path, "OpenCode")?;
        r.opencode(&path, "Kilo Code")?;
        assert_eq!(r.rows.len(), 3);
        for t in r.rows.values() {
            assert_eq!((t.input, t.output, t.cached, t.reasoning), (50, 14, 20, 4))
        }
        assert_eq!(r.rows.values().last().unwrap().cost, 0.2);
        Ok(())
    }
}
