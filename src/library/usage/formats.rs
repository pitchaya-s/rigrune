use super::*;
use anyhow::Context;

fn date(value: &Value) -> String {
    let s = text(value);
    if s.as_bytes().get(4) == Some(&b'-') {
        return s.to_owned();
    }
    let Some(v) = value.as_i64().or_else(|| s.parse().ok()) else {
        return String::new();
    };
    OffsetDateTime::from_unix_timestamp(if v > 10_000_000_000 { v / 1000 } else { v })
        .map(|x| x.date().to_string())
        .unwrap_or_default()
}

fn counts(input: u64, output: u64, cached: u64, reasoning: u64, cost: &Value) -> Tokens {
    Tokens {
        input,
        output,
        cached: cached.min(input),
        reasoning: reasoning.min(output),
        cost: cost.as_f64().filter(|x| *x >= 0.).unwrap_or_default(),
        ..Default::default()
    }
}
fn standard(u: &Value) -> Tokens {
    counts(
        n(&u["inputTokens"]),
        n(&u["outputTokens"]),
        n(&u["cacheReadTokens"]),
        n(&u["reasoningTokens"]),
        &u["cost"],
    )
}
fn kiro(u: &Value) -> Tokens {
    let u = u.get("token_usage").unwrap_or(u);
    let cached = n(&u["cache_read_input_tokens"]);
    let written = n(&u["cache_write_input_tokens"]);
    Tokens {
        written,
        ..counts(
            n(&u["input_tokens"]) + cached + written,
            n(&u["output_tokens"]),
            cached,
            n(&u["reasoning_tokens"]),
            &Value::Null,
        )
    }
}

/// A Gemini CLI chat's session ID and messages. Older versions wrote one JSON
/// document. Current ones append a line per change and write a message again
/// when its tools or tokens change, so the last copy of each counts. Messages
/// the user rewound were still paid for and stay in.
pub(in crate::library) fn gemini(path: &Path) -> Result<(String, Vec<Value>)> {
    let file = BufReader::new(fs::File::open(path)?);
    if path.extension().is_some_and(|e| e == "json") {
        let mut d: Value = serde_json::from_reader(file)?;
        let messages = match d["messages"].take() {
            Value::Array(list) => list,
            _ => vec![],
        };
        return Ok((text(&d["sessionId"]).to_owned(), messages));
    }
    let mut session = None;
    let mut messages = BTreeMap::new();
    for line in file.lines() {
        // A session in use can end in the middle of a line.
        let Ok(mut v) = serde_json::from_str::<Value>(&line?) else {
            continue;
        };
        let mut add = |m: Value| {
            if let Some(id) = m["id"].as_str() {
                messages.insert(id.to_owned(), m);
            }
        };
        if let Some(id) = v["sessionId"].as_str() {
            session = Some(id.to_owned());
        }
        for list in ["/messages", "/$set/messages"] {
            if let Some(Value::Array(list)) = v.pointer_mut(list).map(Value::take) {
                list.into_iter().for_each(&mut add);
            }
        }
        add(v);
    }
    let session = session.context("Not a Gemini CLI chat")?;
    Ok((session, messages.into_values().collect()))
}

/// The folder a Gemini CLI chat ran in. Older versions kept only a name or a
/// hash of it, which is all this returns for them.
pub(in crate::library) fn gemini_folder(chat: &Path) -> String {
    let Some(project) = chat
        .ancestors()
        .find(|path| path.ends_with("chats"))
        .and_then(Path::parent)
    else {
        return String::new();
    };
    match crate::inventory::read_text(&project.join(".project_root")) {
        Ok(folder) => folder.trim().to_owned(),
        Err(_) => project
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
    }
}

pub(super) fn accepts(tool: &str, path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    match tool {
        "Grok" => name == "unified.jsonl",
        "Antigravity" => {
            name == "transcript.jsonl"
                && path
                    .parent()
                    .is_some_and(|p| p.ends_with(".system_generated/logs"))
        }
        "GitHub Copilot" => name == "events.jsonl",
        "Cursor" => name == "usage.json",
        "Kiro" => {
            name == "messages.jsonl"
                || path.parent().is_some_and(|p| p.ends_with("cli")) && name.ends_with(".jsonl")
        }
        _ => name.ends_with(".jsonl"),
    }
}

impl Report {
    pub(super) fn events(&mut self, path: &Path, tool: &str) -> Result<()> {
        let folder = path.parent().unwrap_or(path);
        let session = match tool {
            "Antigravity" => folder.ancestors().nth(2).unwrap_or(folder).file_name(),
            "GitHub Copilot" | "Kiro" => folder.file_name(),
            _ => path.file_stem(),
        }
        .unwrap_or_default()
        .to_string_lossy();
        if path.extension().is_some_and(|v| v == "json") {
            // Only Cursor's exported usage file is JSON.
            let d: Value = serde_json::from_reader(BufReader::new(fs::File::open(path)?))?;
            for m in d["usageEventsDisplay"].as_array().into_iter().flatten() {
                let u = &m["tokenUsage"];
                let mut t = standard(u);
                t.cached = n(&u["cacheReadTokens"]);
                t.written = n(&u["cacheWriteTokens"]);
                t.input += t.cached + t.written;
                self.add(
                    tool,
                    &date(&m["timestamp"]),
                    "",
                    text(&m["conversationId"]),
                    text(&m["model"]),
                    t,
                )
            }
            return Ok(());
        }
        let mut cwd = String::new();
        let mut shutdown = BTreeMap::new();
        let mut granular = false;
        for line in BufReader::new(fs::File::open(path)?).lines() {
            let Ok(v) = serde_json::from_str::<Value>(&line?) else {
                continue;
            };
            let kind = text(&v["type"]);
            let time = date(&v["timestamp"]);
            let data = &v["data"];
            match tool {
                "GitHub Copilot" => match kind {
                    "session.start" => cwd = text(&data["context"]["cwd"]).to_owned(),
                    "session.usage_record" => {
                        granular = true;
                        let u = &data["usage"];
                        let mut t = standard(u);
                        // Copilot's cost field is in premium requests, not dollars.
                        t.cost = 0.;
                        self.add(tool, &time, &cwd, &session, text(&u["model"]), t);
                    }
                    "session.shutdown" => {
                        for (model, m) in data["modelMetrics"].as_object().into_iter().flatten() {
                            let mut t = standard(&m["usage"]);
                            t.cost = 0.;
                            shutdown.insert(model.clone(), (time.clone(), t));
                        }
                    }
                    _ => (),
                },
                "Antigravity" => {
                    let cached = n(&v["cache_read_tokens"]);
                    self.add(
                        tool,
                        &date(&v["created_at"]),
                        "",
                        &session,
                        text(&v["model"]),
                        counts(
                            n(&v["input_tokens"]) + cached,
                            n(&v["output_tokens"]),
                            cached,
                            n(&v["reasoning_tokens"]),
                            &Value::Null,
                        ),
                    )
                }
                "Grok" if v["msg"] == "shell.turn.inference_done" => {
                    let u = &v["ctx"];
                    self.add(
                        tool,
                        &date(&v["ts"]),
                        "",
                        text(&v["sid"]),
                        text(&u["model"]),
                        counts(
                            n(&u["prompt_tokens"]),
                            n(&u["completion_tokens"]),
                            n(&u["cached_prompt_tokens"]),
                            n(&u["reasoning_tokens"]),
                            &Value::Null,
                        ),
                    )
                }
                "Kiro" => {
                    let u = v.get("request_metadata").unwrap_or(&v);
                    self.add(
                        tool,
                        &date(
                            u.get("request_start_timestamp_ms")
                                .unwrap_or(&v["timestamp"]),
                        ),
                        "",
                        &session,
                        text(&u["model_id"]),
                        kiro(u),
                    )
                }
                _ => (),
            }
        }
        if !granular {
            for (model, (time, t)) in shutdown {
                self.add(tool, &time, &cwd, &session, &model, t)
            }
        }
        Ok(())
    }
    pub(super) fn database(&mut self, path: &Path, tool: &str) -> Result<()> {
        use rusqlite::{Connection, OpenFlags};
        let db = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        // Kiro is the only harness whose usage is read this way.
        let mut stmt=db.prepare("SELECT c.conversation_id, json_extract(h.value,'$.request_metadata') FROM conversations_v2 c,json_each(c.value,'$.history') h WHERE json_type(h.value,'$.request_metadata')='object'")?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            let u: Value = serde_json::from_str(&r.get::<_, String>(1)?)?;
            self.add(
                tool,
                &date(&u["request_start_timestamp_ms"]),
                "",
                &r.get::<_, String>(0)?,
                text(&u["model_id"]),
                kiro(&u),
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinct_session_formats_keep_only_counters_and_metadata() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut r = Report::default();
        for (name, file, v) in [
            (
                "Grok",
                "logs/unified.jsonl",
                json!({"msg":"shell.turn.inference_done","ts":"2026-01-04","sid":"s","ctx":{"prompt_tokens":10,"cached_prompt_tokens":2,"completion_tokens":3}}),
            ),
            (
                "Antigravity",
                "brain/s/.system_generated/logs/transcript.jsonl",
                json!({"created_at":"2026-01-04","input_tokens":8,"cache_read_tokens":2,"output_tokens":3}),
            ),
            (
                "Kiro",
                "cli/c.jsonl",
                json!({"timestamp":"2026-01-04","request_metadata":{"token_usage":{"input_tokens":8,"cache_read_input_tokens":2,"output_tokens":3}}}),
            ),
            (
                "GitHub Copilot",
                "session/events.jsonl",
                json!({"timestamp":"2026-01-04","type":"session.usage_record","data":{"usage":{"inputTokens":10,"cacheReadTokens":2,"outputTokens":3,"cost":1}}}),
            ),
            (
                "Cursor",
                "cursor/usage.json",
                json!({"usageEventsDisplay":[{"timestamp":"1767484800000","tokenUsage":{"inputTokens":8,"cacheReadTokens":2,"outputTokens":3}}]}),
            ),
        ] {
            let path = tmp.path().join(file);
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(&path, v.to_string())?;
            r.walk(path.parent().unwrap(), name, 1);
        }
        assert_eq!(r.rows.len(), 5);
        for (key, t) in r.rows {
            assert_eq!(key.0, "2026-01-04");
            assert_eq!(
                (t.input, t.output, t.cached, t.cost),
                (10, 3, 2, 0.),
                "{}",
                key.1
            );
        }
        assert!(!accepts(
            "Antigravity",
            Path::new("brain/s/.system_generated/logs/transcript_full.jsonl")
        ));
        Ok(())
    }
    #[test]
    fn local_session_databases() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("sessions.db");
        rusqlite::Connection::open(&file)?.execute_batch(r#"
    CREATE TABLE conversations_v2(conversation_id,value);
    INSERT INTO conversations_v2 VALUES('s','{"history":[{"request_metadata":{"request_start_timestamp_ms":1767484800000,"input_tokens":12,"output_tokens":3}}]}');"#)?;
        let mut r = Report::default();
        r.database(&file, "Kiro")?;
        assert_eq!(r.rows.len(), 1);
        for t in r.rows.values() {
            assert_eq!((t.input, t.output), (12, 3))
        }
        Ok(())
    }
}
