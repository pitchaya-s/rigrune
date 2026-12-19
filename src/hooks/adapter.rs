//! `rigrune hook run`: run a hook written for one harness in another. The
//! harness's input becomes Claude Code's, then the command's own dialect.
//! The command's answer travels back the same way.
use super::{Dialect, canonical_event, native_event, tools};
use anyhow::{Context, Result};
use serde_json::{Map, Value, json};
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
};

fn harness(dialect: Dialect) -> &'static str {
    match dialect {
        Dialect::Gemini => "Gemini CLI",
        Dialect::Antigravity => "Antigravity",
        Dialect::Grok => "Grok",
        Dialect::Kiro => "Kiro",
        _ => "Claude Code",
    }
}

/// A tool as a harness names it to hooks, with the arguments whose names
/// differ from Claude Code's. Other arguments keep their names.
struct Call {
    claude: &'static str,
    native: &'static str,
    args: &'static [(&'static str, &'static str)],
}

const ANTIGRAVITY_CALLS: &[Call] = &[
    Call {
        claude: "Bash",
        native: "run_command",
        args: &[("command", "CommandLine")],
    },
    Call {
        claude: "Read",
        native: "read_file",
        args: &[("file_path", "Path")],
    },
    Call {
        claude: "Write",
        native: "write_file",
        args: &[("file_path", "Path"), ("content", "Content")],
    },
    Call {
        claude: "Edit",
        native: "edit_file",
        args: &[
            ("file_path", "Path"),
            ("old_string", "Target"),
            ("new_string", "Replacement"),
        ],
    },
];
const KIRO_CALLS: &[Call] = &[
    Call {
        claude: "Bash",
        native: "execute_bash",
        args: &[],
    },
    Call {
        claude: "Read",
        native: "read_file",
        args: &[("file_path", "path")],
    },
    Call {
        claude: "Write",
        native: "fs_write",
        args: &[("file_path", "path"), ("content", "text")],
    },
    Call {
        claude: "Edit",
        native: "str_replace",
        args: &[
            ("file_path", "path"),
            ("old_string", "oldStr"),
            ("new_string", "newStr"),
        ],
    },
];
/// Grok's names for Claude Code's tools, from its hook documentation.
const GROK_CALLS: &[Call] = &[
    Call {
        claude: "Bash",
        native: "run_terminal_command",
        args: &[],
    },
    Call {
        claude: "Read",
        native: "read_file",
        args: &[],
    },
    Call {
        claude: "Edit",
        native: "search_replace",
        args: &[],
    },
    Call {
        claude: "Write",
        native: "search_replace",
        args: &[],
    },
    Call {
        claude: "MultiEdit",
        native: "search_replace",
        args: &[],
    },
    Call {
        claude: "Grep",
        native: "grep",
        args: &[],
    },
    Call {
        claude: "Glob",
        native: "list_dir",
        args: &[],
    },
    Call {
        claude: "LS",
        native: "list_dir",
        args: &[],
    },
    Call {
        claude: "WebSearch",
        native: "web_search",
        args: &[],
    },
    Call {
        claude: "Task",
        native: "spawn_subagent",
        args: &[],
    },
];

fn calls(dialect: Dialect) -> &'static [Call] {
    match dialect {
        Dialect::Antigravity => ANTIGRAVITY_CALLS,
        Dialect::Kiro => KIRO_CALLS,
        Dialect::Grok => GROK_CALLS,
        _ => &[],
    }
}

/// Rename a tool's arguments between Claude Code's names and a harness's.
fn rename_args(call: Option<&Call>, input: Option<&mut Value>, to_claude: bool) {
    let (Some(call), Some(Value::Object(map))) = (call, input) else {
        return;
    };
    for (claude, native) in call.args {
        let (old, new) = if to_claude {
            (native, claude)
        } else {
            (claude, native)
        };
        if let Some(value) = map.remove(*old) {
            map.entry(*new).or_insert(value);
        }
    }
}

fn snake(key: &str) -> String {
    let mut out = String::new();
    for c in key.chars() {
        if c.is_ascii_uppercase() {
            out.push('_');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c)
        }
    }
    out
}

fn camel(key: &str) -> String {
    let mut out = String::new();
    let mut upper = false;
    for c in key.chars() {
        if c == '_' {
            upper = true;
        } else if upper {
            out.push(c.to_ascii_uppercase());
            upper = false;
        } else {
            out.push(c)
        }
    }
    out
}

/// The tables that name tools in matchers. Kiro's name categories.
fn named(dialect: Dialect) -> &'static [(&'static str, &'static str)] {
    match dialect {
        Dialect::Gemini | Dialect::Antigravity => tools(harness(dialect)).unwrap_or_default(),
        _ => &[],
    }
}

/// Claude Code's name for a harness's tool.
fn claude_tool(dialect: Dialect, name: &str) -> String {
    if let Some(call) = calls(dialect).iter().find(|c| c.native == name) {
        return call.claude.into();
    }
    named(dialect)
        .iter()
        .find(|(_, native)| *native == name)
        .map_or(name, |(claude, _)| claude)
        .into()
}

/// A harness's name for one of Claude Code's tools.
fn native_tool(dialect: Dialect, name: &str) -> String {
    if dialect == Dialect::Gemini
        && let Some(rest) = name.strip_prefix("mcp__")
    {
        return format!("mcp_{}", rest.replacen("__", "_", 1));
    }
    if let Some(call) = calls(dialect).iter().find(|c| c.claude == name) {
        return call.native.into();
    }
    named(dialect)
        .iter()
        .find(|(claude, _)| *claude == name)
        .map_or(name, |(_, native)| native)
        .into()
}

/// `pre_tool_use` as `PreToolUse`.
fn pascal(event: &str) -> String {
    event
        .split('_')
        .map(|word| {
            let mut chars = word.chars();
            chars.next().map_or_else(String::new, |c| {
                c.to_ascii_uppercase().to_string() + chars.as_str()
            })
        })
        .collect()
}

/// A harness's input in Claude Code's form.
fn input_to_claude(from: Dialect, value: Value) -> Value {
    let Value::Object(mut map) = value else {
        return value;
    };
    // Antigravity sends camelCase protobuf JSON with the call nested.
    if from == Dialect::Antigravity && !map.contains_key("hook_event_name") {
        let call = map.remove("toolCall").unwrap_or(Value::Null);
        let mut out = Map::new();
        let pairs = [
            ("session_id", map.remove("conversationId")),
            ("transcript_path", map.remove("transcriptPath")),
            ("cwd", map.remove("cwd")),
            ("hook_event_name", map.remove("hookEventName")),
            ("tool_use_id", call.get("id").cloned()),
            ("tool_name", call.get("name").cloned()),
            ("tool_input", call.get("args").cloned()),
            (
                "tool_response",
                map.remove("result").or_else(|| map.remove("error")),
            ),
        ];
        for (key, value) in pairs {
            if let Some(value) = value {
                out.insert(key.into(), value);
            }
        }
        for (key, value) in map {
            out.entry(snake(&key)).or_insert(value);
        }
        map = out;
    } else if from == Dialect::Grok {
        // Grok sends Claude Code's event name beside camelCase fields, and
        // its own snake_case event name as hookEventName.
        let own = map.remove("hookEventName");
        let mut out = Map::new();
        for (key, value) in map {
            let key = match key.as_str() {
                "toolResult" => "tool_response".into(),
                _ => snake(&key),
            };
            out.entry(key).or_insert(value);
        }
        if !out.contains_key("hook_event_name")
            && let Some(event) = own.as_ref().and_then(Value::as_str)
        {
            out.insert("hook_event_name".into(), json!(pascal(event)));
        }
        if !out.contains_key("cwd")
            && let Some(root) = out.get("workspace_root").cloned()
        {
            out.insert("cwd".into(), root);
        }
        map = out;
    }
    if let Some(event) = map.get("hook_event_name").and_then(Value::as_str) {
        let event = canonical_event(harness(from), event);
        map.insert("hook_event_name".into(), json!(event));
    }
    if let Some(name) = map
        .get("tool_name")
        .and_then(Value::as_str)
        .map(String::from)
    {
        let call = calls(from).iter().find(|c| c.native == name);
        rename_args(call, map.get_mut("tool_input"), true);
        map.insert("tool_name".into(), json!(claude_tool(from, &name)));
    }
    if from == Dialect::Gemini
        && let Some(input) = map.get_mut("tool_input").and_then(Value::as_object_mut)
        && !input.contains_key("file_path")
        && let Some(path) = input.get("absolute_path").cloned()
    {
        input.insert("file_path".into(), path);
    }
    Value::Object(map)
}

/// Claude Code's input in a command's own dialect.
fn input_from_claude(to: Dialect, value: Value) -> Value {
    let Value::Object(mut map) = value else {
        return value;
    };
    let event = map
        .get("hook_event_name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    if let Some(name) = map
        .get("tool_name")
        .and_then(Value::as_str)
        .map(String::from)
    {
        let call = calls(to).iter().find(|c| c.claude == name);
        rename_args(call, map.get_mut("tool_input"), false);
        map.insert("tool_name".into(), json!(native_tool(to, &name)));
    }
    match to {
        Dialect::Gemini => {
            if let Some(native) = native_event("Gemini CLI", &event) {
                map.insert("hook_event_name".into(), json!(native));
            }
            Value::Object(map)
        }
        Dialect::Grok => {
            let mut out = Map::new();
            for (key, value) in map {
                let key = match key.as_str() {
                    "hook_event_name" => key,
                    "tool_response" => "toolResult".into(),
                    _ => camel(&key),
                };
                out.insert(key, value);
            }
            let own = snake(&event).trim_start_matches('_').to_owned();
            out.insert("hookEventName".into(), json!(own));
            Value::Object(out)
        }
        Dialect::Antigravity => {
            let mut out = Map::new();
            let mut put = |key: &str, value: Option<Value>| {
                if let Some(value) = value {
                    out.insert(key.into(), value);
                }
            };
            put("conversationId", map.remove("session_id"));
            put(
                "hookEventName",
                Some(json!(native_event("Antigravity", &event).unwrap_or(&event))),
            );
            put("cwd", map.remove("cwd"));
            put("transcriptPath", map.remove("transcript_path"));
            if let Some(tool) = map.remove("tool_name") {
                let mut call = Map::new();
                if let Some(id) = map.remove("tool_use_id") {
                    call.insert("id".into(), id);
                }
                call.insert("name".into(), tool);
                if let Some(args) = map.remove("tool_input") {
                    call.insert("args".into(), args);
                }
                put("toolCall", Some(Value::Object(call)));
            }
            put("result", map.remove("tool_response"));
            Value::Object(out)
        }
        _ => Value::Object(map),
    }
}

fn reason(value: &Value) -> Value {
    value
        .get("reason")
        .cloned()
        .unwrap_or_else(|| json!("Blocked by a hook"))
}

/// A command's answer in Claude Code's form. `tool` is Claude Code's name
/// for the tool the event is about.
fn output_to_claude(from: Dialect, event: &str, tool: Option<&str>, value: Value) -> Value {
    if !value.is_object() {
        return value;
    }
    let call = tool.and_then(|t| calls(from).iter().find(|c| c.claude == t));
    if matches!(from, Dialect::Claude | Dialect::Kiro) {
        let mut value = value;
        rename_args(
            call,
            value.pointer_mut("/hookSpecificOutput/updatedInput"),
            true,
        );
        return value;
    }
    let mut out = Map::new();
    for key in ["continue", "stopReason", "systemMessage", "suppressOutput"] {
        if let Some(v) = value.get(key) {
            out.insert(key.into(), v.clone());
        }
    }
    let mut specific = Map::new();
    let specific_in = value.get("hookSpecificOutput");
    if let Some(context) = specific_in.and_then(|s| s.get("additionalContext")) {
        specific.insert("additionalContext".into(), context.clone());
    }
    if let Some(steps) = value.get("injectSteps").and_then(Value::as_array) {
        let text = steps
            .iter()
            .filter_map(|s| s["systemMessage"]["systemMessage"].as_str())
            .collect::<Vec<_>>()
            .join("\n");
        if !text.is_empty() {
            specific.insert("additionalContext".into(), json!(text));
        }
    }
    let updated = specific_in
        .and_then(|s| s.get("tool_input").or_else(|| s.get("updatedInput")))
        .or_else(|| value.get("overwrite"));
    let decision = specific_in
        .and_then(|s| s.get("permissionDecision"))
        .or_else(|| value.get("decision"))
        .and_then(Value::as_str);
    let why = specific_in
        .and_then(|s| s.get("permissionDecisionReason"))
        .or_else(|| value.get("reason"));
    if event == "PreToolUse" {
        let permission = match decision {
            Some("deny" | "block") => Some("deny"),
            Some("allow" | "approve") => Some("allow"),
            Some("ask") => Some("ask"),
            _ => None,
        };
        if let Some(permission) = permission {
            specific.insert("permissionDecision".into(), json!(permission));
            if let Some(reason) = why {
                specific.insert("permissionDecisionReason".into(), reason.clone());
            }
        }
        if let Some(input) = updated {
            let mut input = input.clone();
            rename_args(call, Some(&mut input), true);
            specific.insert("updatedInput".into(), input);
        }
    } else if matches!(decision, Some("deny" | "block"))
        || (event == "Stop" && decision == Some("continue"))
    {
        out.insert("decision".into(), json!("block"));
        out.insert("reason".into(), reason(&value));
    }
    if !specific.is_empty() {
        specific.insert("hookEventName".into(), json!(event));
        out.insert("hookSpecificOutput".into(), Value::Object(specific));
    }
    Value::Object(out)
}

/// Claude Code's answer in the calling harness's form.
fn output_from_claude(to: Dialect, event: &str, tool: Option<&str>, value: Value) -> Value {
    if !value.is_object() {
        return value;
    }
    let call = tool.and_then(|t| calls(to).iter().find(|c| c.claude == t));
    // Kiro and Grok read Claude Code's answers.
    if matches!(to, Dialect::Claude | Dialect::Kiro | Dialect::Grok) {
        let mut value = value;
        rename_args(
            call,
            value.pointer_mut("/hookSpecificOutput/updatedInput"),
            false,
        );
        return value;
    }
    let specific = value.get("hookSpecificOutput").cloned().unwrap_or_default();
    let mut out = Map::new();
    for key in ["continue", "stopReason", "systemMessage", "suppressOutput"] {
        if let Some(v) = value.get(key) {
            out.insert(key.into(), v.clone());
        }
    }
    let permission = specific.get("permissionDecision").and_then(Value::as_str);
    let blocked = value.get("decision").and_then(Value::as_str) == Some("block");
    let why = specific
        .get("permissionDecisionReason")
        .or_else(|| value.get("reason"))
        .cloned();
    let decision = match (event, permission, blocked) {
        (_, Some("deny"), _) => Some("deny"),
        (_, Some("allow"), _) => Some("allow"),
        (_, Some("ask"), _) if to == Dialect::Antigravity => Some("ask"),
        ("Stop", _, true) if to == Dialect::Antigravity => Some("continue"),
        (_, _, true) if to == Dialect::Gemini && event != "PreToolUse" => Some("block"),
        (_, _, true) => Some(if event == "PreToolUse" {
            "deny"
        } else {
            "block"
        }),
        _ => None,
    };
    if let Some(decision) = decision {
        out.insert("decision".into(), json!(decision));
        if let Some(why) = why {
            out.insert("reason".into(), why);
        }
    }
    let context = specific.get("additionalContext").cloned();
    let mut updated = specific.get("updatedInput").cloned();
    rename_args(call, updated.as_mut(), false);
    match to {
        Dialect::Antigravity => {
            if let Some(input) = updated {
                out.insert("overwrite".into(), input);
            }
            if let Some(text) = context {
                out.insert(
                    "injectSteps".into(),
                    json!([{"systemMessage":{"systemMessage":text}}]),
                );
            }
        }
        _ => {
            let mut own = Map::new();
            if let Some(text) = context {
                own.insert("additionalContext".into(), text);
            }
            if let Some(input) = updated {
                let key = if to == Dialect::Gemini {
                    "tool_input"
                } else {
                    "updatedInput"
                };
                own.insert(key.into(), input);
            }
            if !own.is_empty() {
                out.insert("hookSpecificOutput".into(), Value::Object(own));
            }
        }
    }
    Value::Object(out)
}

/// Output from a command that printed plain text. Claude Code adds it to
/// the conversation on these events. Harnesses that expect JSON get it so.
fn plain(event: &str, text: &str) -> Option<Value> {
    (matches!(event, "SessionStart" | "UserPromptSubmit") && !text.trim().is_empty())
        .then(|| json!({"hookSpecificOutput":{"hookEventName":event,"additionalContext":text.trim_end()}}))
}

pub struct Outcome {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub code: i32,
}

/// Translate what a command printed, given the canonical event and tool.
fn answer(
    from: Dialect,
    to: Dialect,
    (event, tool): (&str, Option<&str>),
    code: i32,
    stdout: &[u8],
    stderr: &[u8],
) -> Outcome {
    let text = String::from_utf8_lossy(stdout);
    let parsed = serde_json::from_str::<Value>(text.trim())
        .ok()
        .filter(Value::is_object);
    let canonical = match parsed {
        Some(value) if code == 0 => Some(output_to_claude(to, event, tool, value)),
        // Claude Code adds plain text to the conversation. These take JSON.
        None if code == 0 && matches!(from, Dialect::Gemini | Dialect::Antigravity) => {
            plain(event, &text)
        }
        _ => None,
    };
    // Antigravity has no exit code that blocks. Say so in JSON instead.
    if code == 2 && from == Dialect::Antigravity {
        let why = String::from_utf8_lossy(stderr).trim().to_owned();
        let decision = if event == "Stop" { "continue" } else { "deny" };
        let body = json!({"decision":decision,"reason":if why.is_empty() {"Blocked by a hook".into()} else {why}});
        return Outcome {
            stdout: body.to_string().into_bytes(),
            stderr: stderr.to_vec(),
            code: 0,
        };
    }
    let stdout = match canonical {
        Some(value) => output_from_claude(from, event, tool, value)
            .to_string()
            .into_bytes(),
        // Gemini reads stdout as JSON only.
        None if code == 0 && from == Dialect::Gemini => Vec::new(),
        None => stdout.to_vec(),
    };
    Outcome {
        stdout,
        stderr: stderr.to_vec(),
        code,
    }
}

/// Run `command` for a harness speaking `from`, translating to `to`.
pub fn run(from: Dialect, to: Dialect, command: &str) -> Result<i32> {
    let mut raw = Vec::new();
    std::io::stdin().take(16_000_000).read_to_end(&mut raw)?;
    let parsed = serde_json::from_slice::<Value>(&raw).ok();
    let canonical = parsed.map(|v| input_to_claude(from, v));
    let event = canonical
        .as_ref()
        .and_then(|v| v["hook_event_name"].as_str())
        .unwrap_or_default()
        .to_owned();
    let tool = canonical
        .as_ref()
        .and_then(|v| v["tool_name"].as_str())
        .map(String::from);
    let cwd = canonical
        .as_ref()
        .and_then(|v| v["cwd"].as_str())
        .map(String::from);
    let input = match canonical {
        Some(value) => input_from_claude(to, value).to_string().into_bytes(),
        None => raw,
    };
    let mut child = Command::new(crate::system::tool("sh"));
    child
        .arg("-c")
        .arg(command)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = cwd.filter(|d| std::path::Path::new(d).is_dir()) {
        for key in ["CLAUDE_PROJECT_DIR", "GEMINI_PROJECT_DIR"] {
            if std::env::var_os(key).is_none() {
                child.env(key, &dir);
            }
        }
        child.current_dir(dir);
    }
    let mut child = child.spawn().context("Cannot start the hook command")?;
    let mut stdin = child.stdin.take().context("No input pipe")?;
    let writer = std::thread::spawn(move || stdin.write_all(&input));
    let output = child.wait_with_output()?;
    // A command may exit without reading its input.
    let _ = writer.join();
    let code = output.status.code().unwrap_or(1);
    let outcome = answer(
        from,
        to,
        (&event, tool.as_deref()),
        code,
        &output.stdout,
        &output.stderr,
    );
    std::io::stdout().write_all(&outcome.stdout)?;
    std::io::stderr().write_all(&outcome.stderr)?;
    Ok(outcome.code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gemini_input_reads_as_claude_code() {
        let gemini = json!({"session_id":"s","cwd":"/w","hook_event_name":"BeforeTool","tool_name":"run_shell_command","tool_input":{"command":"ls"}});
        let claude = input_to_claude(Dialect::Gemini, gemini.clone());
        assert_eq!(claude["hook_event_name"], "PreToolUse");
        assert_eq!(claude["tool_name"], "Bash");
        assert_eq!(input_from_claude(Dialect::Gemini, claude), gemini);
    }

    #[test]
    fn antigravity_input_reads_as_claude_code() {
        // As Antigravity CLI 1.6 sends it.
        let input = json!({"conversationId":"c","hookEventName":"PreToolUse","cwd":"/w","toolCall":{"id":"1","name":"run_command","args":{"CommandLine":"ls","WaitMsBeforeAsync":5000}}});
        let claude = input_to_claude(Dialect::Antigravity, input.clone());
        assert_eq!(
            claude,
            json!({"session_id":"c","cwd":"/w","hook_event_name":"PreToolUse","tool_use_id":"1","tool_input":{"command":"ls","WaitMsBeforeAsync":5000},"tool_name":"Bash"})
        );
        assert_eq!(input_from_claude(Dialect::Antigravity, claude), input);
        let edit = json!({"hookEventName":"PostToolUse","toolCall":{"name":"edit_file","args":{"Path":"/w/a","Target":"hi","Replacement":"hello"}},"result":"ok"});
        let claude = input_to_claude(Dialect::Antigravity, edit);
        assert_eq!(claude["tool_name"], "Edit");
        assert_eq!(
            claude["tool_input"],
            json!({"file_path":"/w/a","old_string":"hi","new_string":"hello"})
        );
        assert_eq!(claude["tool_response"], "ok");
    }

    #[test]
    fn grok_input_reads_as_claude_code() {
        // Grok sends Claude Code's event name beside its own fields.
        let grok = json!({"hookEventName":"pre_tool_use","hook_event_name":"PreToolUse","sessionId":"s","cwd":"/w","workspaceRoot":"/w","toolName":"run_terminal_command","toolInput":{"command":"npm test"},"toolUseId":"t"});
        let claude = input_to_claude(Dialect::Grok, grok.clone());
        assert_eq!(
            claude,
            json!({"hook_event_name":"PreToolUse","session_id":"s","cwd":"/w","workspace_root":"/w","tool_name":"Bash","tool_input":{"command":"npm test"},"tool_use_id":"t"})
        );
        assert_eq!(input_from_claude(Dialect::Grok, claude), grok);
        let old = json!({"hookEventName":"stop","sessionId":"s","workspaceRoot":"/w"});
        let claude = input_to_claude(Dialect::Grok, old);
        assert_eq!(claude["hook_event_name"], "Stop");
        assert_eq!(claude["cwd"], "/w");
    }

    #[test]
    fn kiro_input_names_its_tools() {
        let kiro = json!({"hook_event_name":"PreToolUse","cwd":"/w","tool_name":"str_replace","tool_input":{"path":"/w/a","oldStr":"hi","newStr":"hello","replace_all":false}});
        let claude = input_to_claude(Dialect::Kiro, kiro.clone());
        assert_eq!(claude["tool_name"], "Edit");
        assert_eq!(
            claude["tool_input"],
            json!({"file_path":"/w/a","old_string":"hi","new_string":"hello","replace_all":false})
        );
        assert_eq!(input_from_claude(Dialect::Kiro, claude), kiro);
        let bash = json!({"hook_event_name":"PreToolUse","tool_name":"execute_bash","tool_input":{"command":"ls"}});
        assert_eq!(input_to_claude(Dialect::Kiro, bash)["tool_name"], "Bash");
    }

    #[test]
    fn answers_travel_back() {
        let deny = br#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"no"}}"#;
        let out = answer(
            Dialect::Gemini,
            Dialect::Claude,
            ("PreToolUse", None),
            0,
            deny,
            b"",
        );
        let value: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(value, json!({"decision":"deny","reason":"no"}));
        let out = answer(
            Dialect::Antigravity,
            Dialect::Claude,
            ("PreToolUse", None),
            2,
            b"",
            b"unsafe\n",
        );
        assert_eq!(out.code, 0);
        let value: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(value, json!({"decision":"deny","reason":"unsafe"}));
        let out = answer(
            Dialect::Gemini,
            Dialect::Claude,
            ("SessionStart", None),
            0,
            b"Read AGENTS.md\n",
            b"",
        );
        let value: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(
            value["hookSpecificOutput"]["additionalContext"],
            "Read AGENTS.md"
        );
        let out = answer(
            Dialect::Gemini,
            Dialect::Claude,
            ("PreToolUse", None),
            0,
            b"checked\n",
            b"",
        );
        assert!(out.stdout.is_empty());
        // A Gemini script blocking a prompt, run by Claude Code.
        let out = answer(
            Dialect::Claude,
            Dialect::Gemini,
            ("UserPromptSubmit", None),
            0,
            br#"{"decision":"deny","reason":"later"}"#,
            b"",
        );
        let value: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(value, json!({"decision":"block","reason":"later"}));
        let out = answer(
            Dialect::Claude,
            Dialect::Grok,
            ("Stop", None),
            2,
            b"",
            b"keep going",
        );
        assert_eq!((out.code, out.stderr.as_slice()), (2, &b"keep going"[..]));
    }

    #[test]
    fn rewritten_input_keeps_each_harness_names() {
        let rewrite = br#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"allow","updatedInput":{"command":"ls -la"}}}"#;
        let call = ("PreToolUse", Some("Bash"));
        let out = answer(Dialect::Antigravity, Dialect::Claude, call, 0, rewrite, b"");
        let value: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(
            value,
            json!({"decision":"allow","overwrite":{"CommandLine":"ls -la"}})
        );
        let edit = br#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","updatedInput":{"file_path":"/w/a"}}}"#;
        let out = answer(
            Dialect::Kiro,
            Dialect::Claude,
            ("PreToolUse", Some("Edit")),
            0,
            edit,
            b"",
        );
        let value: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(
            value["hookSpecificOutput"]["updatedInput"],
            json!({"path":"/w/a"})
        );
        // An Antigravity script's rewrite, run by Claude Code.
        let own = br#"{"decision":"allow","overwrite":{"CommandLine":"ls"}}"#;
        let out = answer(Dialect::Claude, Dialect::Antigravity, call, 0, own, b"");
        let value: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(
            value["hookSpecificOutput"]["updatedInput"],
            json!({"command":"ls"})
        );
        // Kiro and Grok take plain text as Claude Code does.
        for harness in [Dialect::Kiro, Dialect::Grok] {
            let call = ("SessionStart", None);
            let out = answer(harness, Dialect::Claude, call, 0, b"Read AGENTS.md\n", b"");
            assert_eq!(out.stdout, b"Read AGENTS.md\n");
        }
    }
}
