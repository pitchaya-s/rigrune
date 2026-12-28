//! What people and agents wrote to each other, without what harnesses add to
//! it, tool calls and the sessions of subagents.
use super::{
    between, each, files, lines, open,
    sessions::{above, changed, clock, conversation, folder, json, prompted, stamp, summaries},
    text,
};
use crate::{
    Catalog,
    library::{run::trial, usage},
};
use anyhow::Result;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

/// As far back as there are logs.
const ALWAYS: u64 = 36500;

/// One session in the logs, and what changes when it does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::library) struct Source {
    pub harness: &'static str,
    pub path: PathBuf,
    /// In a database, which has more than one.
    pub row: Option<String>,
    pub changed: i64,
    pub size: i64,
}

#[derive(Debug, Default)]
pub(in crate::library) struct Session {
    pub id: String,
    pub cwd: String,
    pub title: String,
    pub messages: Vec<Message>,
}

#[derive(Debug, PartialEq)]
pub(in crate::library) struct Message {
    /// Whether a person wrote it.
    pub mine: bool,
    pub time: String,
    pub text: String,
}

impl Session {
    /// Whether there is more in it than commands such as `/model`.
    fn talks(&self) -> bool {
        let asked = |m: &Message| m.mine && !m.text.starts_with('/');
        self.messages.iter().any(|m| m.mine) && self.messages.iter().any(|m| !m.mine || asked(m))
    }

    fn add(&mut self, mine: bool, time: &str, text: &str) {
        let text = text.trim();
        if !text.is_empty() {
            self.messages.push(Message {
                mine,
                time: time.to_owned(),
                text: text.to_owned(),
            });
        }
    }

    /// Add to what the same side is still writing.
    fn stream(&mut self, mine: bool, time: &str, text: &str) {
        match self.messages.last_mut() {
            Some(last) if last.mine == mine => last.text += text,
            _ => self.messages.push(Message {
                mine,
                time: time.to_owned(),
                text: text.to_owned(),
            }),
        }
    }
}

/// Every session, with the one that changed last first.
pub(in crate::library) fn sources(home: &Path, catalog: &Catalog) -> Vec<Source> {
    let mut found = Vec::new();
    for (path, harness) in files(home, catalog, None, ALWAYS, SystemTime::now()) {
        if matches!(harness, "OpenCode" | "Kilo Code") {
            found.extend(rows(&path, harness).unwrap_or_default());
            continue;
        }
        // Subagents of Claude Code and Cursor.
        if path.iter().any(|part| part == "subagents") {
            continue;
        }
        let Ok(about) = fs::metadata(&path) else {
            continue;
        };
        let changed = about.modified().unwrap_or(UNIX_EPOCH);
        let changed = changed.duration_since(UNIX_EPOCH).unwrap_or_default();
        found.push(Source {
            harness,
            path,
            row: None,
            changed: changed.as_millis() as i64,
            size: about.len() as i64,
        });
    }
    found.sort_by_key(|source| std::cmp::Reverse(source.changed));
    // A database can have a session in two tables.
    let mut seen = HashSet::new();
    found.retain(|source| seen.insert((source.path.clone(), source.row.clone())));
    found
}

fn rows(path: &Path, harness: &'static str) -> Result<Vec<Source>> {
    let db = open(path)?;
    let mut found = Vec::new();
    // OpenCode 2 replaced the table. A database has either or both.
    // Deleting a session there leaves the original.
    let kept = match copied(&db) {
        0 => String::new(),
        copied => {
            format!("AND (time_updated>{copied} OR id IN (SELECT id FROM session_v2))")
        }
    };
    for (table, only) in [("session", kept.as_str()), ("session_v2", "")] {
        let sql = format!("SELECT id,time_updated FROM {table} WHERE parent_id IS NULL {only}");
        let Ok(mut stmt) = db.prepare(&sql) else {
            continue;
        };
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            found.push(Source {
                harness,
                path: path.to_owned(),
                row: Some(row.get(0)?),
                changed: row.get(1)?,
                size: 0,
            });
        }
    }
    Ok(found)
}

/// When OpenCode 2 finished copying the sessions of OpenCode 1 into its own
/// tables, under the same IDs. It keeps the originals, which OpenCode 1 can
/// still add to. 0 when it hasn't.
fn copied(db: &rusqlite::Connection) -> i64 {
    db.query_row(
        "SELECT time_updated FROM kv WHERE key='migration.v1-v2' AND json_extract(value,'$.phase')='completed'",
        [],
        |r| r.get(0),
    )
    .unwrap_or_default()
}

/// The names Codex gave its sessions.
pub(in crate::library) fn names(home: &Path, catalog: &Catalog) -> HashMap<String, String> {
    let mut names = HashMap::new();
    let path = catalog.at_home(home, ".codex/session_index.jsonl");
    let _ = lines(&path, &["\"thread_name\""], |d| {
        names.insert(
            text(&d["id"]).to_owned(),
            text(&d["thread_name"]).to_owned(),
        );
    });
    names
}

/// Read sessions, several at a time, until `end`. Each goes to `done` with
/// what is in it, or nothing when nobody talks in it.
pub(in crate::library) fn read(
    sources: &[Source],
    end: Instant,
    done: impl Fn(&Source, Option<Session>) + Sync,
) {
    each(sources, |source| {
        if Instant::now() < end {
            let found = one(source).ok().flatten();
            done(source, found.filter(Session::talks));
        }
    });
}

fn one(source: &Source) -> Result<Option<Session>> {
    let path = &source.path;
    if trial::is_trial(path) {
        return Ok(None);
    }
    let found = match source.harness {
        "Claude Code" => claude(path),
        "Codex" => codex(path),
        "Gemini CLI" => gemini(path),
        "GitHub Copilot" => copilot(path),
        "Grok" => grok(path),
        "Kiro" if path.file_name().is_some_and(|n| n != "messages.jsonl") => kiro_v2(path),
        "Kiro" => kiro(path),
        "Antigravity" => antigravity(path),
        "Cursor" => cursor(path),
        _ => opencode(path, source.row.as_deref().unwrap_or_default()),
    };
    Ok(found?.filter(|session| !trial::is_trial(session.cwd.as_ref())))
}

/// A message without the parts Claude Code puts in, which start with a tag.
fn typed(message: &str) -> String {
    let message = unwrapped(message);
    let mut out = String::new();
    let mut rest = message.as_str();
    while let Some(start) = rest.find("<system-reminder>") {
        out += &rest[..start];
        let end = rest[start..].find("</system-reminder>");
        rest = end.map_or("", |end| &rest[start + end + "</system-reminder>".len()..]);
    }
    out += rest;
    let text = out.trim();
    if text.starts_with("<command-") {
        let name = between(text, "<command-name>", "</command-name>").unwrap_or_default();
        let args = between(text, "<command-args>", "</command-args>").unwrap_or_default();
        return format!("{} {}", name.trim(), args.trim()).trim().to_owned();
    }
    if let Some(command) = between(text, "<bash-input>", "</bash-input>") {
        return format!("! {command}");
    }
    let added = [
        "<local-command-",
        "<bash-stdout>",
        "<bash-stderr>",
        "<task-notification>",
        "[Request interrupted by user",
    ];
    if added.iter().any(|start| text.starts_with(start)) {
        return String::new();
    }
    text.to_owned()
}

/// Without the tags around what someone pasted.
fn unwrapped(message: &str) -> String {
    let mut parts = message.split("<pasted_content id=\"");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        out += part.split_once("\">").map_or(part, |(_, rest)| rest);
    }
    let mut parts = out.split("</pasted_content");
    let mut plain = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        plain += part.split_once('>').map_or(part, |(_, rest)| rest);
    }
    plain
}

fn claude(path: &Path) -> Result<Option<Session>> {
    let mut found = Session {
        id: path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    let mut named = false;
    let mut aside = false;
    lines(
        path,
        &[
            "\"type\":\"user\"",
            "\"type\":\"text\"",
            "\"ai-title\"",
            "\"custom-title\"",
        ],
        |d| {
            let kind = text(&d["type"]);
            match kind {
                "custom-title" => {
                    found.title = text(&d["customTitle"]).to_owned();
                    named = true;
                }
                "ai-title" if !named => found.title = text(&d["aiTitle"]).to_owned(),
                "user" | "assistant" => {
                    aside |= d["isSidechain"] == true;
                    if found.cwd.is_empty() {
                        found.cwd = text(&d["cwd"]).to_owned();
                    }
                    if d["isMeta"] == true || d["isCompactSummary"] == true {
                        return;
                    }
                    let mine = kind == "user";
                    let content = &d["message"]["content"];
                    let parts = content.as_array().into_iter().flatten();
                    let parts = parts.filter(|part| part["type"] == "text");
                    let parts = parts.map(|part| text(&part["text"]));
                    for part in parts.chain(content.as_str()) {
                        let time = text(&d["timestamp"]);
                        match mine {
                            true => found.add(true, time, &typed(part)),
                            false => found.add(false, time, part),
                        }
                    }
                }
                _ => (),
            }
        },
    )?;
    Ok((!aside).then_some(found))
}

fn codex(path: &Path) -> Result<Option<Session>> {
    let mut found = Session::default();
    let mut person = true;
    let needles = [
        "\"session_meta\"",
        "\"user_message\"",
        "\"agent_message\"",
        "\"UserMessage\"",
        "\"AgentMessage\"",
    ];
    lines(path, &needles, |d| {
        let (p, time) = (&d["payload"], text(&d["timestamp"]));
        let item = &p["item"];
        match text(&p["type"]) {
            _ if d["type"] == "session_meta" => {
                // A fork repeats the start of the session it came from.
                if found.id.is_empty() {
                    found.id = text(&p["id"]).to_owned();
                    found.cwd = text(&p["cwd"]).to_owned();
                    // Subagents and reviews by another model.
                    person = !p["source"].is_object();
                }
            }
            "user_message" => found.add(true, time, text(&p["message"])),
            "agent_message" => found.add(false, time, text(&p["message"])),
            "item_completed" => {
                let mine = item["type"] == "UserMessage";
                if mine || item["type"] == "AgentMessage" {
                    for part in item["content"].as_array().into_iter().flatten() {
                        found.add(mine, time, text(&part["text"]));
                    }
                }
            }
            _ => (),
        }
    })?;
    Ok(person.then_some(found))
}

fn gemini(path: &Path) -> Result<Option<Session>> {
    if !path.iter().any(|part| part == "chats") {
        return Ok(None);
    }
    // Subagents are in a folder with the name of the session.
    if path.parent().is_none_or(|p| !p.ends_with("chats")) {
        return Ok(None);
    }
    let (id, mut messages) = usage::gemini(path)?;
    messages.sort_by(|a, b| text(&a["timestamp"]).cmp(text(&b["timestamp"])));
    let mut found = Session {
        id,
        cwd: usage::gemini_folder(path),
        ..Default::default()
    };
    for m in &messages {
        let mine = m["type"] == "user";
        if !mine && m["type"] != "gemini" {
            continue;
        }
        let content = &m["content"];
        let parts = content.as_array().into_iter().flatten();
        let parts = parts.filter_map(|part| part["text"].as_str());
        let all = parts.chain(content.as_str()).collect::<String>();
        if !(mine && all.starts_with("<session_context>")) {
            found.add(mine, text(&m["timestamp"]), &all);
        }
    }
    Ok(Some(found))
}

fn copilot(path: &Path) -> Result<Option<Session>> {
    let mut found = Session {
        id: above(path, 1),
        ..Default::default()
    };
    let needles = [
        "\"session.start\"",
        "\"user.message\"",
        "\"assistant.message\"",
    ];
    lines(path, &needles, |d| {
        let data = &d["data"];
        let kind = text(&d["type"]);
        if kind == "session.start" {
            found.cwd = text(&data["context"]["cwd"]).to_owned();
        } else if matches!(kind, "user.message" | "assistant.message")
            // Subagents write into the same file.
            && d["agentId"].is_null()
            && data["agentId"].is_null()
        {
            let time = text(&d["timestamp"]);
            found.add(kind == "user.message", time, text(&data["content"]));
        }
    })?;
    let about = fs::read_to_string(path.with_file_name("workspace.yaml")).unwrap_or_default();
    let mut lines = about.lines();
    if let Some(name) = lines.find_map(|line| line.strip_prefix("name: ")) {
        found.title = name.trim_matches(['"', '\'', ' ']).to_owned();
    }
    Ok(Some(found))
}

fn grok(path: &Path) -> Result<Option<Session>> {
    let summary = json(&path.with_file_name("summary.json"));
    if summary["session_kind"] == "subagent" {
        return Ok(None);
    }
    let mut found = Session {
        id: above(path, 1),
        cwd: text(&summary["info"]["cwd"]).to_owned(),
        title: text(&summary["generated_title"]).to_owned(),
        ..Default::default()
    };
    let needles = ["\"user_message_chunk\"", "\"agent_message_chunk\""];
    lines(path, &needles, |d| {
        let update = &d["params"]["update"];
        let mine = update["sessionUpdate"] == "user_message_chunk";
        if mine || update["sessionUpdate"] == "agent_message_chunk" {
            let time = clock(&d["timestamp"]);
            found.stream(mine, &time, text(&update["content"]["text"]));
        }
    })?;
    Ok(Some(found))
}

fn kiro(path: &Path) -> Result<Option<Session>> {
    let about = json(&path.with_file_name("session.json"));
    let mut found = Session {
        id: text(&about["id"]).to_owned(),
        cwd: text(&about["workspacePaths"][0]).to_owned(),
        title: text(&about["title"]).to_owned(),
        ..Default::default()
    };
    lines(path, &["\"user\"", "\"assistant\""], |d| {
        let p = &d["payload"];
        let mine = p["type"] == "user";
        if mine || p["type"] == "assistant" {
            found.add(mine, text(&d["timestamp"]), text(&p["content"]));
        }
    })?;
    Ok(Some(found))
}

fn kiro_v2(path: &Path) -> Result<Option<Session>> {
    let about = json(&path.with_extension("json"));
    if about["parent_session_id"].is_string() {
        return Ok(None);
    }
    let mut found = Session {
        id: text(&about["session_id"]).to_owned(),
        cwd: text(&about["cwd"]).to_owned(),
        title: text(&about["title"]).to_owned(),
        ..Default::default()
    };
    // Only messages that people wrote have a time.
    let mut time = String::new();
    lines(path, &["\"Prompt\"", "\"AssistantMessage\""], |d| {
        let data = &d["data"];
        if data["meta"]["timestamp"].is_i64() {
            time = clock(&data["meta"]["timestamp"]);
        }
        for part in data["content"].as_array().into_iter().flatten() {
            if part["kind"] == "text" {
                found.add(d["kind"] == "Prompt", &time, text(&part["data"]));
            }
        }
    })?;
    Ok(Some(found))
}

fn antigravity(path: &Path) -> Result<Option<Session>> {
    let id = above(path, 3);
    let (cwd, ..) = conversation(path, &id).unwrap_or_default();
    let about = summaries(path).and_then(|db| {
        let sql = "SELECT title,parent_conversation_id<>'' FROM conversation_summaries \
                   WHERE conversation_id=?1";
        Ok(db.query_row(sql, [&id], |r| Ok((r.get(0)?, r.get(1)?)))?)
    });
    let (title, child) = about.unwrap_or_default();
    if child {
        return Ok(None);
    }
    let mut found = Session {
        id,
        cwd,
        title,
        ..Default::default()
    };
    lines(path, &["\"USER_INPUT\"", "\"PLANNER_RESPONSE\""], |d| {
        let mine = d["type"] == "USER_INPUT";
        if mine || d["type"] == "PLANNER_RESPONSE" {
            let content = text(&d["content"]);
            let request = between(content, "<USER_REQUEST>", "</USER_REQUEST>");
            let content = request.filter(|_| mine).unwrap_or(content);
            found.add(mine, text(&d["created_at"]), content);
        }
    })?;
    Ok(Some(found))
}

fn cursor(path: &Path) -> Result<Option<Session>> {
    let id = path.file_stem().unwrap_or_default().to_string_lossy();
    let mut folders = path.ancestors();
    let slug = folders.find(|p| p.ends_with("agent-transcripts"));
    let slug = slug.map(|p| above(p, 1)).unwrap_or_default();
    let mut found = Session {
        id: id.into(),
        cwd: folder(Path::new("/"), &slug)
            .map(|p| p.to_string_lossy().into())
            .unwrap_or_default(),
        ..Default::default()
    };
    let mut time = changed(path)?;
    lines(path, &["\"role\""], |d| {
        let mine = d["role"] == "user";
        for part in d["message"]["content"].as_array().into_iter().flatten() {
            let message = text(&part["text"]);
            if let Some(at) = between(message, "<timestamp>", "</timestamp>") {
                time = prompted(at).map_or_else(|| time.clone(), stamp);
            }
            let query = between(message, "<user_query>", "</user_query>");
            found.add(mine, &time, query.filter(|_| mine).unwrap_or(message));
        }
    })?;
    Ok(Some(found))
}

fn opencode(path: &Path, id: &str) -> Result<Option<Session>> {
    let db = open(path)?;
    let mut found = Session {
        id: id.to_owned(),
        ..Default::default()
    };
    for table in ["session", "session_v2"] {
        let sql = format!("SELECT directory,coalesce(title,'') FROM {table} WHERE id=?1");
        if let Ok((cwd, title)) = db.query_row(&sql, [id], |r| Ok((r.get(0)?, r.get(1)?))) {
            (found.cwd, found.title) = (cwd, title);
        }
    }
    // A session that never got a name has the time in it.
    if found.title.starts_with("New session - ") {
        found.title.clear();
    }
    const TIME: &str = "strftime('%Y-%m-%dT%H:%M:%SZ',p.time_created/1000,'unixepoch')";
    // The start of each row names its type. Results can be megabytes.
    let old = format!(
        "SELECT json_extract(m.data,'$.role')='user',{TIME},json_extract(p.data,'$.text') \
         FROM part p JOIN message m ON m.id=p.message_id WHERE p.session_id=?1 \
         AND substr(p.data,1,300) LIKE '%\"type\":\"text\"%' AND json_extract(p.data,'$.type')='text' \
         AND json_extract(p.data,'$.synthetic') IS NOT 1 AND json_extract(p.data,'$.ignored') IS NOT 1"
    );
    // What OpenCode 2 has as well, or deleted there.
    let only = format!(
        "AND m.time_created>{} AND NOT EXISTS(SELECT 1 FROM session_message c WHERE c.id=m.id)",
        copied(&db)
    );
    let order = "ORDER BY p.time_created,p.id";
    let stmt = db.prepare(&format!("{old} {only} {order}"));
    if let Ok(mut stmt) = stmt.or_else(|_| db.prepare(&format!("{old} {order}"))) {
        let mut rows = stmt.query([id])?;
        while let Some(row) = rows.next()? {
            let text = row.get::<_, Option<String>>(2)?.unwrap_or_default();
            found.add(row.get(0)?, &row.get::<_, String>(1)?, &text);
        }
    }
    // Answers had their text in the message before it got a table of its own.
    let mut parts = HashMap::<String, Vec<String>>::new();
    let sql = "SELECT message_id,json_extract(data,'$.text') FROM session_part \
               WHERE session_id=?1 AND type='text' ORDER BY message_id,ordinal";
    if let Ok(mut stmt) = db.prepare(sql) {
        let mut rows = stmt.query([id])?;
        while let Some(row) = rows.next()? {
            let text = row.get::<_, Option<String>>(1)?.unwrap_or_default();
            parts.entry(row.get(0)?).or_default().push(text);
        }
    }
    let new = format!(
        "SELECT p.type,{TIME},p.data,p.id FROM session_message p WHERE p.session_id=?1 \
         AND p.type IN ('user','assistant') ORDER BY p.seq"
    );
    if let Ok(mut stmt) = db.prepare(&new) {
        let mut rows = stmt.query([id])?;
        while let Some(row) = rows.next()? {
            let mine = row.get::<_, String>(0)? == "user";
            let time = row.get::<_, String>(1)?;
            let data: Value = serde_json::from_str(&row.get::<_, String>(2)?)?;
            if mine {
                found.add(true, &time, text(&data["text"]));
            }
            for part in parts.remove(&row.get::<_, String>(3)?).unwrap_or_default() {
                found.add(mine, &time, &part);
            }
            for part in data["content"].as_array().into_iter().flatten() {
                if part["type"] == "text" {
                    found.add(mine, &time, text(&part["text"]));
                }
            }
        }
    }
    // Both versions can go on with a session.
    found.messages.sort_by(|a, b| a.time.cmp(&b.time));
    Ok(Some(found))
}
