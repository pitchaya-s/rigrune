use super::*;
use crate::{Library, Request, library::storage::State};
use anyhow::Context;
use std::{fs, path::PathBuf};

struct Home(tempfile::TempDir);
impl Home {
    fn new() -> Result<Self> {
        Ok(Self(tempfile::tempdir()?))
    }
    fn path(&self) -> PathBuf {
        self.0.path().canonicalize().unwrap()
    }
    fn put(&self, path: &str, text: impl AsRef<str>) -> Result<()> {
        let path = self.path().join(path);
        fs::create_dir_all(path.parent().context("No parent")?)?;
        Ok(fs::write(path, text.as_ref())?)
    }
    fn skill(&self, folder: &str, description: &str) -> Result<()> {
        self.put(
            &format!("{folder}/SKILL.md"),
            format!("---\ndescription: {description}\n---\nBody"),
        )
    }
    fn log(&self, path: &str, lines: &[Value]) -> Result<()> {
        let lines = lines.iter().map(Value::to_string).collect::<Vec<_>>();
        self.put(path, lines.join("\n"))
    }
    /// Entries by path under home, as seen `days` from now.
    fn report(&self, days: u64) -> Result<Value> {
        let home = self.path();
        let inv = crate::inventory::scan_state(&home, &State::default());
        let now = SystemTime::now() + Duration::from_secs(days * 86400);
        let mut report = report(&home, &inv, None, now)?;
        let items = report["items"].take();
        let prefix = format!("{}/", home.display());
        report["items"] = items
            .as_object()
            .context("No items")?
            .iter()
            .map(|(id, v)| (id.replace(&prefix, ""), v.clone()))
            .collect::<serde_json::Map<_, _>>()
            .into();
        Ok(report)
    }
}

fn today() -> String {
    format!("{}T10:00:00Z", OffsetDateTime::now_utc().date())
}
fn claude(name: &str, input: Value, id: &str) -> Value {
    json!({"type":"assistant","timestamp":today(),"cwd":"/work","message":{"content":[
        {"type":"tool_use","id":id,"name":name,"input":input}]}})
}

#[test]
fn claude_calls_match_library_items_once() -> Result<()> {
    let h = Home::new()?;
    for name in ["review", "typed", "idle"] {
        h.skill(&format!(".claude/skills/{name}"), "Example")?;
    }
    h.put(
        ".claude/agents/file.md",
        "---\nname: checker\ndescription: Checks\n---\nBody",
    )?;
    h.put(".claude/commands/ship.md", "Ship it")?;
    h.put(
        ".claude.json",
        r#"{"mcpServers":{"my docs":{"command":"a"},"quiet":{"command":"b"}}}"#,
    )?;
    let typed = |name: &str, id: &str| {
        json!({"type":"user","uuid":id,"timestamp":today(),"cwd":"/work","message":{"content":
            format!("<command-message>x</command-message>\n<command-name>/{name}</command-name>")}})
    };
    let calls = [
        claude("Skill", json!({"skill":"review"}), "1"),
        claude("Agent", json!({"subagent_type":"checker"}), "2"),
        claude("mcp__my_docs__find", json!({}), "3"),
        typed("typed", "4"),
        typed("ship", "5"),
        // A plugin's skill is not the user's own skill of the same name.
        claude("Skill", json!({"skill":"plugin:idle"}), "6"),
        // Text that only mentions a command.
        json!({"type":"user","uuid":"7","timestamp":today(),"message":{"content":
            "What does <command-name>/idle</command-name> do?"}}),
    ];
    h.log(".claude/projects/a/one.jsonl", &calls)?;
    // A resumed session repeats what came before it.
    let mut resumed = calls.to_vec();
    resumed.push(claude("Skill", json!({"skill":"review"}), "8"));
    h.log(".claude/projects/a/two.jsonl", &resumed)?;

    let report = h.report(0)?;
    let uses = |id: &str| report["items"][id]["uses"]["Claude Code"].as_u64();
    assert_eq!(uses(".claude/skills/review"), Some(2), "{report:#}");
    assert_eq!(uses(".claude/skills/typed"), Some(1));
    assert_eq!(uses(".claude/skills/idle"), None);
    assert_eq!(uses("native:.claude/agents/file.md"), Some(1));
    assert_eq!(uses("native:.claude/commands/ship.md"), Some(1));
    assert_eq!(uses("mcp:.claude.json#my docs"), Some(1));
    assert_eq!(
        report["items"]["mcp:.claude.json#quiet"]["unused"],
        json!(["Claude Code"])
    );
    // New files have had no chance to be used yet.
    assert!(report["items"][".claude/skills/idle"]["unused"].is_null());
    Ok(())
}

#[test]
fn unused_needs_a_recent_session_from_a_harness_that_records_use() -> Result<()> {
    let h = Home::new()?;
    h.skill(".claude/skills/idle", "Example")?;
    h.skill(".cursor/skills/unknown", "Example")?;
    let unused = |report: &Value, id: &str| report["items"][id]["unused"].clone();
    assert!(unused(&h.report(40)?, ".claude/skills/idle").is_null());
    h.log(".claude/projects/a/one.jsonl", &[json!({"type":"user"})])?;
    // The session has to be recent on the day of the report.
    let log = fs::File::options()
        .append(true)
        .open(h.path().join(".claude/projects/a/one.jsonl"))?;
    log.set_modified(SystemTime::now() + Duration::from_secs(39 * 86400))?;
    let report = h.report(40)?;
    assert_eq!(
        unused(&report, ".claude/skills/idle"),
        json!(["Claude Code"])
    );
    assert!(unused(&report, ".cursor/skills/unknown").is_null());
    Ok(())
}

#[test]
fn skills_that_are_off_or_manual_are_not_unused() -> Result<()> {
    let h = Home::new()?;
    for name in ["on", "manual", "named", "found"] {
        h.skill(&format!(".codex/skills/{name}"), "Example")?;
    }
    h.put(
        ".codex/skills/manual/agents/openai.yaml",
        "policy:\n  allow_implicit_invocation: false\n",
    )?;
    h.put(
        ".codex/config.toml",
        format!(
            "[[skills.config]]\nname = \"named\"\nenabled = false\n\
             [[skills.config]]\nname = \"on\"\nenabled = false\n\
             [[skills.config]]\nname = \"on\"\nenabled = true\n\
             [[skills.config]]\npath = \"{}/.codex/skills/found/SKILL.md\"\nenabled = false\n",
            h.path().display()
        ),
    )?;
    for name in ["on", "off", "typed", "short"] {
        h.skill(&format!(".claude/skills/{name}"), "Example")?;
    }
    h.put(
        ".claude/settings.json",
        r#"{"skillOverrides":{"off":"off","typed":"user-invocable-only","short":"name-only"}}"#,
    )?;
    for log in [
        ".codex/sessions/2026/01/01/rollout-a.jsonl",
        ".claude/projects/a/one.jsonl",
    ] {
        h.log(log, &[json!({"type":"user"})])?;
        let file = fs::File::options().append(true).open(h.path().join(log))?;
        file.set_modified(SystemTime::now() + Duration::from_secs(39 * 86400))?;
    }
    let report = h.report(40)?;
    let unused = report["items"].as_object().context("No items")?.iter();
    let unused = unused.filter(|(_, v)| !v["unused"].is_null());
    let ids = unused.map(|(id, _)| id.as_str()).collect::<Vec<_>>();
    assert_eq!(
        ids,
        [
            ".claude/skills/on",
            ".claude/skills/short",
            ".codex/skills/on"
        ],
        "{report:#}"
    );
    assert_eq!(
        report["items"][".claude/skills/short"]["tokens"]["Claude Code"],
        2
    );
    assert!(report["items"][".codex/skills/found"]["tokens"]["Codex"].is_null());
    Ok(())
}

#[test]
fn codex_reads_count_once_a_day_and_edits_do_not() -> Result<()> {
    let h = Home::new()?;
    for name in ["read", "named", "edited"] {
        h.skill(&format!(".codex/skills/{name}"), "Example")?;
    }
    h.put(
        ".codex/config.toml",
        "[mcp_servers.docs]\ncommand=\"a\"\n[mcp_servers.old]\ncommand=\"b\"",
    )?;
    let item = |p: Value| json!({"type":"response_item","timestamp":today(),"payload":p});
    h.log(
        ".codex/sessions/2026/01/01/rollout-a.jsonl",
        &[
            json!({"type":"session_meta","timestamp":today(),"payload":{"cwd":"/work"}}),
            // The catalog names every skill and is not a use.
            item(json!({"type":"message","role":"developer","content":[{"text":"- edited: ~/.codex/skills/edited/SKILL.md"}]})),
            item(json!({"type":"function_call","name":"exec_command","call_id":"1","arguments":"{\"cmd\":\"sed -n 1,80p ~/.codex/skills/read/SKILL.md\"}"})),
            item(json!({"type":"custom_tool_call","name":"exec","call_id":"2","input":"await tools.exec_command({cmd:\"cat ~/.codex/skills/read/SKILL.md\"}); await tools.mcp__docs__find({})"})),
            item(json!({"type":"message","role":"user","content":[{"text":"<skill>\n<name>named</name>\n<path>x</path>\n</skill>"}]})),
            item(json!({"type":"custom_tool_call","name":"exec","call_id":"3","input":"*** Begin Patch\n*** Update File: /h/.codex/skills/edited/SKILL.md"})),
            item(json!({"type":"function_call","namespace":"mcp__docs","name":"find","call_id":"4","arguments":"{}"})),
        ],
    )?;
    let report = h.report(0)?;
    let uses = |id: &str| report["items"][id]["uses"]["Codex"].as_u64();
    assert_eq!(uses(".codex/skills/read"), Some(1), "{report:#}");
    assert_eq!(uses(".codex/skills/named"), Some(1));
    assert_eq!(uses(".codex/skills/edited"), None);
    assert_eq!(uses("mcp:.codex/config.toml#docs"), Some(2));
    assert_eq!(
        report["items"]["mcp:.codex/config.toml#old"]["unused"],
        json!(["Codex"])
    );
    Ok(())
}

#[test]
fn codex_skills_and_servers_count_when_no_command_names_them() -> Result<()> {
    let h = Home::new()?;
    for name in ["early", "braces", "json", "listed", "web"] {
        h.skill(&format!(".codex/skills/{name}"), "Example")?;
    }
    h.put(
        ".codex/config.toml",
        "[mcp_servers.my-docs]\ncommand=\"a\"\n[mcp_servers.old]\ncommand=\"b\"",
    )?;
    let yesterday = today().replace(
        &today()[..10],
        &(OffsetDateTime::now_utc().date() - time::Duration::DAY).to_string(),
    );
    let at = |time: &str, p: Value| json!({"type":"response_item","timestamp":time,"payload":p});
    let ran = |time: &str, input: &str| {
        at(
            time,
            json!({"type":"custom_tool_call","name":"exec","call_id":input,"input":input}),
        )
    };
    let printed = |text: String| {
        at(
            &today(),
            json!({"type":"custom_tool_call_output","output":[{"type":"input_text","text":text}]}),
        )
    };
    let top = |name: &str| format!("---\nname: {name}\ndescription: Example\n---\nBody\n");
    let called = |id: &str| {
        json!({"type":"event_msg","timestamp":today(),"payload":{"type":"item_completed",
            "item":{"type":"McpToolCall","id":id,"server":"my-docs","tool":"find"}}})
    };
    let many = (0..8).map(|n| top(&format!("other{n}")));
    h.log(
        ".codex/sessions/2026/01/01/rollout-a.jsonl",
        &[
            // One session can last for days.
            ran(&yesterday, "cat ~/.codex/skills/early/SKILL.md"),
            ran(&today(), "sed -n 1,80p ~/.codex/skills/early/SKILL.md"),
            printed(format!("Output:\n\n{}", top("braces"))),
            printed(json!({"output": top("json")}).to_string()),
            printed(many.chain([top("listed")]).collect()),
            ran(&today(), "curl https://example.com/skills/web/SKILL.md"),
            // A loop in one script, and what it did.
            ran(
                &today(),
                "for (const q of all) await tools.mcp__my_docs__find({q})",
            ),
            called("1"),
            called("2"),
        ],
    )?;
    h.log(
        ".codex/sessions/2026/01/01/rollout-b.jsonl",
        &[ran(&today(), "await tools.mcp__old__find({})")],
    )?;
    let report = h.report(0)?;
    let uses = |id: &str| report["items"][id]["uses"]["Codex"].as_u64();
    assert_eq!(uses(".codex/skills/early"), Some(2), "{report:#}");
    assert_eq!(report["items"][".codex/skills/early"]["last"], today());
    assert_eq!(uses(".codex/skills/braces"), Some(1));
    assert_eq!(uses(".codex/skills/json"), Some(1));
    assert_eq!(uses(".codex/skills/listed"), None);
    assert_eq!(uses(".codex/skills/web"), None);
    assert_eq!(uses("mcp:.codex/config.toml#my-docs"), Some(2));
    assert_eq!(uses("mcp:.codex/config.toml#old"), Some(1));
    Ok(())
}

#[test]
fn opencode_databases_of_both_versions_record_calls() -> Result<()> {
    let h = Home::new()?;
    for name in ["old", "new"] {
        h.skill(&format!(".config/opencode/skills/{name}"), "Example")?;
    }
    h.put(
        ".config/opencode/opencode.json",
        r#"{"mcp":{"my-docs":{"type":"local","command":["a"]}}}"#,
    )?;
    h.put(".local/share/opencode/opencode.db", "")?;
    let db = rusqlite::Connection::open(h.path().join(".local/share/opencode/opencode.db"))?;
    db.execute_batch(r#"CREATE TABLE session(id,directory); INSERT INTO session VALUES('a','/work');
        CREATE TABLE part(message_id,session_id,time_created,data);
        INSERT INTO part VALUES
          ('1','a',unixepoch()*1000,'{"type":"tool","tool":"skill","state":{"input":{"name":"old"}}}'),
          ('2','a',unixepoch()*1000,'{"type":"tool","tool":"my-docs_find","state":{"input":{}}}'),
          ('3','a',unixepoch()*1000,'{"type":"text","text":"\"tool\":\"skill\""}'),
          ('4','a',(unixepoch()-90*86400)*1000,'{"type":"tool","tool":"skill","state":{"input":{"name":"new"}}}');"#)?;
    let uses = |report: &Value, id: &str| report["items"][id]["uses"]["OpenCode"].as_u64();
    let report = h.report(0)?;
    assert_eq!(
        uses(&report, ".config/opencode/skills/old"),
        Some(1),
        "{report:#}"
    );
    assert_eq!(uses(&report, ".config/opencode/skills/new"), None);
    assert_eq!(
        uses(&report, "mcp:.config/opencode/opencode.json#my-docs"),
        Some(1)
    );
    db.execute_batch(r#"CREATE TABLE session_v2(id,directory); INSERT INTO session_v2 VALUES('b','/work');
        CREATE TABLE session_part(message_id,session_id,time_created,data);
        INSERT INTO session_part VALUES
          ('5','b',unixepoch()*1000,'{"type":"tool","id":"c","name":"skill","state":{"status":"completed","input":{"id":"new"}}}');"#)?;
    assert_eq!(uses(&h.report(0)?, ".config/opencode/skills/new"), Some(1));
    Ok(())
}

#[test]
fn a_session_starts_with_listings_and_whole_instructions() -> Result<()> {
    let h = Home::new()?;
    // 5 + 35 characters is 10 tokens, whatever the body holds.
    let long = "x".repeat(35);
    h.skill(".claude/skills/short", &long)?;
    h.skill(".claude/skills/huge1", &"y".repeat(5000))?;
    h.put(
        ".claude/skills/typed/SKILL.md",
        format!("---\ndescription: {long}\ndisable-model-invocation: true\n---\n"),
    )?;
    h.put(
        ".claude/skills/folded/SKILL.md",
        "---\ndescription: >\n  One two\n  three\n---\n",
    )?;
    h.put(".claude/CLAUDE.md", "@more.md\n")?;
    h.put(".claude/more.md", "z".repeat(400))?;
    h.put(".claude/rules/always.md", "r".repeat(40))?;
    h.put(".claude/rules/some.md", "---\npaths: ['src/**']\n---\nRule")?;
    let report = h.report(0)?;
    let tokens = |id: &str| report["items"][id]["tokens"]["Claude Code"].as_u64();
    assert_eq!(tokens(".claude/skills/short"), Some(10), "{report:#}");
    assert_eq!(tokens(".claude/skills/huge1"), Some(386));
    assert_eq!(tokens(".claude/skills/typed"), None);
    assert_eq!(tokens("native:.claude/CLAUDE.md"), Some(103));
    assert_eq!(tokens("native:.claude/rules/always.md"), Some(10));
    assert_eq!(tokens("native:.claude/rules/some.md"), None);
    let lib = Library {
        home: h.path(),
        root: h.path().join("state"),
    };
    let scan = lib.execute(Request::Scan)?;
    let folded = scan["inventory"]["items"]
        .as_array()
        .context("No items")?
        .iter()
        .find(|i| i["name"] == "folded")
        .context("Missing skill")?;
    assert_eq!(folded["description"], "One two three");
    Ok(())
}
