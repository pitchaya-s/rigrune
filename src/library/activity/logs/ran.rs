//! The shell commands in session logs, by how each one starts.
use super::{
    super::{DAYS, shell},
    each, files, lines, text,
};
use crate::{Catalog, library::usage};
use anyhow::Result;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    path::Path,
    sync::Mutex,
    time::SystemTime,
};

#[derive(Default)]
pub(in super::super) struct Ran {
    /// How often each harness ran what starts like this, and when it last did.
    pub commands: BTreeMap<String, BTreeMap<&'static str, (u64, String)>>,
    /// Harnesses with at least one session in the period.
    pub sessions: BTreeSet<&'static str>,
    /// Resumed and forked sessions repeat earlier calls.
    seen: HashSet<String>,
}

struct Reader<'a> {
    harness: &'static str,
    since: &'a str,
    ran: &'a Mutex<Ran>,
}

pub(in super::super) fn read(
    home: &Path,
    catalog: &Catalog,
    harnesses: Option<&[String]>,
    since: &str,
    now: SystemTime,
) -> Ran {
    let ran = Mutex::new(Ran::default());
    let files = files(home, catalog, harnesses, DAYS, now);
    each(&files, |&(ref path, harness)| {
        let ran = &ran;
        let reader = Reader {
            harness,
            since,
            ran,
        };
        // One unreadable log says nothing about the others.
        let _ = reader.read(path);
    });
    ran.into_inner().unwrap_or_default()
}

impl Reader<'_> {
    fn line(&self, line: &str, time: &str, id: &str) {
        self.add(|| shell::commands(line), time, id);
    }

    /// Record the commands of one call. `id` tells copies of it apart.
    fn add(&self, commands: impl FnOnce() -> Vec<Vec<String>>, time: &str, id: &str) {
        if time.get(..10).is_none_or(|day| day < self.since) {
            return;
        }
        let starts = commands()
            .iter()
            .filter_map(|words| shell::start(words))
            .collect::<Vec<_>>();
        let Ok(mut ran) = self.ran.lock() else {
            return;
        };
        ran.sessions.insert(self.harness);
        if !ran.seen.insert(format!("{} {id}", self.harness)) {
            return;
        }
        for start in starts {
            let harnesses = ran.commands.entry(start).or_default();
            let (count, last) = harnesses.entry(self.harness).or_default();
            *count += 1;
            if last.as_str() < time {
                *last = time.to_owned();
            }
        }
    }

    fn read(&self, path: &Path) -> Result<()> {
        match self.harness {
            "Claude Code" => self.claude(path),
            "Codex" => self.codex(path),
            "Gemini CLI" => self.gemini(path),
            "GitHub Copilot" => lines(path, &["\"tool.execution_start\""], |d| {
                let data = &d["data"];
                if matches!(text(&data["toolName"]), "bash" | "powershell") {
                    let command = text(&data["arguments"]["command"]);
                    self.line(command, text(&d["timestamp"]), text(&d["id"]));
                }
            }),
            "Grok" => lines(path, &["\"run_terminal_command\""], |d| {
                let update = &d["params"]["update"];
                if update["sessionUpdate"] == "tool_call" {
                    let time = super::sessions::clock(&d["timestamp"]);
                    let id = format!("{} {}", d["params"]["sessionId"], update["toolCallId"]);
                    self.line(text(&update["rawInput"]["command"]), &time, &id);
                }
            }),
            "Kiro" if path.file_name().is_some_and(|n| n != "messages.jsonl") => self.kiro_v2(path),
            "Kiro" => lines(path, &["\"execute_bash\"", "\"execute_pwsh\""], |d| {
                let p = &d["payload"];
                if p["type"] == "tool_call" {
                    let id = format!("{} {}", p["executionId"], d["id"]);
                    self.line(text(&p["args"]["command"]), text(&d["timestamp"]), &id);
                }
            }),
            "Antigravity" => lines(path, &["\"run_command\""], |d| {
                let calls = d["tool_calls"].as_array().into_iter().flatten();
                for (i, call) in calls.enumerate() {
                    if call["name"] == "run_command" {
                        // Each argument is JSON of its own.
                        let line = text(&call["args"]["CommandLine"]);
                        let plain = serde_json::from_str::<String>(line);
                        let id = format!("{} {} {i}", path.display(), d["step_index"]);
                        let time = text(&d["created_at"]);
                        self.line(plain.as_deref().unwrap_or(line), time, &id);
                    }
                }
            }),
            "Cursor" => self.cursor(path),
            _ => self.opencode(path),
        }
    }

    fn claude(&self, path: &Path) -> Result<()> {
        let needles = ["\"name\":\"Bash\"", "\"name\":\"PowerShell\""];
        lines(path, &needles, |d| {
            let parts = d["message"]["content"].as_array().into_iter().flatten();
            for part in parts.filter(|part| part["type"] == "tool_use") {
                if matches!(text(&part["name"]), "Bash" | "PowerShell") {
                    let command = text(&part["input"]["command"]);
                    self.line(command, text(&d["timestamp"]), text(&part["id"]));
                }
            }
        })
    }

    fn codex(&self, path: &Path) -> Result<()> {
        // Newer sessions list every command. In older ones only the calls do,
        // unless a script made them.
        let mut listed = false;
        let mut called = Vec::new();
        let needles = [
            "\"CommandExecution\"",
            "\"exec_command\"",
            "\"shell\"",
            "\"shell_command\"",
            "\"local_shell_call\"",
        ];
        let words = |v: &Value| {
            let words = v.as_array().into_iter().flatten().map(text);
            words.map(str::to_owned).collect::<Vec<_>>()
        };
        lines(path, &needles, |d| {
            let (p, time) = (&d["payload"], text(&d["timestamp"]));
            let item = &p["item"];
            if item["type"] == "CommandExecution" {
                listed = true;
                // Not the ones that people typed after a `!`.
                if item["source"] != "user_shell" {
                    let words = words(&item["command"]);
                    self.add(|| shell::program(words), time, text(&item["id"]));
                }
            } else if d["type"] == "response_item" && !listed {
                let input = match text(&p["type"]) {
                    "local_shell_call" => p["action"].clone(),
                    "function_call" => {
                        serde_json::from_str(text(&p["arguments"])).unwrap_or_default()
                    }
                    _ => return,
                };
                let line = input["cmd"].as_str().or(input["command"].as_str());
                let commands = match line {
                    Some(line) => shell::commands(line),
                    None => shell::program(words(&input["command"])),
                };
                called.push((commands, time.to_owned(), text(&p["call_id"]).to_owned()));
            }
        })?;
        if !listed {
            for (commands, time, id) in called {
                self.add(|| commands, &time, &id);
            }
        }
        Ok(())
    }

    fn gemini(&self, path: &Path) -> Result<()> {
        if !path.iter().any(|part| part == "chats") {
            return Ok(());
        }
        for m in &usage::gemini(path)?.1 {
            for call in m["toolCalls"].as_array().into_iter().flatten() {
                if call["name"] == "run_shell_command" {
                    let command = text(&call["args"]["command"]);
                    self.line(command, text(&m["timestamp"]), text(&call["id"]));
                }
            }
        }
        Ok(())
    }

    fn kiro_v2(&self, path: &Path) -> Result<()> {
        let about = super::sessions::json(&path.with_extension("json"));
        let time = super::sessions::seconds(text(&about["updated_at"]));
        lines(path, &["\"ExecuteCmd\""], |d| {
            let results = d["data"]["results"].as_object().into_iter().flatten();
            for (id, result) in results {
                let command = &result["tool"]["kind"]["BuiltIn"]["ExecuteCmd"]["command"];
                let id = format!("{} {id}", about["session_id"]);
                if let Some(command) = command.as_str() {
                    self.line(command, &time, &id);
                }
            }
        })
    }

    /// Cursor's transcripts have no time for what the agent did, so the last
    /// change of the file stands in.
    fn cursor(&self, path: &Path) -> Result<()> {
        let time = super::sessions::changed(path)?;
        let mut count = 0;
        lines(path, &["\"Shell\""], |d| {
            let parts = d["message"]["content"].as_array().into_iter().flatten();
            for part in parts.filter(|part| part["name"] == "Shell") {
                count += 1;
                let id = format!("{} {count}", path.display());
                self.line(text(&part["input"]["command"]), &time, &id);
            }
        })
    }

    fn opencode(&self, path: &Path) -> Result<()> {
        let db = super::open(path)?;
        for (table, tool) in [("part", "$.tool"), ("session_part", "$.name")] {
            // The start of each row names its tool. Results can be megabytes.
            let sql = format!(
                "SELECT json_extract(data,'$.state.input.command'),\
                 strftime('%Y-%m-%dT%H:%M:%SZ',time_created/1000,'unixepoch'),message_id||time_created \
                 FROM {table} WHERE time_created>=unixepoch(?1)*1000 \
                 AND substr(data,1,80) LIKE '%\"bash\"%' AND json_extract(data,'{tool}')='bash'"
            );
            // OpenCode 2 replaced the table. A database has either or both.
            let Ok(mut stmt) = db.prepare(&sql) else {
                continue;
            };
            let mut rows = stmt.query([self.since])?;
            while let Some(r) = rows.next()? {
                let field = |i| r.get::<_, String>(i).unwrap_or_default();
                self.line(&field(0), &field(1), &field(2));
            }
        }
        Ok(())
    }
}
