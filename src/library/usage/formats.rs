use super::*;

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
fn pi(u: &Value) -> Tokens {
    let cached = n(&u["cacheRead"]);
    counts(
        n(&u["input"]) + cached + n(&u["cacheWrite"]),
        n(&u["output"]),
        cached,
        n(&u["reasoning"]),
        &u["cost"]["total"],
    )
}
fn kiro(u: &Value) -> Tokens {
    let u = u.get("token_usage").unwrap_or(u);
    let cached = n(&u["cache_read_input_tokens"]);
    counts(
        n(&u["input_tokens"]) + cached + n(&u["cache_write_input_tokens"]),
        n(&u["output_tokens"]),
        cached,
        n(&u["reasoning_tokens"]),
        &Value::Null,
    )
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
        "Cline" => name.ends_with(".messages.json") || name == "ui_messages.json",
        "Amp" => name.ends_with(".json"),
        "Cursor" => name == "usage.json",
        "OpenClaw" => {
            name.ends_with(".jsonl") && path.parent().is_some_and(|p| p.ends_with("sessions"))
        }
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
            "GitHub Copilot" | "Cline" | "Kiro" => folder.file_name(),
            _ => path.file_stem(),
        }
        .unwrap_or_default()
        .to_string_lossy();
        if path.extension().is_some_and(|v| v == "json") {
            let d: Value = serde_json::from_reader(BufReader::new(fs::File::open(path)?))?;
            let records = match tool {
                "Amp" => d["usageLedger"].get("events").unwrap_or(&d["messages"]),
                "Cursor" => &d["usageEventsDisplay"],
                _ => d.get("messages").unwrap_or(&d),
            };
            for m in records.as_array().into_iter().flatten() {
                match tool {
                    "Amp" => {
                        let u = m.get("tokens").unwrap_or(&m["usage"]);
                        let cached = n(&u["cacheReadInputTokens"]);
                        let t = counts(
                            n(&u["input"])
                                + n(&u["inputTokens"])
                                + cached
                                + n(&u["cacheCreationInputTokens"]),
                            n(&u["output"]) + n(&u["outputTokens"]),
                            cached,
                            0,
                            &Value::Null,
                        );
                        self.add(
                            tool,
                            &date(
                                m.get("timestamp")
                                    .or_else(|| u.get("timestamp"))
                                    .unwrap_or(&d["created"]),
                            ),
                            "",
                            &session,
                            text(m.get("model").unwrap_or(&u["model"])),
                            t,
                        )
                    }
                    "Cursor" => {
                        let u = &m["tokenUsage"];
                        let mut t = standard(u);
                        t.input += n(&u["cacheReadTokens"]) + n(&u["cacheWriteTokens"]);
                        t.cached = n(&u["cacheReadTokens"]);
                        self.add(
                            tool,
                            &date(&m["timestamp"]),
                            "",
                            text(&m["conversationId"]),
                            text(&m["model"]),
                            t,
                        )
                    }
                    _ if m["role"] == "assistant" => self.add(
                        tool,
                        &date(&m["ts"]),
                        "",
                        &session,
                        text(&m["modelInfo"]["id"]),
                        standard(&m["metrics"]),
                    ),
                    _ if m["say"] == "api_req_started" => {
                        if let Ok(u) = serde_json::from_str::<Value>(text(&m["text"])) {
                            let cached = n(&u["cacheReads"]);
                            self.add(
                                tool,
                                &date(&m["ts"]),
                                "",
                                &session,
                                text(&u["model"]),
                                counts(
                                    n(&u["tokensIn"]) + cached + n(&u["cacheWrites"]),
                                    n(&u["tokensOut"]),
                                    cached,
                                    0,
                                    &u["cost"],
                                ),
                            )
                        }
                    }
                    _ => (),
                }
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
                "Pi" | "OpenClaw" => {
                    if kind == "session" {
                        cwd = text(&v["cwd"]).to_owned()
                    }
                    let m = &v["message"];
                    if kind == "message" && m["role"] == "assistant" {
                        self.add(
                            tool,
                            &time,
                            &cwd,
                            &session,
                            text(&m["model"]),
                            pi(&m["usage"]),
                        )
                    }
                }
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
        if tool == "Kiro" {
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
            return Ok(());
        }
        let sql = if tool == "Goose" {
            "SELECT id, coalesce(date(created_at,'auto'),date(created_at/1000,'unixepoch')), '', json_extract(model_config_json,'$.model_name'), max(coalesce(accumulated_input_tokens,0),coalesce(input_tokens,0)), max(coalesce(accumulated_output_tokens,0),coalesce(output_tokens,0)),0,0,0,0 FROM sessions"
        } else {
            "SELECT id,date(started_at,'unixepoch'),cwd,model,input_tokens,output_tokens,cache_read_tokens,cache_write_tokens,reasoning_tokens,actual_cost_usd FROM sessions WHERE started_at>=unixepoch(?1)"
        };
        let mut stmt = db.prepare(sql)?;
        let mut rows = if tool == "Goose" {
            stmt.query([])?
        } else {
            stmt.query([&self.since])?
        };
        while let Some(r) = rows.next()? {
            let string = |i: usize| r.get::<_, String>(i).unwrap_or_default();
            let number = |i: usize| r.get::<_, i64>(i).unwrap_or_default().max(0) as u64;
            self.add(
                tool,
                &string(1),
                &string(2),
                &string(0),
                &string(3),
                counts(
                    number(4) + number(6) + number(7),
                    number(5),
                    number(6),
                    number(8),
                    &json!(r.get::<_, f64>(9).ok()),
                ),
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
        let pi = json!({"type":"message","timestamp":"2026-01-04","message":{"role":"assistant","usage":{"input":8,"cacheRead":2,"output":3},"content":"private text"}});
        for (name, file, v) in [
            ("Pi", "pi/a.jsonl", pi.clone()),
            ("OpenClaw", "agents/main/sessions/b.jsonl", pi),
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
                "Amp",
                "amp/a.json",
                json!({"usageLedger":{"events":[{"timestamp":"2026-01-04","tokens":{"input":8,"cacheReadInputTokens":2,"output":3}}]}}),
            ),
            (
                "Cursor",
                "cursor/usage.json",
                json!({"usageEventsDisplay":[{"timestamp":"1767484800000","tokenUsage":{"inputTokens":8,"cacheReadTokens":2,"outputTokens":3}}]}),
            ),
            (
                "Cline",
                "cline/a.messages.json",
                json!({"messages":[{"role":"assistant","ts":1767484800000i64,"metrics":{"inputTokens":10,"cacheReadTokens":2,"outputTokens":3}}]}),
            ),
        ] {
            let path = tmp.path().join(file);
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(&path, v.to_string())?;
            r.walk(path.parent().unwrap(), name, 1);
        }
        assert_eq!(r.rows.len(), 9);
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
    CREATE TABLE sessions(id,created_at,model_config_json,accumulated_input_tokens,accumulated_output_tokens,input_tokens,output_tokens,started_at,cwd,model,cache_read_tokens,cache_write_tokens,reasoning_tokens,actual_cost_usd);
    INSERT INTO sessions VALUES('s','2026-01-04','{"model_name":"m"}',12,3,10,3,1767484800,'','m',2,0,0,0);
    CREATE TABLE conversations_v2(conversation_id,value);
    INSERT INTO conversations_v2 VALUES('s','{"history":[{"request_metadata":{"request_start_timestamp_ms":1767484800000,"input_tokens":12,"output_tokens":3}}]}');"#)?;
        let mut r = Report {
            since: "2026-01-01".into(),
            ..Default::default()
        };
        for tool in ["Goose", "Hermes", "Kiro"] {
            r.database(&file, tool)?
        }
        assert_eq!(r.rows.len(), 3);
        for t in r.rows.values() {
            assert_eq!((t.input, t.output), (12, 3))
        }
        Ok(())
    }
}
