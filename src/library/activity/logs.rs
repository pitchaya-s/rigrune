//! Find calls to skills, agents, commands and MCP servers in session logs.
pub(super) mod ran;
mod sessions;
pub(in crate::library) mod talk;

use crate::{
    Catalog,
    library::{run::trial, usage},
};
use anyhow::Result;
use memchr::memmem;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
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
    /// How often each was called, and when it last was.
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

const FOLDERS: [(&str, &str); 9] = [
    (".claude/projects", "Claude Code"),
    (".codex/sessions", "Codex"),
    (".codex/archived_sessions", "Codex"),
    (".gemini/tmp", "Gemini CLI"),
    (".copilot/session-state", "GitHub Copilot"),
    (".grok/sessions", "Grok"),
    (".kiro/sessions", "Kiro"),
    (".gemini/antigravity-cli/brain", "Antigravity"),
    (".cursor/projects", "Cursor"),
];
const DATABASES: [(&str, &str); 2] = [
    (".local/share/opencode/opencode.db", "OpenCode"),
    (".local/share/kilo/kilo.db", "Kilo Code"),
];

type File = (PathBuf, &'static str);

/// The logs that changed within this many days.
fn files(
    home: &Path,
    catalog: &Catalog,
    harnesses: Option<&[String]>,
    days: u64,
    now: SystemTime,
) -> Vec<File> {
    let enabled = |name: &str| harnesses.is_none_or(|list| list.iter().any(|s| s == name));
    let mut files = Vec::new();
    for (dir, harness) in FOLDERS {
        if enabled(harness) {
            usage::recent(&catalog.at_home(home, dir), 6, days, now, &mut |path| {
                let extension = path.extension().unwrap_or_default();
                if match harness {
                    "Claude Code" | "Codex" => extension == "jsonl",
                    "Gemini CLI" => extension == "jsonl" || extension == "json",
                    _ => sessions::accepts(harness, &path),
                } {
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
    files
}

/// Read every file, several at a time.
fn each<T: Sync>(files: &[T], read: impl Fn(&T) + Sync) {
    // Heavy users have gigabytes of logs from one month.
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(6));
    std::thread::scope(|scope| {
        for _ in 0..threads.min(files.len()) {
            scope.spawn(|| {
                while let Some(file) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                    read(file);
                }
            });
        }
    });
}

pub(super) fn read(
    home: &Path,
    catalog: &Catalog,
    harnesses: Option<&[String]>,
    since: &str,
    now: SystemTime,
    servers: &BTreeSet<String>,
) -> Logs {
    let logs = Mutex::new(Logs::default());
    let reader = Reader {
        since,
        servers,
        logs: &logs,
    };
    let mut files = files(home, catalog, harnesses, super::DAYS, now);
    // Trying a skill isn't using it.
    files.retain(|(path, _)| !trial::is_trial(path));
    each(&files, |file| reader.read(file));
    let mut logs = logs.into_inner().unwrap_or_default();
    logs.calls
        .retain(|call, _| !trial::is_trial(call.cwd.as_ref()));
    logs
}

/// Skills that sessions of this harness opened in `folder` since `start`.
pub(in crate::library) fn opened_in(
    home: &Path,
    catalog: &Catalog,
    harness: &str,
    folder: &Path,
    start: SystemTime,
) -> BTreeSet<String> {
    let logs = Mutex::new(Logs::default());
    let day = time::OffsetDateTime::from(start).date() - time::Duration::days(1);
    let reader = Reader {
        since: &day.to_string(),
        servers: &BTreeSet::new(),
        logs: &logs,
    };
    let only = [harness.to_owned()];
    let mut files = files(home, catalog, Some(&only), 2, SystemTime::now());
    files.retain(|(path, harness)| {
        // A database can keep what is new in a file next to it.
        DATABASES.iter().any(|(_, name)| name == harness)
            || fs::metadata(path)
                .and_then(|m| m.modified())
                .is_ok_and(|changed| changed + std::time::Duration::from_secs(2) >= start)
    });
    each(&files, |file| reader.read(file));
    let logs = logs.into_inner().unwrap_or_default();
    let here = |call: &Call| {
        matches!(call.kind, Kind::Skill | Kind::Command)
            // Some only note the folder when the session ends.
            && (call.cwd.is_empty() || Path::new(&call.cwd) == folder)
    };
    let calls = logs.calls.into_keys().filter(here);
    calls.map(|call| call.name).collect()
}

fn open(path: &Path) -> Result<rusqlite::Connection> {
    use rusqlite::{Connection, OpenFlags};
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    Ok(Connection::open_with_flags(path, flags)?)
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

/// Folders whose `SKILL.md` a command names.
pub(in crate::library) fn opened(command: &str) -> BTreeSet<&str> {
    // Writing a skill isn't using it.
    if command.contains("*** Begin Patch") {
        return BTreeSet::new();
    }
    command
        .match_indices("/SKILL.md")
        .filter_map(|(at, _)| {
            let path = command[..at]
                .rsplit([' ', '"', '\'', '`', '\\', '=', '('])
                .next()?;
            let name = path.rsplit('/').next()?;
            // One on the web isn't the one installed here.
            (!name.is_empty() && !name.contains(['*', '$', '{', '<']) && !path.contains("://"))
                .then_some(name)
        })
        .collect()
}

/// Skills whose text a command printed, by the name at the top of each. This
/// finds the ones a command doesn't spell out, as in `skills/{a,b}/SKILL.md`,
/// a loop, or a program that prints its own skill.
fn printed(output: &Value) -> BTreeSet<&str> {
    let texts = output.as_str().into_iter().chain(
        output
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|part| part["text"].as_str()),
    );
    let mut names = BTreeSet::new();
    for text in texts {
        let mut left = 0;
        // Scripts often print results as JSON, with the line breaks escaped.
        for line in text.split('\n').flat_map(|line| line.split("\\n")) {
            if line.trim() == "---" || line.ends_with("\"---") {
                left = 5;
            } else if left > 0 {
                left -= 1;
                if let Some(name) = line.strip_prefix("name:") {
                    names.insert(name.trim_matches([' ', '"', '\'', '\\', '\r']));
                    left = 0;
                }
            }
        }
    }
    // More than a few at once is a list of skills, not the use of one.
    if names.len() > 8 {
        names.clear();
    }
    names
}

impl Reader<'_> {
    fn read(&self, (path, harness): &File) {
        // One unreadable log says nothing about the others.
        let _ = match *harness {
            "Claude Code" => self.claude(path),
            "Codex" => self.codex(path),
            "Gemini CLI" => self.gemini(path),
            "GitHub Copilot" => self.copilot(path),
            "Grok" => self.grok(path),
            "Kiro" => self.kiro(path),
            "Antigravity" => self.antigravity(path),
            "Cursor" => self.cursor(path),
            harness => self.opencode(path, harness),
        };
    }

    fn session(&self, harness: &'static str) {
        if let Ok(mut logs) = self.logs.lock() {
            logs.sessions.insert(harness);
        }
    }

    /// Record a call once. `id` tells copies of the same call apart.
    fn call(&self, harness: &'static str, kind: Kind, name: &str, cwd: &str, time: &str, id: &str) {
        if time.get(..10).is_none_or(|day| day < self.since) {
            return;
        }
        let Ok(mut logs) = self.logs.lock() else {
            return;
        };
        // Some providers number calls from zero in every session.
        let mut repeated = || !logs.seen.insert(format!("{harness} {id} {name} {cwd}"));
        if name.is_empty() || !id.is_empty() && repeated() {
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
        if entry.1.as_str() < time {
            entry.1 = time.to_owned();
        }
    }

    fn claude(&self, path: &Path) -> Result<()> {
        const TOOL: &str = "Claude Code";
        self.session(TOOL);
        // The agent of a whole session, from `--agent` or a setting.
        let mut agent = None;
        lines(
            path,
            &[
                "\"agent-setting\"",
                "\"name\":\"Skill\"",
                "\"name\":\"Agent\"",
                "\"name\":\"Task\"",
                "\"name\":\"mcp__",
                "<command-name>",
            ],
            |d| {
                let (cwd, time) = (text(&d["cwd"]), text(&d["timestamp"]));
                let content = &d["message"]["content"];
                if d["type"] == "agent-setting" {
                    agent = Some(text(&d["agentSetting"]).to_owned());
                }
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
                    let id = format!("{} {time}", text(&part["id"]));
                    self.call(TOOL, kind, name, cwd, time, &id);
                }
            },
        )?;
        if let Some(agent) = agent {
            // That line has no time or folder, so take those of the last message.
            let mut last = Value::Null;
            lines(path, &["\"cwd\""], |d| last = d)?;
            let session = text(&last["sessionId"]);
            let (cwd, time) = (text(&last["cwd"]), text(&last["timestamp"]));
            self.call(TOOL, Kind::Agent, &agent, cwd, time, session);
        }
        Ok(())
    }

    fn codex(&self, path: &Path) -> Result<()> {
        const TOOL: &str = "Codex";
        self.session(TOOL);
        let mut cwd = String::new();
        // Codex has no skill tool. It reads SKILL.md, often in several parts,
        // so a skill counts once a day in each session.
        let session = path.file_stem().unwrap_or_default().to_string_lossy();
        // Newer sessions list every MCP call. In older ones, only the scripts
        // that made the calls name the server.
        let mut listed = BTreeSet::new();
        let mut scripted = Vec::new();
        lines(
            path,
            &[
                "\"session_meta\"",
                "SKILL.md",
                "mcp__",
                "<skill>",
                "\"McpToolCall\"",
                // The top of a skill, with its line break escaped once or twice.
                "nname:",
            ],
            |d| {
                let p = &d["payload"];
                let time = text(&d["timestamp"]);
                if d["type"] == "session_meta" {
                    cwd = text(&p["cwd"]).to_owned();
                    // Subagents have sessions of their own.
                    let agent = text(&p["agent_role"]);
                    self.call(TOOL, Kind::Agent, agent, &cwd, time, text(&p["id"]));
                }
                let item = &p["item"];
                if p["type"] == "item_completed" && item["type"] == "McpToolCall" {
                    let name = text(&item["server"]);
                    self.call(TOOL, Kind::Mcp, name, &cwd, time, text(&item["id"]));
                    listed.insert(super::plain(Kind::Mcp, name));
                }
                if d["type"] != "response_item" {
                    return;
                }
                let day = format!("{session} {}", time.get(..10).unwrap_or_default());
                let skill = |name: &str| self.call(TOOL, Kind::Skill, name, &cwd, time, &day);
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
                        let mut mcp = |name: &str| {
                            let id = text(&p["call_id"]).to_owned();
                            scripted.push((name.to_owned(), cwd.clone(), time.to_owned(), id));
                        };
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
                    "function_call_output" | "custom_tool_call_output" => {
                        printed(&p["output"]).into_iter().for_each(skill);
                    }
                    _ => (),
                }
            },
        )?;
        for (name, cwd, time, id) in scripted {
            if !listed.contains(&super::plain(Kind::Mcp, &name)) {
                self.call(TOOL, Kind::Mcp, &name, &cwd, &time, &id);
            }
        }
        Ok(())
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
        let mut skills = BTreeSet::new();
        let mut commands = Vec::new();
        for m in &messages {
            let time = text(&m["timestamp"]);
            for call in m["toolCalls"].as_array().into_iter().flatten() {
                let args = &call["args"];
                let (kind, name) = match text(&call["name"]) {
                    "activate_skill" => (Kind::Skill, text(&args["name"])),
                    "invoke_agent" | "delegate_to_agent" => {
                        (Kind::Agent, text(&args["agent_name"]))
                    }
                    // Shown as "find (docs MCP Server)".
                    _ => {
                        let shown = text(&call["displayName"]).strip_suffix(" MCP Server)");
                        let name = shown.and_then(|s| s.rsplit_once(" ("));
                        (Kind::Mcp, name.map_or("", |(_, server)| server))
                    }
                };
                if kind == Kind::Skill {
                    skills.insert(name);
                }
                self.call(TOOL, kind, name, folder, time, text(&call["id"]));
            }
            // What people typed, when a command replaced it with its text.
            let shown = text(&m["displayContent"][0]["text"]);
            commands.extend(sessions::typed(shown).map(|name| (name, time, text(&m["id"]))));
        }
        for (name, time, id) in commands {
            // Typing the name of a skill activates it too. Folders of commands
            // are part of the name, as in `git:commit`.
            if !skills.contains(name) {
                let name = name.rsplit(':').next().unwrap_or(name);
                self.call(TOOL, Kind::Command, name, folder, time, id);
            }
        }
        Ok(())
    }

    fn opencode(&self, path: &Path, harness: &'static str) -> Result<()> {
        let db = open(path)?;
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
                 strftime('%Y-%m-%dT%H:%M:%SZ',p.time_created/1000,'unixepoch'),s.directory,p.message_id||p.time_created \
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
        // The agent of a whole session, once a session. Subagents are tasks.
        let sql = "SELECT json_extract(m.data,'$.agent'),s.directory,\
             strftime('%Y-%m-%dT%H:%M:%SZ',max(m.time_created)/1000,'unixepoch'),s.id \
             FROM message m JOIN session s ON s.id=m.session_id \
             WHERE m.time_created>=unixepoch(?1)*1000 AND s.parent_id IS NULL \
             AND json_extract(m.data,'$.role')='user' GROUP BY s.id,1";
        if let Ok(mut stmt) = db.prepare(sql) {
            let mut rows = stmt.query([self.since])?;
            while let Some(r) = rows.next()? {
                let field = |i| r.get::<_, String>(i).unwrap_or_default();
                let (agent, cwd, time, id) = (field(0), field(1), field(2), field(3));
                self.call(harness, Kind::Agent, &agent, &cwd, &time, &id);
            }
        }
        // A skill or command that someone typed leaves only its text. Skills
        // end with their folder, and Kilo Code keeps what was typed.
        const FOLDER: &str = "Base directory for this skill: ";
        let sql = "SELECT json_extract(p.data,'$.text'),\
             json_extract(p.data,'$.metadata.kilo.injected.title'),s.directory,\
             strftime('%Y-%m-%dT%H:%M:%SZ',p.time_created/1000,'unixepoch'),p.id \
             FROM part p JOIN session s ON s.id=p.session_id \
             JOIN message m ON m.id=p.message_id \
             WHERE p.time_created>=unixepoch(?1)*1000 AND json_extract(m.data,'$.role')='user' \
             AND substr(p.data,1,40) LIKE '%\"text\"%' \
             AND (instr(p.data,?2) OR instr(p.data,'\"injected\"'))";
        if let Ok(mut stmt) = db.prepare(sql) {
            let mut rows = stmt.query([self.since, FOLDER])?;
            while let Some(r) = rows.next()? {
                let field = |i| r.get::<_, String>(i).unwrap_or_default();
                let (body, title, cwd, time, id) =
                    (field(0), field(1), field(2), field(3), field(4));
                let folder = body.rsplit_once(FOLDER);
                let folder = folder.and_then(|(_, rest)| rest.lines().next()?.rsplit('/').next());
                if let Some(name) = sessions::typed(&title) {
                    self.call(harness, Kind::Command, name, &cwd, &time, &id);
                } else if let Some(name) = folder {
                    self.call(harness, Kind::Skill, name, &cwd, &time, &id);
                }
            }
        }
        Ok(())
    }
}

fn between<'a>(text: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let rest = &text[text.find(open)? + open.len()..];
    Some(&rest[..rest.find(close)?])
}
