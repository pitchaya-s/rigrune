//! Find calls to skills, agents, commands and MCP servers in session logs.
use crate::library::usage;
use anyhow::Result;
use memchr::memmem;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    fs,
    io::{BufRead, BufReader},
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::SystemTime,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Kind {
    Skill,
    Agent,
    Command,
    Mcp,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Call {
    pub harness: &'static str,
    pub kind: Kind,
    pub name: String,
    /// Where the session ran, when the log says.
    pub cwd: String,
}

#[derive(Default)]
pub(super) struct Logs {
    /// How often each was called, and the last day.
    pub calls: BTreeMap<Call, (u64, String)>,
    /// Harnesses with at least one session in the period.
    pub sessions: BTreeSet<&'static str>,
    /// Resumed and forked sessions repeat earlier calls.
    seen: HashSet<String>,
}

struct Reader<'a> {
    since: &'a str,
    servers: &'a BTreeSet<String>,
    logs: &'a Mutex<Logs>,
}

const FOLDERS: [(&str, &str); 4] = [
    (".claude/projects", "Claude Code"),
    (".codex/sessions", "Codex"),
    (".codex/archived_sessions", "Codex"),
    (".gemini/tmp", "Gemini CLI"),
];
const DATABASES: [(&str, &str); 2] = [
    (".local/share/opencode/opencode.db", "OpenCode"),
    (".local/share/kilo/kilo.db", "Kilo Code"),
];

pub(super) fn read(
    home: &Path,
    harnesses: Option<&[String]>,
    since: &str,
    now: SystemTime,
    servers: &BTreeSet<String>,
) -> Logs {
    let enabled = |name: &str| harnesses.is_none_or(|list| list.iter().any(|s| s == name));
    let mut files = Vec::new();
    for (dir, harness) in FOLDERS {
        if enabled(harness) {
            usage::recent(&home.join(dir), 6, super::DAYS, now, &mut |path| {
                if path
                    .extension()
                    .is_some_and(|e| e == "jsonl" || e == "json" && harness == "Gemini CLI")
                {
                    files.push((path, harness));
                }
            });
        }
    }
    for (path, harness) in DATABASES {
        let path = home.join(path);
        if enabled(harness) && path.is_file() && !path.is_symlink() {
            files.push((path, harness));
        }
    }
    let logs = Mutex::new(Logs::default());
    let reader = Reader {
        since,
        servers,
        logs: &logs,
    };
    // Heavy users have gigabytes of logs from one month.
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(6));
    std::thread::scope(|scope| {
        for _ in 0..threads.min(files.len()) {
            scope.spawn(|| {
                while let Some((path, harness)) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                    // One unreadable log says nothing about the others.
                    let _ = match *harness {
                        "Claude Code" => reader.claude(path),
                        "Codex" => reader.codex(path),
                        "Gemini CLI" => reader.gemini(path),
                        harness => reader.opencode(path, harness),
                    };
                }
            });
        }
    });
    logs.into_inner().unwrap_or_default()
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

/// Lines that contain any of the needles.
fn lines(path: &Path, needles: &[&str], mut each: impl FnMut(Value)) -> Result<()> {
    let finders = needles
        .iter()
        .map(|n| memmem::Finder::new(n.as_bytes()))
        .collect::<Vec<_>>();
    let mut reader = BufReader::with_capacity(1 << 16, fs::File::open(path)?);
    let mut line = Vec::new();
    while reader.read_until(b'\n', &mut line)? > 0 {
        if finders.iter().any(|f| f.find(&line).is_some())
            && let Ok(value) = serde_json::from_slice(&line)
        {
            each(value);
        }
        line.clear();
    }
    Ok(())
}

/// The server in a tool name such as `mcp__github__search`.
fn server(tool: &str) -> Option<&str> {
    let rest = tool.strip_prefix("mcp__")?;
    let end = rest.find("__").unwrap_or_else(|| {
        rest.find(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '_' | '-'))
            .unwrap_or(rest.len())
    });
    Some(&rest[..end]).filter(|s| !s.is_empty())
}

/// Folders whose `SKILL.md` a command reads.
fn opened(command: &str) -> BTreeSet<&str> {
    // Writing a skill isn't using it.
    if command.contains("*** Begin Patch") {
        return BTreeSet::new();
    }
    command
        .match_indices("/SKILL.md")
        .filter_map(|(at, _)| {
            let path = &command[..at];
            let name = path
                .rsplit(['/', ' ', '"', '\'', '`', '\\', '=', '('])
                .next()?;
            (!name.is_empty() && !name.contains(['*', '$', '{', '<'])).then_some(name)
        })
        .collect()
}

impl Reader<'_> {
    fn session(&self, harness: &'static str) {
        if let Ok(mut logs) = self.logs.lock() {
            logs.sessions.insert(harness);
        }
    }

    /// Record a call once. `id` tells copies of the same call apart.
    fn call(&self, harness: &'static str, kind: Kind, name: &str, cwd: &str, time: &str, id: &str) {
        let Some(day) = time.get(..10).filter(|day| *day >= self.since) else {
            return;
        };
        let Ok(mut logs) = self.logs.lock() else {
            return;
        };
        if name.is_empty() || !id.is_empty() && !logs.seen.insert(format!("{harness} {id} {name}"))
        {
            return;
        }
        let entry = logs
            .calls
            .entry(Call {
                harness,
                kind,
                name: name.to_owned(),
                cwd: cwd.to_owned(),
            })
            .or_default();
        entry.0 += 1;
        if entry.1.as_str() < day {
            entry.1 = day.to_owned();
        }
    }

    fn claude(&self, path: &Path) -> Result<()> {
        const TOOL: &str = "Claude Code";
        self.session(TOOL);
        lines(
            path,
            &[
                "\"name\":\"Skill\"",
                "\"name\":\"Agent\"",
                "\"name\":\"Task\"",
                "\"name\":\"mcp__",
                "<command-name>",
            ],
            |d| {
                let (cwd, time) = (text(&d["cwd"]), text(&d["timestamp"]));
                let content = &d["message"]["content"];
                if d["type"] == "user" {
                    // Only a typed command starts the message with its tags.
                    let typed = content
                        .as_str()
                        .or_else(|| content[0]["text"].as_str())
                        .unwrap_or_default();
                    if typed.trim_start().starts_with("<command-")
                        && let Some(name) = between(typed, "<command-name>", "</command-name>")
                    {
                        let name = name.trim().trim_start_matches('/');
                        self.call(TOOL, Kind::Command, name, cwd, time, text(&d["uuid"]));
                    }
                    return;
                }
                for part in content.as_array().into_iter().flatten() {
                    if part["type"] != "tool_use" {
                        continue;
                    }
                    let input = &part["input"];
                    let tool = text(&part["name"]);
                    let (kind, name) = match tool {
                        "Skill" => (Kind::Skill, text(&input["skill"])),
                        "Agent" | "Task" => (Kind::Agent, text(&input["subagent_type"])),
                        _ => (Kind::Mcp, server(tool).unwrap_or_default()),
                    };
                    self.call(TOOL, kind, name, cwd, time, text(&part["id"]));
                }
            },
        )
    }

    fn codex(&self, path: &Path) -> Result<()> {
        const TOOL: &str = "Codex";
        self.session(TOOL);
        let mut cwd = String::new();
        // Codex has no skill tool. It reads SKILL.md, often in several parts,
        // so a skill counts once per session.
        let session = path.file_stem().unwrap_or_default().to_string_lossy();
        lines(
            path,
            &["\"session_meta\"", "SKILL.md", "mcp__", "<skill>"],
            |d| {
                let p = &d["payload"];
                if d["type"] == "session_meta" {
                    cwd = text(&p["cwd"]).to_owned();
                }
                if d["type"] != "response_item" {
                    return;
                }
                let time = text(&d["timestamp"]);
                let skill = |name: &str| self.call(TOOL, Kind::Skill, name, &cwd, time, &session);
                match text(&p["type"]) {
                    "message" if p["role"] == "user" => {
                        for part in p["content"].as_array().into_iter().flatten() {
                            let body = text(&part["text"]).trim_start();
                            if body.starts_with("<skill>")
                                && let Some(name) = between(body, "<name>", "</name>")
                            {
                                skill(name);
                            }
                        }
                    }
                    "function_call" | "custom_tool_call" | "local_shell_call" => {
                        let id = text(&p["call_id"]);
                        let mcp = |name: &str| self.call(TOOL, Kind::Mcp, name, &cwd, time, id);
                        for tool in [&p["namespace"], &p["name"]] {
                            if let Some(name) = server(text(tool)) {
                                mcp(name);
                            }
                        }
                        let input = [&p["arguments"], &p["input"]].map(text).concat();
                        for (at, _) in input.match_indices("tools.mcp__") {
                            if let Some(name) = server(&input[at + "tools.".len()..]) {
                                mcp(name);
                            }
                        }
                        if p["name"] != "apply_patch" {
                            opened(&input).into_iter().for_each(skill);
                            if p["type"] == "local_shell_call" {
                                opened(&p["action"].to_string()).into_iter().for_each(skill);
                            }
                        }
                    }
                    _ => (),
                }
            },
        )
    }

    fn gemini(&self, path: &Path) -> Result<()> {
        const TOOL: &str = "Gemini CLI";
        if !path
            .ancestors()
            .any(|p| p.file_name().is_some_and(|n| n == "chats"))
        {
            return Ok(());
        }
        let (_, messages) = usage::gemini(path)?;
        self.session(TOOL);
        let folder = usage::gemini_folder(path);
        let folder = if folder.starts_with('/') {
            &*folder
        } else {
            ""
        };
        for m in &messages {
            for call in m["toolCalls"].as_array().into_iter().flatten() {
                if call["name"] == "activate_skill" {
                    self.call(
                        TOOL,
                        Kind::Skill,
                        text(&call["args"]["name"]),
                        folder,
                        text(&m["timestamp"]),
                        text(&call["id"]),
                    );
                }
            }
        }
        Ok(())
    }

    fn opencode(&self, path: &Path, harness: &'static str) -> Result<()> {
        use rusqlite::{Connection, OpenFlags};
        let db = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        // Tool calls start with their type and name. Read just that much
        // before parsing, because results can be megabytes.
        for (table, folders, tool) in [
            ("part", "session", "$.tool"),
            ("session_part", "session_v2", "$.name"),
        ] {
            let sql = format!(
                "SELECT json_extract(p.data,'{tool}'),\
                 CASE WHEN json_extract(p.data,'{tool}') IN ('skill','task') \
                 THEN json_extract(p.data,'$.state.input') END,\
                 date(p.time_created/1000,'unixepoch'),s.directory,p.message_id||p.time_created \
                 FROM {table} p JOIN {folders} s ON s.id=p.session_id \
                 WHERE p.time_created>=unixepoch(?1)*1000 AND substr(p.data,1,40) LIKE '%\"tool\"%'"
            );
            // OpenCode 2 replaced both tables. A database has either or both.
            let Ok(mut stmt) = db.prepare(&sql) else {
                continue;
            };
            let mut rows = stmt.query([self.since])?;
            while let Some(r) = rows.next()? {
                let tool: String = r.get(0).unwrap_or_default();
                let input: Value = r
                    .get::<_, String>(1)
                    .ok()
                    .and_then(|s| serde_json::from_str(&s).ok())
                    .unwrap_or_default();
                let (kind, name) = match tool.as_str() {
                    "skill" => (Kind::Skill, input["name"].as_str().or(input["id"].as_str())),
                    "task" => (
                        Kind::Agent,
                        input["subagent_type"].as_str().or(input["agent"].as_str()),
                    ),
                    // Named after the server and its tool, joined by "_".
                    other => {
                        let plain = super::plain(Kind::Mcp, other);
                        let server = self
                            .servers
                            .iter()
                            .filter(|s| {
                                plain
                                    .strip_prefix(s.as_str())
                                    .is_some_and(|r| r.starts_with('_'))
                            })
                            .max_by_key(|s| s.len());
                        (Kind::Mcp, server.map(String::as_str))
                    }
                };
                self.session(harness);
                self.call(
                    harness,
                    kind,
                    name.unwrap_or_default(),
                    &r.get::<_, String>(3).unwrap_or_default(),
                    &r.get::<_, String>(2).unwrap_or_default(),
                    &r.get::<_, String>(4).unwrap_or_default(),
                );
            }
        }
        Ok(())
    }
}

fn between<'a>(text: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let rest = &text[text.find(open)? + open.len()..];
    Some(&rest[..rest.find(close)?])
}
