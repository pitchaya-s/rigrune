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
        let mut report = report(&home, &Catalog::default(), &inv, None, now)?;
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
    // A whole session as an agent. That line has no time of its own.
    h.log(
        ".claude/projects/a/three.jsonl",
        &[
            json!({"type":"agent-setting","agentSetting":"checker","sessionId":"s"}),
            json!({"type":"user","uuid":"9","sessionId":"s","timestamp":today(),"cwd":"/work","message":{"content":"Hi"}}),
        ],
    )?;

    let report = h.report(0)?;
    let uses = |id: &str| report["items"][id]["uses"]["Claude Code"].as_u64();
    assert_eq!(uses(".claude/skills/review"), Some(2), "{report:#}");
    assert_eq!(uses(".claude/skills/typed"), Some(1));
    assert_eq!(uses(".claude/skills/idle"), None);
    assert_eq!(uses("native:.claude/agents/file.md"), Some(2));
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
        ".codex/agents/lead.toml",
        "name = \"lead\"\ndescription = \"Leads\"\ndeveloper_instructions = \"Lead\"",
    )?;
    h.log(
        ".codex/sessions/2026/01/01/rollout-sub.jsonl",
        &[json!({"type":"session_meta","timestamp":today(),"payload":{"id":"b","cwd":"/work","agent_role":"lead"}})],
    )?;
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
    assert_eq!(uses("native:.codex/agents/lead.toml"), Some(1));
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
    h.put(
        ".config/opencode/agents/lead.md",
        "---\ndescription: Leads\n---\nLead",
    )?;
    h.skill(".config/opencode/skills/typed", "Example")?;
    db.execute_batch(r#"CREATE TABLE session(id,directory,parent_id); INSERT INTO session VALUES('a','/work',NULL);
        CREATE TABLE message(id,session_id,time_created,data);
        INSERT INTO message VALUES('1','a',unixepoch()*1000,'{"role":"user","agent":"lead"}'),
          ('5','a',unixepoch()*1000,'{"role":"user","agent":"lead"}');
        CREATE TABLE part(id INTEGER PRIMARY KEY,message_id,session_id,time_created,data);
        INSERT INTO part(message_id,session_id,time_created,data) VALUES
          ('1','a',unixepoch()*1000,'{"type":"tool","tool":"skill","state":{"input":{"name":"old"}}}'),
          ('2','a',unixepoch()*1000,'{"type":"tool","tool":"my-docs_find","state":{"input":{}}}'),
          ('3','a',unixepoch()*1000,'{"type":"text","text":"\"tool\":\"skill\""}'),
          ('5','a',unixepoch()*1000,'{"type":"text","text":"Body\n\nBase directory for this skill: /h/.config/opencode/skills/typed\nRelative paths"}'),
          ('4','a',(unixepoch()-90*86400)*1000,'{"type":"tool","tool":"skill","state":{"input":{"name":"new"}}}');"#)?;
    let uses = |report: &Value, id: &str| report["items"][id]["uses"]["OpenCode"].as_u64();
    let report = h.report(0)?;
    assert_eq!(
        uses(&report, ".config/opencode/skills/old"),
        Some(1),
        "{report:#}"
    );
    assert_eq!(uses(&report, ".config/opencode/skills/new"), None);
    assert_eq!(uses(&report, ".config/opencode/skills/typed"), Some(1));
    assert_eq!(
        uses(&report, "native:.config/opencode/agents/lead.md"),
        Some(1)
    );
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

/// Each log has the shape that the harness writes, cut down to what counts.
#[test]
fn every_other_harness_records_skills_agents_and_servers() -> Result<()> {
    let h = Home::new()?;
    for (folder, agent, config) in [
        (
            ".copilot",
            "agents/lead.agent.md",
            ".copilot/mcp-config.json",
        ),
        (".grok", "agents/lead.md", ".grok/config.toml"),
        (".kiro", "agents/lead.json", ".kiro/settings/mcp.json"),
        (
            ".gemini/config",
            "agents/lead.md",
            ".gemini/config/mcp_config.json",
        ),
        (".gemini", "agents/lead.md", ".gemini/settings.json"),
        (".cursor", "agents/lead.md", ".cursor/mcp.json"),
    ] {
        for name in ["read", "typed", "idle"] {
            h.skill(&format!("{folder}/skills/{name}"), "Example")?;
        }
        h.put(
            &format!("{folder}/{agent}"),
            if agent.ends_with("json") {
                r#"{"name":"lead","description":"Leads"}"#
            } else {
                "---\nname: lead\ndescription: Leads\n---\nLead"
            },
        )?;
        h.put(
            config,
            if config.ends_with("toml") {
                "[mcp_servers.my-docs]\ncommand=\"a\""
            } else {
                r#"{"mcpServers":{"my-docs":{"command":"a"}}}"#
            },
        )?;
    }
    let home = h.path();
    let at = |folder: &str| format!("{}/{folder}/SKILL.md", home.display());
    let now = today();

    let event = |kind: &str, id: &str, data: Value| json!({"type":kind,"id":id,"timestamp":now,"data":data});
    let copilot = [
        event("session.start", "1", json!({"context":{"cwd":"/work"}})),
        event("user.message", "2", json!({"content":"Hi"})),
        event(
            "skill.invoked",
            "3",
            json!({"name":"read","trigger":"agent-invoked"}),
        ),
        event(
            "skill.invoked",
            "4",
            json!({"name":"typed","trigger":"user-invoked"}),
        ),
        event("subagent.started", "5", json!({"agentName":"lead"})),
        event("subagent.selected", "6", json!({"agentName":"lead"})),
        event(
            "tool.execution_start",
            "7",
            json!({"toolName":"my-docs-find","mcpServerName":"my-docs"}),
        ),
    ];
    h.log(".copilot/session-state/s/events.jsonl", &copilot)?;
    // A copy of the session repeats its events.
    h.log(".copilot/session-state/copy/events.jsonl", &copilot)?;

    let ten = OffsetDateTime::now_utc()
        .replace_time(time::Time::from_hms(10, 0, 0)?)
        .unix_timestamp();
    let update = |update: Value| json!({"timestamp":ten,"params":{"update":update}});
    let tool = |name: &str, input: Value| {
        update(json!({"sessionUpdate":"tool_call","title":name,"rawInput":input}))
    };
    let said = |message: &str| {
        update(json!({"sessionUpdate":"user_message_chunk","content":{"text":message}}))
    };
    let session = ".grok/sessions/%2Fwork/s";
    h.put(
        &format!("{session}/summary.json"),
        json!({"info":{"cwd":"/work"},"agent_name":"lead","updated_at":now}).to_string(),
    )?;
    h.log(
        &format!("{session}/updates.jsonl"),
        &[
            said("/typed now"),
            said("/home/ana/idle is a path"),
            tool("read_file", json!({"target_file":at(".grok/skills/read")})),
            tool(
                "read_file",
                json!({"target_file":at(".grok/skills/read"),"offset":80}),
            ),
            tool(
                "search_replace",
                json!({"file_path":at(".grok/skills/idle")}),
            ),
        ],
    )?;
    h.log(
        &format!("{session}/events.jsonl"),
        &[json!({"ts":now,"type":"mcp_tool_call_started","server_name":"my-docs"})],
    )?;

    let entry = |id: &str, payload: Value| json!({"id":id,"timestamp":now,"payload":payload});
    h.put(
        ".kiro/sessions/a/s/session.json",
        r#"{"workspacePaths":["/work"]}"#,
    )?;
    h.log(
        ".kiro/sessions/a/s/messages.jsonl",
        &[
            entry("1", json!({"type":"user","content":"/typed"})),
            entry("2", json!({"type":"tool_call","toolName":"load_resource","args":{"id":"skill::read"}})),
            entry("3", json!({"type":"tool_call","toolName":"load_resource","args":{"id":"tool::my-docs::find"}})),
            entry("4", json!({"type":"tool_result","_meta":{"kiro":{"serverName":"my-docs"}}})),
            entry("5", json!({"type":"sub_agent_start","subAgentName":"lead"})),
        ],
    )?;
    let results = |id: &str, kind: Value| json!({"kind":"ToolResults","data":{"results":{id:{"tool":{"kind":kind}}}}});
    h.put(
        ".kiro/sessions/cli/old.json",
        json!({"session_id":"old","cwd":"/work","updated_at":now}).to_string(),
    )?;
    h.log(
        ".kiro/sessions/cli/old.jsonl",
        &[
            results(
                "1",
                json!({"BuiltIn":{"FileRead":{"operations":[{"path":at(".kiro/skills/typed")}]}}}),
            ),
            results("2", json!({"Mcp":{"serverName":"my-docs"}})),
            results(
                "3",
                json!({"BuiltIn":{"AgentCrew":{"stages":[{"role":"lead"}]}}}),
            ),
        ],
    )?;

    let step = |calls: Value| json!({"type":"PLANNER_RESPONSE","step_index":1,"created_at":now,"tool_calls":calls});
    h.log(
        ".gemini/antigravity-cli/brain/s/.system_generated/logs/transcript.jsonl",
        &[
            json!({"type":"USER_INPUT","created_at":now,"content":"<USER_REQUEST>\n/typed\n</USER_REQUEST>\n<SKILL>The user has explicitly invoked the (typed) skill."}),
            step(json!([
                // Arguments are JSON in a string.
                {"name":"read_file","args":{"Path":json!(at(".gemini/config/skills/read")).to_string()}},
                {"name":"edit_file","args":{"Path":json!(at(".gemini/config/skills/idle")).to_string()}},
                {"name":"call_mcp_tool","args":{"ServerName":"\"my-docs\"","ToolName":"\"find\""}},
            ])),
        ],
    )?;
    let db = rusqlite::Connection::open(
        h.path()
            .join(".gemini/antigravity-cli/conversation_summaries.db"),
    )?;
    db.execute_batch(
        "CREATE TABLE conversation_summaries(conversation_id,workspace_uris,agent_name,last_modified_time);
         INSERT INTO conversation_summaries VALUES('s','[\"file:///work\"]','lead',strftime('%Y-%m-%d %H:%M:%f','now')||'123+00:00');",
    )?;

    h.log(
        ".gemini/tmp/work/chats/session-1.jsonl",
        &[
            json!({"sessionId":"s"}),
            json!({"id":"1","timestamp":now,"type":"gemini","toolCalls":[
                {"id":"1","name":"activate_skill","args":{"name":"read"}},
                {"id":"2","name":"activate_skill","args":{"name":"typed"}},
                {"id":"3","name":"invoke_agent","args":{"agent_name":"lead"}},
                {"id":"4","name":"mcp_my-docs_find","displayName":"find (my-docs MCP Server)"}]}),
            // Typing a name activates the skill, which is one use.
            json!({"id":"2","timestamp":now,"type":"user","displayContent":[{"text":"/typed now"}]}),
        ],
    )?;

    let role = |role: &str, content: Value| json!({"role":role,"message":{"content":content}});
    let call = |name: &str, input: Value| {
        role(
            "assistant",
            json!([{"type":"tool_use","name":name,"input":input}]),
        )
    };
    let day = OffsetDateTime::now_utc().date();
    let month = &day.month().to_string()[..3];
    let prompt = format!(
        "<timestamp>Monday, {month} {}, {}, 10:00 AM (UTC)</timestamp>\n<manually_attached_skills>\nSkill Name: typed\nPath: {}\nSKILL.md content:\nPath: {}\n</manually_attached_skills>",
        day.day(),
        day.year(),
        at(".cursor/skills/typed"),
        at(".cursor/skills/idle"),
    );
    h.log(
        ".cursor/projects/gone-work/agent-transcripts/s/s.jsonl",
        &[
            role("user", json!([{"type":"text","text":prompt}])),
            call("Read", json!({"path":at(".cursor/skills/read")})),
            call("Write", json!({"path":at(".cursor/skills/idle")})),
            call("Task", json!({"subagent_type":"lead"})),
            call(
                "CallMcpTool",
                json!({"server":"user-my-docs","toolName":"find"}),
            ),
        ],
    )?;

    let report = h.report(0)?;
    let items = report["items"].as_object().context("No items")?;
    for (harness, folder, agent, server, count) in [
        (
            "GitHub Copilot",
            ".copilot",
            "lead.agent.md",
            ".copilot/mcp-config.json",
            1,
        ),
        ("Grok", ".grok", "lead.md", ".grok/config.toml", 1),
        ("Kiro", ".kiro", "lead.json", ".kiro/settings/mcp.json", 2),
        (
            "Antigravity",
            ".gemini/config",
            "lead.md",
            ".gemini/config/mcp_config.json",
            1,
        ),
        (
            "Gemini CLI",
            ".gemini",
            "lead.md",
            ".gemini/settings.json",
            1,
        ),
        ("Cursor", ".cursor", "lead.md", ".cursor/mcp.json", 1),
    ] {
        let used = |id: String| {
            let item = items.get(&id);
            let uses = item.and_then(|i| i["uses"][harness].as_u64());
            // Antigravity's agent has the time of the whole conversation.
            if uses.is_some() && harness != "Antigravity" {
                assert_eq!(item.unwrap()["last"], now, "{harness} {id}");
            }
            uses
        };
        let skill = |name: &str| used(format!("{folder}/skills/{name}"));
        assert_eq!(skill("read"), Some(1), "{harness}");
        assert_eq!(skill("typed"), Some(1), "{harness}");
        assert_eq!(skill("idle"), None, "{harness}");
        let agents = used(format!("native:{folder}/agents/{agent}"));
        assert_eq!(agents, Some(count), "{harness}");
        assert_eq!(
            used(format!("mcp:{server}#my-docs")),
            Some(count),
            "{harness}"
        );
    }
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
    // Skills add to the usual folder, and listed commands replace it.
    let plugin = ".claude/plugins/cache/tools/kit/1.0";
    h.skill(&format!("{plugin}/skills/short"), &long)?;
    h.skill(&format!("{plugin}/more/short"), &long)?;
    h.put(&format!("{plugin}/commands/notes.md"), "Not a command")?;
    h.put(
        &format!("{plugin}/.claude-plugin/plugin.json"),
        json!({"skills": "./more/", "commands": []}).to_string(),
    )?;
    h.put(
        ".claude/settings.json",
        json!({"enabledPlugins": {"kit@tools": true, "off@tools": false}}).to_string(),
    )?;
    let entry = json!([{"scope": "user", "installPath": h.path().join(plugin)}]);
    h.put(
        ".claude/plugins/installed_plugins.json",
        json!({"version": 2, "plugins": {"kit@tools": entry, "off@tools": entry}}).to_string(),
    )?;
    let report = h.report(0)?;
    assert_eq!(report["plugins"].as_array().map(Vec::len), Some(1));
    assert_eq!(report["plugins"][0]["parts"], json!({"Skill": 2}));
    assert_eq!(report["plugins"][0]["tokens"], 22);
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

#[test]
fn commands_count_once_and_show_their_rule() -> Result<()> {
    let h = Home::new()?;
    h.put(
        ".claude/settings.json",
        r#"{"permissions":{"deny":["Bash(git push:*)"]}}"#,
    )?;
    let push = claude(
        "Bash",
        json!({"command":"cd /work && git push origin main 2>&1 | tail -3"}),
        "1",
    );
    // A resumed session repeats its calls in another file.
    h.log(
        ".claude/projects/work/a.jsonl",
        &[
            push.clone(),
            claude("Bash", json!({"command":"git push"}), "2"),
        ],
    )?;
    h.log(".claude/projects/work/b.jsonl", &[push])?;
    let call = |id: &str, command: &str| {
        let arguments = json!({"cmd":command}).to_string();
        json!({"type":"response_item","timestamp":today(),"payload":{
            "type":"function_call","name":"exec_command","call_id":id,"arguments":arguments}})
    };
    // Newer sessions have the call and what it ran.
    h.log(
        ".codex/sessions/2026/01/01/rollout-new.jsonl",
        &[
            call("1", "git push origin main"),
            json!({"type":"event_msg","timestamp":today(),"payload":{"type":"item_completed",
                "item":{"type":"CommandExecution","id":"1","command":["/bin/bash","-lc","git push origin main"]}}}),
        ],
    )?;
    h.log(
        ".codex/sessions/2026/01/01/rollout-old.jsonl",
        &[call("2", "rm -rf build; echo 'git push'")],
    )?;
    let found = commands::report(&h.path(), &Catalog::default(), None, SystemTime::now())?;
    let of = |command: &str| {
        let rows = found["commands"].as_array().into_iter().flatten();
        let mut rows = rows.filter(|row| row["command"] == command);
        rows.next().cloned().unwrap_or_default()
    };
    let push = of("git push");
    assert_eq!(
        push["harnesses"],
        json!({
            "Claude Code": {"count": 2, "decision": "block"},
            "Codex": {"count": 1, "decision": null},
        }),
        "{found:#}"
    );
    assert_eq!(of("rm -rf")["count"], 1);
    Ok(())
}
