//! GitHub Copilot, Grok, Kiro, Antigravity and Cursor, which keep a folder or
//! a file for each session.
use super::{Kind, Reader, between, lines, opened, text};
use anyhow::Result;
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
};
use time::{Date, Month, OffsetDateTime, Time, UtcOffset};

/// Whether this file records a session of this harness.
pub(super) fn accepts(harness: &str, path: &Path) -> bool {
    let named = |name: &str| path.file_name().is_some_and(|n| n == name);
    match harness {
        "GitHub Copilot" => named("events.jsonl"),
        "Grok" => named("updates.jsonl"),
        "Kiro" => {
            named("messages.jsonl")
                || path.extension().is_some_and(|e| e == "jsonl")
                    && path.parent().is_some_and(|p| p.ends_with("cli"))
        }
        "Antigravity" => {
            named("transcript.jsonl")
                && path
                    .parent()
                    .is_some_and(|p| p.ends_with(".system_generated/logs"))
        }
        "Cursor" => {
            path.extension().is_some_and(|e| e == "jsonl")
                && path.iter().any(|part| part == "agent-transcripts")
        }
        _ => false,
    }
}

/// The name of the folder this many levels above a file.
pub(super) fn above(path: &Path, levels: usize) -> String {
    let folder = path.ancestors().nth(levels).and_then(Path::file_name);
    folder.unwrap_or_default().to_string_lossy().into_owned()
}

pub(super) fn json(path: &Path) -> Value {
    fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// A time as the other logs write it, in UTC.
pub(super) fn stamp(time: OffsetDateTime) -> String {
    let time = time.to_offset(UtcOffset::UTC);
    let (hour, minute, second) = time.to_hms();
    format!("{}T{hour:02}:{minute:02}:{second:02}Z", time.date())
}

/// The same for a number of seconds.
pub(super) fn clock(time: &Value) -> String {
    let time = OffsetDateTime::from_unix_timestamp(time.as_i64().unwrap_or_default());
    time.map(stamp).unwrap_or_default()
}

/// When a file last changed.
pub(super) fn changed(path: &Path) -> Result<String> {
    Ok(stamp(fs::metadata(path)?.modified()?.into()))
}

/// A time without fractions of a second, which can have nine digits.
pub(super) fn seconds(time: &str) -> String {
    let whole = time.get(..19).filter(|_| time.ends_with('Z'));
    whole.map_or_else(|| time.to_owned(), |whole| format!("{whole}Z"))
}

/// What a message that starts with `/name` starts. Paths have more slashes.
pub(super) fn typed(message: &str) -> Option<&str> {
    let name = message.trim_start().strip_prefix('/')?;
    let name = name.split_whitespace().next()?;
    (!name.contains('/')).then_some(name)
}

impl Reader<'_> {
    pub(super) fn copilot(&self, path: &Path) -> Result<()> {
        const TOOL: &str = "GitHub Copilot";
        let mut cwd = String::new();
        lines(
            path,
            &[
                "\"session.start\"",
                "\"session.context_changed\"",
                "\"user.message\"",
                "\"skill.invoked\"",
                "\"subagent.selected\"",
                "\"mcpServerName\"",
            ],
            |d| {
                let data = &d["data"];
                let (kind, name) = match text(&d["type"]) {
                    "session.start" => {
                        cwd = text(&data["context"]["cwd"]).to_owned();
                        return;
                    }
                    "session.context_changed" => {
                        cwd = text(&data["cwd"]).to_owned();
                        return;
                    }
                    "user.message" => return self.session(TOOL),
                    // The model and people both end up here.
                    "skill.invoked" => (Kind::Skill, &data["name"]),
                    // Subagents, and the agent of a whole session.
                    "subagent.selected" => (Kind::Agent, &data["agentName"]),
                    "tool.execution_start" => (Kind::Mcp, &data["mcpServerName"]),
                    _ => return,
                };
                let (time, id) = (text(&d["timestamp"]), text(&d["id"]));
                self.call(TOOL, kind, text(name), &cwd, time, id);
            },
        )
    }

    /// Grok has no skill tool. It reads the file, or people type the name.
    pub(super) fn grok(&self, path: &Path) -> Result<()> {
        const TOOL: &str = "Grok";
        let summary = json(&path.with_file_name("summary.json"));
        let cwd = text(&summary["info"]["cwd"]);
        let session = above(path, 1);
        // Subagents have sessions of their own.
        let agent = text(&summary["agent_name"]);
        let time = seconds(text(&summary["updated_at"]));
        self.call(TOOL, Kind::Agent, agent, cwd, &time, &session);
        lines(path, &["\"user_message_chunk\"", "\"tool_call\""], |d| {
            let update = &d["params"]["update"];
            let time = clock(&d["timestamp"]);
            let day = format!("{session} {}", time.get(..10).unwrap_or_default());
            match text(&update["sessionUpdate"]) {
                "user_message_chunk" => {
                    self.session(TOOL);
                    if let Some(name) = typed(text(&update["content"]["text"])) {
                        self.call(TOOL, Kind::Command, name, cwd, &time, &day);
                    }
                }
                "tool_call" => {
                    let input = &update["rawInput"];
                    let command = match text(&update["title"]) {
                        "read_file" => text(&input["target_file"]),
                        "run_terminal_command" => text(&input["command"]),
                        _ => return,
                    };
                    for name in opened(command) {
                        self.call(TOOL, Kind::Skill, name, cwd, &time, &day);
                    }
                    // Commands are listed with the skills and read the same way.
                    let file = Path::new(command);
                    if file.parent().is_some_and(|p| p.ends_with("commands"))
                        && let Some(name) = file.file_stem()
                    {
                        let name = name.to_string_lossy();
                        self.call(TOOL, Kind::Command, &name, cwd, &time, &day);
                    }
                }
                _ => (),
            }
        })?;
        let events = path.with_file_name("events.jsonl");
        lines(&events, &["\"mcp_tool_call_started\""], |d| {
            let (name, time) = (text(&d["server_name"]), text(&d["ts"]));
            let id = format!("{session} {time}");
            self.call(TOOL, Kind::Mcp, name, cwd, &seconds(time), &id);
        })
    }

    pub(super) fn kiro(&self, path: &Path) -> Result<()> {
        const TOOL: &str = "Kiro";
        if path.file_name().is_some_and(|n| n != "messages.jsonl") {
            return self.kiro_v2(path);
        }
        let about = json(&path.with_file_name("session.json"));
        let cwd = text(&about["workspacePaths"][0]);
        let session = above(path, 1);
        lines(
            path,
            &[
                "\"user\"",
                "\"load_resource\"",
                "\"serverName\"",
                "\"sub_agent_start\"",
                "\"session_start\"",
            ],
            |d| {
                let p = &d["payload"];
                let (kind, name) = match text(&p["type"]) {
                    // A typed `/name` goes to the model, which loads the skill.
                    "user" => return self.session(TOOL),
                    // MCP tools load the same way, before they're called.
                    "tool_call" if p["toolName"] == "load_resource" => {
                        let Some(id) = text(&p["args"]["id"]).strip_prefix("skill::") else {
                            return;
                        };
                        (Kind::Skill, id)
                    }
                    "tool_result" => (Kind::Mcp, text(&p["_meta"]["kiro"]["serverName"])),
                    "sub_agent_start" => (Kind::Agent, text(&p["subAgentName"])),
                    // The agent of a whole session.
                    "session_start" => (Kind::Agent, text(&p["agentType"])),
                    _ => return,
                };
                let (time, id) = (text(&d["timestamp"]), text(&d["id"]));
                self.call(TOOL, kind, name, cwd, time, &format!("{session} {id}"));
            },
        )
    }

    /// The sessions of `kiro-cli --v2`. They don't name a skill that someone
    /// typed, so they can't show that one is unused.
    fn kiro_v2(&self, path: &Path) -> Result<()> {
        const TOOL: &str = "Kiro";
        let about = json(&path.with_extension("json"));
        let cwd = text(&about["cwd"]);
        let session = text(&about["session_id"]);
        let agent = text(&about["session_state"]["agent_name"]);
        let updated = seconds(text(&about["updated_at"]));
        self.call(TOOL, Kind::Agent, agent, cwd, &updated, session);
        // Only messages that people wrote have a time.
        let mut time = updated.clone();
        lines(path, &["\"Prompt\"", "\"ToolResults\""], |d| {
            let data = &d["data"];
            if let Some(at) = data["meta"]["timestamp"].as_i64()
                && let Ok(at) = OffsetDateTime::from_unix_timestamp(at)
            {
                time = stamp(at);
            }
            let day = format!("{session} {}", time.get(..10).unwrap_or_default());
            for (id, result) in data["results"].as_object().into_iter().flatten() {
                let id = format!("{session} {id}");
                let tool = &result["tool"]["kind"];
                let server = text(&tool["Mcp"]["serverName"]);
                self.call(TOOL, Kind::Mcp, server, cwd, &time, &id);
                let tool = &tool["BuiltIn"];
                let files = tool["FileRead"]["operations"].as_array();
                let files = files.into_iter().flatten().map(|o| &o["path"]);
                for source in files.chain([&tool["ExecuteCmd"]["command"]]) {
                    for name in opened(text(source)) {
                        self.call(TOOL, Kind::Skill, name, cwd, &time, &day);
                    }
                }
                let stages = tool["AgentCrew"]["stages"].as_array();
                for stage in stages.into_iter().flatten() {
                    self.call(TOOL, Kind::Agent, text(&stage["role"]), cwd, &time, &id);
                }
            }
        })
    }

    /// Antigravity has no skill tool. It reads the file, or gets its text when
    /// people type the name.
    pub(super) fn antigravity(&self, path: &Path) -> Result<()> {
        const TOOL: &str = "Antigravity";
        let session = above(path, 3);
        let (cwd, agent, time) = conversation(path, &session).unwrap_or_default();
        self.call(TOOL, Kind::Agent, &agent, &cwd, &time, &session);
        // Each argument is JSON of its own.
        let plain = |v: &Value| {
            serde_json::from_str::<String>(text(v)).unwrap_or_else(|_| text(v).to_owned())
        };
        lines(
            path,
            &["\"USER_INPUT\"", "SKILL.md", "\"call_mcp_tool\""],
            |d| {
                let time = text(&d["created_at"]);
                let day = format!("{session} {}", time.get(..10).unwrap_or_default());
                let skill = |name: &str| self.call(TOOL, Kind::Skill, name, &cwd, time, &day);
                if d["type"] == "USER_INPUT" {
                    self.session(TOOL);
                    let content = text(&d["content"]);
                    let named = content.split("<SKILL>The user has explicitly invoked the (");
                    for rest in named.skip(1) {
                        skill(rest.split(')').next().unwrap_or_default());
                    }
                }
                for (i, call) in d["tool_calls"].as_array().into_iter().flatten().enumerate() {
                    let args = &call["args"];
                    match text(&call["name"]) {
                        "call_mcp_tool" => {
                            let id = format!("{session} {} {i}", d["step_index"]);
                            let name = plain(&args["ServerName"]);
                            self.call(TOOL, Kind::Mcp, &name, &cwd, time, &id);
                        }
                        "read_file" | "view_file" | "run_command" => {
                            for key in ["Path", "AbsolutePath", "CommandLine"] {
                                opened(&plain(&args[key])).into_iter().for_each(skill);
                            }
                        }
                        _ => (),
                    }
                }
            },
        )
    }

    /// Cursor's transcripts have the time of each message people wrote, and of
    /// nothing else.
    pub(super) fn cursor(&self, path: &Path) -> Result<()> {
        const TOOL: &str = "Cursor";
        let session = path.file_stem().unwrap_or_default().to_string_lossy();
        let mut folders = path.ancestors();
        let slug = folders
            .find(|p| p.ends_with("agent-transcripts"))
            .map(|p| above(p, 1))
            .unwrap_or_default();
        // One that's gone has nothing here, so only Home counts.
        let cwd = folder(Path::new("/"), &slug).unwrap_or_else(|| "/".into());
        let cwd = cwd.to_string_lossy();
        let mut time = changed(path)?;
        let mut count = 0;
        lines(
            path,
            &[
                "\"user\"",
                "SKILL.md",
                "\"CallMcpTool\"",
                "\"CallDynamicTool\"",
                "\"Task\"",
            ],
            |d| {
                let parts = d["message"]["content"].as_array();
                for part in parts.into_iter().flatten() {
                    let skill = |name: &str, time: &str| {
                        let day = format!("{session} {}", &time[..10]);
                        self.call(TOOL, Kind::Skill, name, &cwd, time, &day);
                    };
                    if d["role"] == "user" {
                        self.session(TOOL);
                        let message = text(&part["text"]);
                        if let Some(at) = between(message, "<timestamp>", "</timestamp>") {
                            time = prompted(at).map_or_else(|| time.clone(), stamp);
                        }
                        // Skills that people chose come with the message.
                        let chosen = between(
                            message,
                            "<manually_attached_skills>",
                            "</manually_attached_skills>",
                        )
                        .unwrap_or_default();
                        for (name, file) in chosen.lines().zip(chosen.lines().skip(1)) {
                            if name.starts_with("Skill Name: ") && file.starts_with("Path: ") {
                                opened(file).into_iter().for_each(|name| skill(name, &time));
                            }
                        }
                        continue;
                    }
                    if part["type"] != "tool_use" {
                        continue;
                    }
                    let input = &part["input"];
                    let (kind, name) = match text(&part["name"]) {
                        "Read" | "ReadFile" | "Shell" => {
                            for key in ["path", "file_path", "command"] {
                                opened(text(&input[key]))
                                    .into_iter()
                                    .for_each(|name| skill(name, &time));
                            }
                            continue;
                        }
                        "Task" => (Kind::Agent, text(&input["subagent_type"])),
                        "CallMcpTool" => (Kind::Mcp, self.server(text(&input["server"]))),
                        "CallDynamicTool" => (Kind::Mcp, self.server(text(&input["namespace"]))),
                        _ => continue,
                    };
                    count += 1;
                    self.call(TOOL, kind, name, &cwd, &time, &format!("{session} {count}"));
                }
            },
        )
    }

    /// The server behind a name such as `user-docs` or `project-0-shop-docs`.
    fn server<'a>(&'a self, name: &'a str) -> &'a str {
        let plain = super::super::plain(Kind::Mcp, name);
        let place = name.split('-').next().unwrap_or_default();
        if self.servers.contains(&plain) || !matches!(place, "user" | "project" | "plugin") {
            return name;
        }
        let ends = |s: &&String| {
            plain
                .strip_suffix(s.as_str())
                .is_some_and(|r| r.ends_with('_'))
        };
        let known = self.servers.iter().filter(ends).max_by_key(|s| s.len());
        known.map_or(name, String::as_str)
    }
}

/// The folder, agent and last change of an Antigravity conversation.
pub(super) fn conversation(transcript: &Path, id: &str) -> Result<(String, String, String)> {
    let found: (String, String, String) = summaries(transcript)?.query_row(
        "SELECT workspace_uris,agent_name,\
         strftime('%Y-%m-%dT%H:%M:%SZ',substr(last_modified_time,1,19)) \
         FROM conversation_summaries WHERE conversation_id=?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let folders: Value = serde_json::from_str(&found.0)?;
    let folder = text(&folders[0]).strip_prefix("file://");
    Ok((folder.unwrap_or_default().to_owned(), found.1, found.2))
}

/// What Antigravity keeps about its conversations next to the transcripts.
pub(super) fn summaries(transcript: &Path) -> Result<rusqlite::Connection> {
    let root = transcript.ancestors().nth(5).unwrap_or(transcript);
    super::open(&root.join("conversation_summaries.db"))
}

/// The folder that Cursor calls `home-ana-shop`, as each name keeps only its
/// letters and digits.
pub(super) fn folder(dir: &Path, slug: &str) -> Option<PathBuf> {
    if slug.is_empty() {
        return Some(dir.to_owned());
    }
    fs::read_dir(dir).ok()?.flatten().find_map(|entry| {
        let name = entry.file_name().to_string_lossy().into_owned();
        let words = name.split(|c: char| !c.is_ascii_alphanumeric());
        let name = words.filter(|w| !w.is_empty()).collect::<Vec<_>>();
        let rest = slug.strip_prefix(&name.join("-"))?;
        if name.is_empty() || !rest.is_empty() && !rest.starts_with('-') {
            return None;
        }
        // Follows links, because a project can be behind one.
        entry.path().is_dir().then_some(())?;
        folder(&entry.path(), rest.trim_start_matches('-'))
    })
}

/// A time such as `Thursday, Sep 3, 2026, 6:52 AM (UTC-7)`.
pub(super) fn prompted(text: &str) -> Option<OffsetDateTime> {
    let mut parts = text.split(", ").skip(1);
    let (month, day) = parts.next()?.split_once(' ')?;
    let months = "JanFebMarAprMayJunJulAugSepOctNovDec";
    let month = u8::try_from(months.find(month)? / 3 + 1).ok()?;
    let year = parts.next()?.parse().ok()?;
    let date = Date::from_calendar_date(year, Month::try_from(month).ok()?, day.parse().ok()?);
    let (clock, zone) = parts.next()?.split_once(" (UTC")?;
    let (clock, half) = clock.split_once(' ')?;
    let (hour, minute) = clock.split_once(':')?;
    let hour = hour.parse::<u8>().ok()? % 12 + if half == "PM" { 12 } else { 0 };
    let zone = zone.trim_end_matches(')');
    let (hours, minutes) = zone.split_once(':').unwrap_or((zone, "0"));
    let hours = if hours.is_empty() { "0" } else { hours };
    let mut minutes = minutes.parse::<i8>().ok()?;
    if hours.starts_with('-') {
        minutes = -minutes;
    }
    let zone = UtcOffset::from_hms(hours.parse().ok()?, minutes, 0).ok()?;
    let time = Time::from_hms(hour, minute.parse().ok()?, 0).ok()?;
    Some(OffsetDateTime::new_in_offset(date.ok()?, time, zone))
}

#[test]
fn cursor_times_are_read_in_their_zone() {
    let utc = |text: &str| prompted(text).map(stamp).unwrap_or_default();
    let summer = utc("Thursday, Sep 3, 2026, 11:05 PM (UTC-7)");
    assert_eq!(summer, "2026-09-04T06:05:00Z");
    let half = utc("Friday, Jan 1, 2027, 12:10 AM (UTC+5:30)");
    assert_eq!(half, "2026-12-31T18:40:00Z");
    assert_eq!(
        utc("Friday, Jan 1, 2027, 12:10 PM (UTC)"),
        "2027-01-01T12:10:00Z"
    );
    assert_eq!(utc("yesterday"), "");
}
