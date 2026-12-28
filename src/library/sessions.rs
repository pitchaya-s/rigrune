//! Find and resume what people and agents wrote in any harness. A copy of the
//! messages, without secrets, is in a database of its own. It follows the logs:
//! a session that its harness deletes goes from here too.
use super::{
    Library,
    accounts::{self, launcher::Launcher},
    activity::logs::talk::{self, Session, Source},
    storage::LockedLibrary,
};
use crate::{Catalog, hooks::quote, secrets};
use anyhow::{Context, Result, ensure};
use memchr::memmem::Finder;
use rusqlite::{Connection, OpenFlags, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::ErrorKind,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::Path,
    sync::Mutex,
    time::{Duration, Instant},
};

const FILE: &str = "sessions.db";
/// Another version starts over, which reads every log again.
const VERSION: i64 = 2;
/// How long one request reads logs. The next one goes on from there, so a list
/// shows the latest sessions at once, and years of logs come in after them.
const TURN: Duration = Duration::from_millis(1200);
/// More than this is a file someone pasted.
const LONGEST: usize = 200_000;
const SHOWN: usize = 100;

#[derive(Deserialize, Serialize)]
#[serde(tag = "operation", rename_all = "lowercase")]
pub(crate) enum Request {
    /// The latest sessions, or those with all of these words.
    List {
        #[serde(default)]
        query: String,
        harnesses: Option<Vec<String>>,
        /// A folder, or the end of its path. Folders in it count.
        #[serde(default)]
        project: Option<String>,
        #[serde(default)]
        limit: Option<usize>,
    },
    /// All of one. The start of its ID is enough, and so is no harness, as
    /// long as only one session fits.
    Read { harness: String, id: String },
    /// Open the harness in a terminal, with this session.
    Resume { harness: String, id: String },
}

/// Delete the copy. The logs stay.
pub(super) fn forget(root: &Path) -> Result<()> {
    for file in [FILE.to_owned(), format!("{FILE}-journal")] {
        match fs::remove_file(root.join(file)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => (),
        }
    }
    Ok(())
}

impl Library {
    pub(super) fn sessions(&self, request: Request) -> Result<Value> {
        if self.preferences(None)?["sessions:search"] == false {
            forget(&self.root)?;
            return Ok(json!({"off": true}));
        }
        match request {
            Request::List {
                query,
                harnesses,
                project,
                limit,
            } => {
                let catalog = LockedLibrary::open(&self.root)?.state.catalog;
                let mut db = self.database()?;
                // A sandbox can keep it from being written. It then has what
                // was there the last time someone searched.
                let behind = db.is_readonly("main")?;
                let left = match behind {
                    true => 0,
                    false => self.update(&mut db, &catalog)?,
                };
                let project = project.as_deref();
                let limit = limit.unwrap_or(SHOWN);
                let mut found = list(&db, &query, harnesses.as_deref(), project, limit)?;
                found["left"] = left.into();
                if behind {
                    found["behind"] = true.into();
                }
                Ok(found)
            }
            Request::Read { harness, id } => {
                let db = self.database()?;
                let Row {
                    keys,
                    about: mut found,
                } = find(&db, &harness, &id)?;
                let cwd = found["cwd"].as_str().unwrap_or_default().to_owned();
                let sql = "SELECT mine,time,text FROM messages WHERE session=?1 ORDER BY number";
                let mut stmt = db.prepare(sql)?;
                let mut messages = Vec::new();
                for key in keys {
                    let mut rows = stmt.query([key])?;
                    while let Some(r) = rows.next()? {
                        let (mine, time) = (r.get::<_, bool>(0)?, r.get::<_, String>(1)?);
                        let text = r.get::<_, String>(2)?;
                        messages.push(json!({"mine": mine, "time": time, "text": text}));
                    }
                }
                found["messages"] = messages.into();
                found["gone"] = (!Path::new(&cwd).is_dir()).into();
                if let Some((name, args)) = resume(&harness, &id) {
                    let words = std::iter::once(name).chain(args.iter().map(String::as_str));
                    let words = words.map(quote).collect::<Vec<_>>().join(" ");
                    found["command"] = format!("cd {} && {words}", quote(&cwd)).into();
                }
                Ok(found)
            }
            Request::Resume { harness, id } => {
                let (cwd, program, args) = self.resumable(&harness, &id)?;
                let args = args.iter().map(String::as_str).collect::<Vec<_>>();
                Launcher::detect()?.launch(&program, Path::new(&cwd), &args)?;
                Ok(json!({}))
            }
        }
    }

    /// The folder, program and arguments that open a session again.
    pub(crate) fn resumable(
        &self,
        harness: &str,
        id: &str,
    ) -> Result<(String, std::path::PathBuf, Vec<String>)> {
        let session = find(&self.database()?, harness, id)?;
        let cwd = session.text("cwd").to_owned();
        ensure!(
            Path::new(&cwd).is_dir(),
            "The folder of this session is gone: {cwd}"
        );
        let (name, args) = resume(harness, id).context("Unknown harness")?;
        let program = accounts::binary(&self.home, name)
            .with_context(|| format!("{harness} isn't installed here. There is no {name}"))?;
        Ok((cwd, program, args))
    }

    fn database(&self) -> Result<Connection> {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.root)?;
        let path = self.root.join(FILE);
        // Nobody else may read it, from before there is anything in it.
        let writable = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(&path);
        if let Err(e) = writable {
            if e.kind() == ErrorKind::ReadOnlyFilesystem && path.is_file() {
                let db = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
                let version: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
                if version == VERSION {
                    return Ok(db);
                }
            }
            return Err(e.into());
        }
        let db = Connection::open(&path)?;
        // The window and a command can use it at the same time.
        db.busy_timeout(Duration::from_secs(20))?;
        // What a harness deleted doesn't stay in the empty parts of the file.
        db.pragma_update(None, "secure_delete", true)?;
        let version: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version != VERSION {
            db.execute_batch(&format!(
                "BEGIN IMMEDIATE;
                DROP TABLE IF EXISTS sources; DROP TABLE IF EXISTS sessions; DROP TABLE IF EXISTS messages;
                CREATE TABLE sources(name TEXT PRIMARY KEY, changed INTEGER, size INTEGER) WITHOUT ROWID;
                CREATE TABLE sessions(key INTEGER PRIMARY KEY, source TEXT UNIQUE, harness TEXT, id TEXT,
                  cwd TEXT, title TEXT, started TEXT, updated TEXT, count INTEGER);
                CREATE INDEX sessions_id ON sessions(harness, id);
                CREATE TABLE messages(session INTEGER, number INTEGER, mine INTEGER, time TEXT, text TEXT,
                  PRIMARY KEY(session, number)) WITHOUT ROWID;
                PRAGMA user_version={VERSION}; COMMIT;"
            ))?;
        }
        Ok(db)
    }

    /// Read what is new in the logs, the latest first, for one turn. Says how
    /// many sessions are left.
    fn update(&self, db: &mut Connection, catalog: &Catalog) -> Result<usize> {
        let end = Instant::now() + TURN;
        let sources = talk::sources(&self.home, catalog);
        let known = db
            .prepare("SELECT name,changed,size FROM sources")?
            .query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?
            .collect::<rusqlite::Result<HashMap<String, (i64, i64)>>>()?;
        let names = sources.iter().map(name).collect::<HashSet<_>>();
        let gone = known.keys().filter(|name| !names.contains(*name));
        let gone = gone.cloned().collect::<Vec<_>>();
        let new = sources
            .into_iter()
            .filter(|s| known.get(&name(s)) != Some(&(s.changed, s.size)))
            .collect::<Vec<_>>();
        let found = Mutex::new(Vec::new());
        talk::read(&new, end, |source, session| {
            let session = session.map(clean);
            if let Ok(mut found) = found.lock() {
                found.push((name(source), source.clone(), session));
            }
        });
        let found = found.into_inner().unwrap_or_default();
        let titles = talk::names(&self.home, catalog);
        let write = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        for name in gone.iter().chain(found.iter().map(|(name, ..)| name)) {
            write.execute(
                "DELETE FROM messages WHERE session=(SELECT key FROM sessions WHERE source=?1)",
                [name],
            )?;
            write.execute("DELETE FROM sessions WHERE source=?1", [name])?;
            write.execute("DELETE FROM sources WHERE name=?1", [name])?;
        }
        for (name, source, session) in &found {
            write.execute(
                "INSERT INTO sources VALUES(?1,?2,?3)",
                params![name, source.changed, source.size],
            )?;
            if let Some(session) = session {
                add(&write, name, source.harness, session)?;
            }
        }
        // Codex names a session after its first answer, in another file.
        let codex = write
            .prepare("SELECT key,id,title FROM sessions WHERE harness='Codex'")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<Vec<(i64, String, String)>>>()?;
        for (key, id, title) in codex {
            let name = titles
                .get(&id)
                .map(|name| name.trim_start_matches(['#', ' ']));
            if let Some(name) = name.filter(|name| *name != title) {
                write.execute(
                    "UPDATE sessions SET title=?2 WHERE key=?1",
                    params![key, name],
                )?;
            }
        }
        write.commit()?;
        Ok(new.len() - found.len())
    }
}

/// What tells a source from the others.
fn name(source: &Source) -> String {
    let path = source.path.to_string_lossy();
    match &source.row {
        Some(row) => format!("{path}#{row}"),
        None => path.into(),
    }
}

/// A session as the copy has it: without secrets, and with a title.
fn clean(mut session: Session) -> Session {
    for message in &mut session.messages {
        if message.text.len() > LONGEST {
            let end = (0..=LONGEST)
                .rev()
                .find(|i| message.text.is_char_boundary(*i));
            message.text.truncate(end.unwrap_or_default());
            message.text.push('…');
        }
        message.text = secrets::take_out(&message.text).0;
    }
    let title = session.title.trim_start_matches(['#', ' ']).trim_end();
    session.title = title.to_owned();
    if session.title.is_empty() {
        let mut mine = session.messages.iter().filter(|m| m.mine);
        let command = |text: &str| text.starts_with('/');
        let first = mine.clone().find(|m| !command(&m.text));
        let first = first.or_else(|| mine.next()).map_or("", |m| &m.text);
        let line = first.trim_start_matches(['#', ' ', '\n']);
        let line = line.lines().next().unwrap_or_default();
        session.title = line.chars().take(100).collect();
        if session.title.len() < line.len() {
            session.title.push('…');
        }
    }
    session
}

fn add(db: &Connection, name: &str, harness: &str, session: &Session) -> Result<()> {
    let times = || session.messages.iter().map(|m| &m.time);
    db.execute(
        "INSERT INTO sessions(source,harness,id,cwd,title,started,updated,count) \
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
        params![
            name,
            harness,
            session.id,
            session.cwd,
            session.title,
            times().min(),
            times().max(),
            session.messages.len() as i64,
        ],
    )?;
    let key = db.last_insert_rowid();
    let mut stmt = db.prepare_cached("INSERT INTO messages VALUES(?1,?2,?3,?4,?5)")?;
    for (number, m) in session.messages.iter().enumerate() {
        stmt.execute(params![key, number as i64, m.mine, m.time, m.text])?;
    }
    Ok(())
}

/// Sessions as people know them, with the one that changed last first. Codex
/// can go on with one in another file.
struct Row {
    keys: Vec<i64>,
    about: Value,
}

impl Row {
    fn text(&self, name: &str) -> &str {
        self.about[name].as_str().unwrap_or_default()
    }
}

fn rows(db: &Connection) -> Result<Vec<Row>> {
    let mut rows = Vec::<Row>::new();
    let mut places = HashMap::<(String, String), usize>::new();
    let mut stmt = db.prepare(
        "SELECT harness,id,key,cwd,title,started,updated,count FROM sessions ORDER BY started",
    )?;
    let mut found = stmt.query([])?;
    while let Some(r) = found.next()? {
        let text = |i| r.get::<_, String>(i);
        let (harness, id) = (text(0)?, text(1)?);
        let (key, count) = (r.get(2)?, r.get::<_, i64>(7)?);
        let place = *places
            .entry((harness.clone(), id.clone()))
            .or_insert(rows.len());
        match rows.get_mut(place) {
            Some(row) => {
                row.keys.push(key);
                let count = count + row.about["count"].as_i64().unwrap_or_default();
                row.about["count"] = count.into();
                row.about["updated"] = text(6)?.into();
            }
            None => rows.push(Row {
                keys: vec![key],
                about: json!({
                    "harness": harness, "id": id, "cwd": text(3)?, "title": text(4)?,
                    "started": text(5)?, "updated": text(6)?, "count": count,
                }),
            }),
        }
    }
    // As much of each ID as tells it from the others.
    rows.sort_by(|a, b| a.text("id").cmp(b.text("id")));
    let shared = |a: &str, b: &str| a.chars().zip(b.chars()).take_while(|(a, b)| a == b).count();
    let same = rows
        .windows(2)
        .map(|r| shared(r[0].text("id"), r[1].text("id")));
    let same = std::iter::once(0)
        .chain(same)
        .chain([0])
        .collect::<Vec<_>>();
    for (i, row) in rows.iter_mut().enumerate() {
        let length = 8.max(same[i] + 1).max(same[i + 1] + 1);
        let short = row.text("id").chars().take(length).collect::<String>();
        row.about["short"] = short.into();
    }
    rows.sort_by(|a, b| b.text("updated").cmp(a.text("updated")));
    Ok(rows)
}

fn find(db: &Connection, harness: &str, id: &str) -> Result<Row> {
    let mut found = rows(db)?;
    found.retain(|row| {
        (harness.is_empty() || row.text("harness") == harness) && row.text("id").starts_with(id)
    });
    if let Some(i) = found.iter().position(|row| row.text("id") == id) {
        return Ok(found.swap_remove(i));
    }
    ensure!(
        found.len() < 2,
        "{} sessions start with {id}. Use more of the ID",
        found.len()
    );
    found
        .pop()
        .context("There is no session with this ID any more")
}

/// Where the words of a search are in one session.
#[derive(Default)]
struct Hit {
    /// One bit for each word.
    words: u32,
    /// How many of them the message with the most has, and which that is.
    best: (u32, i64, i64),
}

fn list(
    db: &Connection,
    query: &str,
    harnesses: Option<&[String]>,
    project: Option<&str>,
    limit: usize,
) -> Result<Value> {
    let mut rows = rows(db)?;
    let all = rows.len();
    rows.retain(|row| harnesses.is_none_or(|list| list.iter().any(|h| h == row.text("harness"))));
    let mut projects: Vec<(String, usize)> = Vec::new();
    for row in &rows {
        let cwd = row.text("cwd");
        match projects.iter_mut().find(|(path, _)| path == cwd) {
            Some((_, count)) => *count += 1,
            None if cwd.is_empty() => (),
            None => projects.push((cwd.to_owned(), 1)),
        }
    }
    if let Some(project) = project {
        rows.retain(|row| {
            let cwd = Path::new(row.text("cwd"));
            cwd.starts_with(project) || cwd.ends_with(project)
        });
    }
    let words = query.to_lowercase();
    let words = words.split_whitespace().take(32).collect::<Vec<_>>();
    // The message to show a part of, by its session and number.
    let mut shown = HashMap::new();
    if !words.is_empty() {
        let finders = words.iter().map(|w| Finder::new(w.as_bytes()));
        let finders = finders.collect::<Vec<_>>();
        let every = u32::MAX >> (32 - words.len());
        let mut hits = search(db, &finders)?;
        let mut places = HashMap::new();
        rows.retain(|row| {
            let titled = mask(&finders, &row.text("title").to_lowercase());
            let hit = row.keys.iter().filter_map(|key| hits.remove(key));
            let hit = hit.fold(Hit::default(), |a, b| Hit {
                words: a.words | b.words,
                best: a.best.max(b.best),
            });
            let (best, key, number) = hit.best;
            // In the title, then in one message, then anywhere.
            let place = match () {
                () if titled == every => 0,
                () if best == words.len() as u32 => 1,
                () => 2,
            };
            places.insert(row.keys[0], place);
            if best > 0 {
                shown.insert(row.keys[0], (key, number));
            }
            titled | hit.words == every
        });
        // Keeps the order by time within each.
        rows.sort_by_key(|row| places[&row.keys[0]]);
    }
    let total = rows.len();
    rows.truncate(limit);
    let mut stmt = db.prepare("SELECT text FROM messages WHERE session=?1 AND number=?2")?;
    let mut before = db.prepare("SELECT count FROM sessions WHERE key=?1")?;
    for row in &mut rows {
        if let Some((key, number)) = shown.get(&row.keys[0]) {
            let message: String = stmt.query_row([key, number], |r| r.get(0))?;
            row.about["excerpt"] = excerpt(&message, &words).into();
            let mut at = *number;
            for key in row.keys.iter().take_while(|k| *k != key) {
                at += before.query_row([key], |r| r.get::<_, i64>(0))?;
            }
            row.about["message"] = at.into();
        }
    }
    let projects = projects.iter().map(|(path, count)| {
        let name = Path::new(path).file_name().unwrap_or_default();
        json!({"path": path, "name": name.to_string_lossy(), "count": count})
    });
    Ok(json!({
        "all": all,
        "total": total,
        "sessions": rows.into_iter().map(|row| row.about).collect::<Vec<_>>(),
        "projects": projects.collect::<Vec<_>>(),
    }))
}

fn mask(finders: &[Finder], text: &str) -> u32 {
    let found = finders.iter().enumerate();
    let found = found.filter(|(_, finder)| finder.find(text.as_bytes()).is_some());
    found.fold(0, |mask, (i, _)| mask | 1 << i)
}

/// Look through every message. That takes a moment for years of them, and finds
/// parts of words and languages that don't put spaces between them.
fn search(db: &Connection, finders: &[Finder]) -> Result<HashMap<i64, Hit>> {
    let mut hits = HashMap::<i64, Hit>::new();
    let mut stmt = db.prepare("SELECT session,number,text FROM messages")?;
    let mut rows = stmt.query([])?;
    let mut low = String::new();
    while let Some(row) = rows.next()? {
        let text = row.get_ref(2)?.as_str()?;
        if text.is_ascii() {
            low.clear();
            low.push_str(text);
            low.make_ascii_lowercase();
        } else {
            low = text.to_lowercase();
        }
        let found = mask(finders, &low);
        if found > 0 {
            let hit = hits.entry(row.get(0)?).or_default();
            hit.words |= found;
            if found.count_ones() > hit.best.0 {
                hit.best = (found.count_ones(), row.get(0)?, row.get(1)?);
            }
        }
    }
    Ok(hits)
}

/// The part of a message around the first word it has.
fn excerpt(message: &str, words: &[&str]) -> String {
    let low = message.to_lowercase();
    let at = words.iter().filter_map(|word| low.find(word)).min();
    let at = low[..at.unwrap_or_default()].chars().count();
    let chars = message.chars().collect::<Vec<_>>();
    let mut start = at.min(chars.len()).saturating_sub(50);
    if start > 0 {
        // From the start of a word, if one starts soon.
        let space = chars[start..]
            .iter()
            .take(20)
            .position(|c| c.is_whitespace());
        start += space.map_or(0, |i| i + 1);
    }
    let end = (start + 220).min(chars.len());
    let text = chars[start..end].iter().collect::<String>();
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let (before, after) = (start > 0, end < chars.len());
    format!(
        "{}{text}{}",
        if before { "…" } else { "" },
        if after { "…" } else { "" }
    )
}

/// The command and options that open a session again.
fn resume(harness: &str, id: &str) -> Option<(&'static str, Vec<String>)> {
    let (_, name) = accounts::TOOLS.iter().find(|(tool, _)| *tool == harness)?;
    let words: &[&str] = match harness {
        "Codex" => &["resume"],
        "Kiro" => &["chat", "--resume-id"],
        "OpenCode" | "Kilo Code" => &["--session"],
        "Antigravity" => &["--conversation"],
        _ => &["--resume"],
    };
    let mut args = words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    match (harness, args.last_mut()) {
        // Their option also works without a session, so it has to be one word.
        ("Cursor" | "GitHub Copilot", Some(last)) => *last += &format!("={id}"),
        _ => args.push(id.to_owned()),
    }
    Some((name, args))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct Home(tempfile::TempDir);
    impl Home {
        fn path(&self) -> PathBuf {
            self.0.path().canonicalize().unwrap()
        }
        fn log(&self, path: &str, lines: &[Value]) -> Result<PathBuf> {
            let path = self.path().join(path);
            fs::create_dir_all(path.parent().context("No parent")?)?;
            let lines = lines.iter().map(Value::to_string).collect::<Vec<_>>();
            fs::write(&path, lines.join("\n"))?;
            Ok(path)
        }
        fn library(&self) -> Library {
            Library {
                home: self.path(),
                root: self.path().join(".local/share/rigrune"),
            }
        }
        fn list(&self, query: &str) -> Result<Value> {
            self.library().sessions(Request::List {
                query: query.into(),
                harnesses: None,
                project: None,
                limit: None,
            })
        }
    }

    fn claude(kind: &str, content: Value) -> Value {
        json!({"type":kind,"timestamp":"2026-12-24T10:00:00Z","cwd":"/work/shop",
            "message":{"role":kind,"content":content}})
    }

    #[test]
    fn the_copy_has_no_secrets_and_follows_the_logs() -> Result<()> {
        let h = Home(tempfile::tempdir()?);
        let token = format!("ghp_{}", "a1B2c3D4e5".repeat(4));
        let log = h.log(
            ".claude/projects/shop/one.jsonl",
            &[
                claude(
                    "user",
                    json!(format!("Fix the login bug, my token is {token}")),
                ),
                claude(
                    "user",
                    json!([{"type":"tool_result","content":"SECRETTOOL"}]),
                ),
                claude(
                    "assistant",
                    json!([{"type":"text","text":"Fixed the redirect"}]),
                ),
                json!({"type":"ai-title","aiTitle":"Login redirect"}),
            ],
        )?;
        // A subagent, and a review by another model, are not sessions.
        h.log(
            ".claude/projects/shop/one/subagents/agent-a.jsonl",
            &[claude("user", json!("login as a subagent"))],
        )?;
        let meta = |source: Value| json!({"type":"session_meta","payload":{"id":"two","cwd":"/work/api","source":source}});
        let said = |kind: &str, text: &str| {
            json!({"type":"event_msg","timestamp":"2026-12-24T11:00:00Z",
                "payload":{"type":kind,"message":text}})
        };
        let talk = [
            said("user_message", "Why does LOGIN fail?"),
            said("agent_message", "Die Prüfung"),
        ];
        let codex = [&[meta(json!("cli"))], &talk[..]].concat();
        h.log(".codex/sessions/2026/12/24/rollout-two.jsonl", &codex)?;
        let review = [&[meta(json!({"subagent":"review"}))], &talk[..]].concat();
        h.log(".codex/sessions/2026/12/24/rollout-three.jsonl", &review)?;

        let found = h.list("login")?;
        assert_eq!(found["total"], 2, "{found:#}");
        // The latest first.
        assert_eq!(found["sessions"][0]["title"], "Why does LOGIN fail?");
        assert_eq!(found["sessions"][1]["title"], "Login redirect");
        // In different messages, and with other letters than ASCII.
        assert_eq!(h.list("login prüf")?["sessions"][0]["harness"], "Codex");
        assert_eq!(h.list("SECRETTOOL")?["total"], 0);
        let read = h.library().sessions(Request::Read {
            harness: String::new(),
            id: "on".into(),
        })?;
        assert_eq!(
            read["messages"][0]["text"],
            "Fix the login bug, my token is [hidden]"
        );
        // Its folder isn't here, so there is nothing to resume.
        assert_eq!(read["gone"], true);
        assert!(read["command"].is_null());
        let copy = h.library().root.join(FILE);
        let bytes = fs::read(&copy)?;
        assert!(memchr::memmem::find(&bytes, token.as_bytes()).is_none());

        // Whoever deletes a session doesn't expect it here either.
        fs::remove_file(log)?;
        assert_eq!(h.list("")?["total"], 1);
        assert!(memchr::memmem::find(&fs::read(&copy)?, b"redirect").is_none());
        let off = json!({"sessions:search": false});
        h.library().preferences(off.as_object().cloned())?;
        assert!(!copy.exists());
        assert_eq!(h.list("")?, json!({"off": true}));
        assert!(!copy.exists());
        Ok(())
    }

    /// OpenCode 2 copies older sessions into tables of its own, with the same
    /// IDs. It keeps the originals, also of those that someone deletes later.
    #[test]
    fn opencode_sessions_in_both_versions_show_once() -> Result<()> {
        let h = Home(tempfile::tempdir()?);
        let path = h.log(".local/share/opencode/opencode.db", &[])?;
        Connection::open(path)?.execute_batch(
            r#"CREATE TABLE kv(key,value,time_updated);
            CREATE TABLE session(id,parent_id,directory,title,time_updated);
            CREATE TABLE message(id,session_id,time_created,data);
            CREATE TABLE part(id,message_id,session_id,time_created,data);
            CREATE TABLE session_v2(id,parent_id,directory,title,time_updated);
            CREATE TABLE session_message(id,session_id,type,seq,time_created,data);
            CREATE TABLE session_part(message_id,session_id,ordinal,type,data);
            INSERT INTO kv VALUES('migration.v1-v2','{"phase":"completed"}',5000);
            INSERT INTO session VALUES('both',NULL,'/work','Old',9000),('deleted',NULL,'/work','Deleted',1000);
            INSERT INTO message VALUES('m1','both',1000,'{"role":"user"}'),('m4','both',9000,'{"role":"user"}'),
              ('gone','both',2000,'{"role":"user"}'),('m0','deleted',1000,'{"role":"user"}');
            INSERT INTO part VALUES('p1','m1','both',1000,'{"type":"text","text":"one"}'),
              ('p4','m4','both',9000,'{"type":"text","text":"four"}'),
              ('p2','gone','both',2000,'{"type":"text","text":"reverted"}'),
              ('p0','m0','deleted',1000,'{"type":"text","text":"zero"}');
            INSERT INTO session_v2 VALUES('both',NULL,'/work',NULL,8000);
            INSERT INTO session_message VALUES('m1','both','user',0,1000,'{"text":"one"}'),
              ('m2','both','assistant',1,2000,'{"content":[{"type":"text","text":"two"}]}'),
              ('m3','both','assistant',2,8000,'{"content":[]}');
            INSERT INTO session_part VALUES('m3','both',0,'text','{"type":"text","text":"three"}');"#,
        )?;
        let found = h.list("")?;
        assert_eq!(found["total"], 1, "{found:#}");
        let read = h.library().sessions(Request::Read {
            harness: "OpenCode".into(),
            id: "both".into(),
        })?;
        let messages = read["messages"].as_array().context("No messages")?;
        let texts = messages.iter().map(|m| &m["text"]).collect::<Vec<_>>();
        assert_eq!(texts, ["one", "two", "three", "four"]);
        assert_eq!(read["cwd"], "/work");
        Ok(())
    }
}
