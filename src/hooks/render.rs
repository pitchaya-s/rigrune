//! Write a hook in another harness's format. Events and tool names map to
//! the target's own. A command that reads another dialect runs through
//! `rigrune hook run`, which translates its input and output.
use super::{
    Dialect, Entry, Hook, KIRO_TOOLS, every, names, native_event, quote, tool_event, tools,
};
use anyhow::{Context, Result, ensure};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

pub enum Destination {
    /// Entries in a settings file the harness also keeps.
    Patch(PathBuf),
    /// A file of its own in the harness's hook folder.
    File(PathBuf),
}

/// Where a harness reads hooks RigRune writes, or why it cannot.
pub fn destination(
    catalog: &crate::Catalog,
    harness: &str,
    base: &Path,
    project: bool,
    name: &str,
) -> std::result::Result<Destination, String> {
    let (home, workspace, folder) = match harness {
        "Claude Code" => (".claude/settings.json", ".claude/settings.json", false),
        "Codex" => (".codex/hooks.json", ".codex/hooks.json", false),
        "Gemini CLI" => (".gemini/settings.json", ".gemini/settings.json", false),
        "Antigravity" => (".gemini/config/hooks.json", ".agents/hooks.json", false),
        "GitHub Copilot" => (".copilot/hooks", ".github/hooks", true),
        "Grok" => (".grok/hooks", ".grok/hooks", true),
        "Kiro" => (".kiro/hooks", ".kiro/hooks", true),
        "Cursor" => {
            return Err("Cursor runs Claude Code's hooks. Deploy to Claude Code instead.".into());
        }
        "OpenCode" => return Err("OpenCode runs hooks only as JavaScript plugins".into()),
        other => return Err(format!("{other} has no hooks")),
    };
    let path = catalog.resolve_path(base, project, if project { workspace } else { home });
    Ok(if folder {
        Destination::File(path.join(format!("{name}.json")))
    } else {
        Destination::Patch(path)
    })
}

/// Harnesses that keep hooks in a settings file RigRune patches.
pub fn patched(harness: &str) -> bool {
    matches!(
        harness,
        "Claude Code" | "Codex" | "Gemini CLI" | "Antigravity"
    )
}

pub struct Rendered {
    /// Entries for a settings file.
    pub entries: Vec<Entry>,
    /// The body of a hook file of its own.
    pub file: Option<String>,
    pub dropped: Vec<String>,
    /// Where the target runs the hook more often than the source did.
    pub wider: Vec<String>,
}

/// The program that adapts one dialect to another.
fn runner() -> Result<String> {
    let exe = crate::system::program()?;
    if exe == Path::new("/usr/bin/rigrune") {
        return Ok("rigrune".into());
    }
    Ok(exe
        .to_str()
        .context("RigRune's path isn't valid UTF-8")?
        .into())
}

fn command(command: &str, source: Dialect, target: Dialect, root: Option<&Path>) -> Result<String> {
    let mut command = command.to_owned();
    // Library hooks find their scripts as a Claude Code plugin would.
    if let Some(root) = root
        && command.contains("CLAUDE_PLUGIN_ROOT")
    {
        let path = root.to_str().context("Library path isn't valid UTF-8")?;
        command = if quote(path) == path {
            command
                .replace("${CLAUDE_PLUGIN_ROOT}", path)
                .replace("$CLAUDE_PLUGIN_ROOT", path)
        } else {
            format!(
                "CLAUDE_PLUGIN_ROOT={}; export CLAUDE_PLUGIN_ROOT; {command}",
                quote(path)
            )
        };
    }
    if source != target {
        command = format!(
            "{} hook run --from {} --to {} -- {}",
            quote(&runner()?),
            target.name(),
            source.name(),
            quote(&command)
        );
        if target == Dialect::Grok {
            command = hide_variables(&command);
        }
    }
    Ok(command)
}

/// Grok skips a hook that mentions a variable nobody set, even one the
/// command sets by itself. Inside quotes, `$''name` is the same text to the
/// shell and no variable to Grok.
fn hide_variables(command: &str) -> String {
    let mut out = String::with_capacity(command.len());
    let mut rest = command.chars().peekable();
    while let Some(c) = rest.next() {
        out.push(c);
        let name = |c: &char| c.is_ascii_alphabetic() || matches!(c, '_' | '{');
        if c == '$' && rest.peek().is_some_and(name) {
            out.push_str("''");
        }
    }
    out
}

/// Claude Code's project folder, or the folder the hook runs in. Codex
/// runs hooks there without naming it.
fn project_dir(command: &str) -> String {
    const BARE: &str = "$CLAUDE_PROJECT_DIR";
    const FALLBACK: &str = "${CLAUDE_PROJECT_DIR:-$PWD}";
    let command = command.replace("${CLAUDE_PROJECT_DIR}", FALLBACK);
    let mut out = String::with_capacity(command.len());
    let mut last = 0;
    for (i, _) in command.match_indices(BARE) {
        let end = i + BARE.len();
        let next = command[end..].chars().next();
        if next.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        out.push_str(&command[last..i]);
        out.push_str(FALLBACK);
        last = end;
    }
    out.push_str(&command[last..]);
    out
}

/// Events whose added context a harness drops, though Claude Code adds it
/// to the conversation.
fn drops_context(harness: &str, event: &str) -> bool {
    matches!(
        (harness, event),
        ("GitHub Copilot", "SessionStart") | ("Grok", "SessionStart" | "UserPromptSubmit")
    )
}

fn keeps(from: &str, to: &str, key: &str) -> bool {
    from == to
        || match to {
            "Claude Code" => matches!(
                key,
                "statusMessage" | "async" | "once" | "shell" | "if" | "onFailure"
            ),
            "Codex" => key == "statusMessage",
            "Grok" => key == "failClosed",
            _ => false,
        }
}

/// The target's matchers for one binding. Kiro takes one category each.
fn matchers(
    to: &str,
    event: &str,
    matcher: Option<&str>,
    local: bool,
    notes: &mut Vec<String>,
) -> std::result::Result<Vec<Option<String>>, String> {
    let Some(matcher) = matcher.filter(|m| !every(m)) else {
        return Ok(vec![None]);
    };
    if local {
        return Ok(vec![Some(matcher.into())]);
    }
    if !tool_event(event) {
        if matches!(to, "Claude Code" | "Codex" | "Grok") {
            return Ok(vec![Some(matcher.into())]);
        }
        notes.push(format!("every {event}, not only {matcher}"));
        return Ok(vec![None]);
    }
    let Some(table) = tools(to) else {
        return Ok(vec![Some(matcher.into())]);
    };
    let tokens = names(matcher)
        .ok_or_else(|| format!("{event} on {matcher}: {to} cannot match this pattern"))?;
    let mut out: Vec<String> = Vec::new();
    let mut push = |s: String| {
        if !out.contains(&s) {
            out.push(s)
        }
    };
    for token in &tokens {
        if let Some(rest) = token.strip_prefix("mcp__") {
            let (server, tool) = rest.split_once("__").unwrap_or((rest, ".*"));
            let all = matches!(tool, ".*" | "*");
            match to {
                "Gemini CLI" => push(format!("mcp_{server}_{}", if all { ".*" } else { tool })),
                "Kiro" if all => push(format!("@{server}")),
                "Kiro" => push(format!("@{server}/{tool}")),
                _ => {
                    notes.push(format!("every MCP tool, not only {token}"));
                    push("call_mcp_tool".into())
                }
            }
            continue;
        }
        let native = table
            .iter()
            .find(|(claude, _)| claude == token)
            .map(|(_, native)| *native)
            .ok_or_else(|| format!("{event} on {token}: {to} has no such tool"))?;
        push(native.into());
    }
    if to == "Kiro" {
        for category in &out {
            let covered = KIRO_TOOLS
                .iter()
                .filter(|(_, c)| c == category)
                .all(|(claude, _)| tokens.contains(claude));
            if !covered && !category.starts_with('@') {
                notes.push(format!("every {category} tool"));
            }
        }
        return Ok(out.into_iter().map(Some).collect());
    }
    Ok(vec![Some(out.join("|"))])
}

#[derive(PartialEq)]
struct Handler {
    event: String,
    matcher: Option<String>,
    command: String,
    timeout: Option<u64>,
    extra: Map<String, Value>,
}

/// Write `hook` for `to`. `from` is the harness it came from, and `root`
/// the library folder that holds its scripts, if any.
pub fn render(
    hook: &Hook,
    from: &str,
    to: &str,
    name: &str,
    root: Option<&Path>,
) -> Result<Rendered> {
    ensure!(
        !matches!(hook.dialect, Dialect::Copilot | Dialect::Cursor) || from == to,
        "uses {from}'s own events, so only {from} runs it"
    );
    let target = super::dialect(to).with_context(|| format!("{to} has no hooks"))?;
    let mut dropped: Vec<String> = Vec::new();
    let mut note = |text: String| {
        if !dropped.contains(&text) {
            dropped.push(text)
        }
    };
    let mut wider: Vec<String> = Vec::new();
    let mut handlers: Vec<Handler> = Vec::new();
    for binding in &hook.bindings {
        if binding.local && from != to {
            note(format!(
                "{} hook that only {from} understands",
                binding.event
            ));
            continue;
        }
        let Some(event) = native_event(to, &binding.event)
            .map(String::from)
            .or_else(|| (from == to).then(|| binding.event.clone()))
        else {
            note(format!("{} event", binding.event));
            continue;
        };
        if from != to && drops_context(to, &binding.event) && !drops_context(from, &binding.event) {
            note(format!("{} context", binding.event));
        }
        let mut notes = vec![];
        let list = match matchers(
            to,
            &binding.event,
            binding.matcher.as_deref(),
            binding.local,
            &mut notes,
        ) {
            Ok(list) => list,
            Err(text) => {
                note(text);
                continue;
            }
        };
        for text in notes {
            if !wider.contains(&text) {
                wider.push(text)
            }
        }
        let mut extra = Map::new();
        for (key, value) in &binding.extra {
            if keeps(from, to, key) {
                extra.insert(key.clone(), value.clone());
            } else {
                note(format!("{key} setting"));
            }
        }
        let mut text = binding.command.clone();
        if to == "Codex" && from != to && hook.dialect == target {
            text = project_dir(&text);
        }
        let line = command(&text, hook.dialect, target, root)?;
        for matcher in list {
            let next = Handler {
                event: event.clone(),
                matcher,
                command: line.clone(),
                timeout: binding.timeout,
                extra: extra.clone(),
            };
            // Several tools can map to one, as Edit and MultiEdit do.
            if !handlers.contains(&next) {
                handlers.push(next)
            }
        }
    }
    ensure!(
        !handlers.is_empty(),
        "{to} runs none of its events{}",
        if dropped.is_empty() {
            String::new()
        } else {
            format!(". Not carried over: {}", dropped.join(", "))
        }
    );
    let handler = |h: &Handler| {
        let mut map = Map::new();
        map.insert("type".into(), json!("command"));
        map.insert("command".into(), json!(h.command));
        if to == "Gemini CLI" {
            map.insert("name".into(), json!(name));
        }
        if let Some(t) = h.timeout {
            let t = if to == "Gemini CLI" { t * 1000 } else { t };
            map.insert("timeout".into(), json!(t));
        }
        map.extend(h.extra.clone());
        Value::Object(map)
    };
    let group = |h: &Handler| {
        let mut map = Map::new();
        if let Some(m) = &h.matcher {
            map.insert("matcher".into(), json!(m));
        }
        map.insert("hooks".into(), json!([handler(h)]));
        Value::Object(map)
    };
    let mut entries = vec![];
    let mut file = None;
    match to {
        "Claude Code" | "Codex" | "Gemini CLI" => {
            entries = handlers
                .iter()
                .map(|h| Entry {
                    parent: vec!["hooks".into()],
                    key: h.event.clone(),
                    value: group(h),
                    append: true,
                })
                .collect();
        }
        "Antigravity" => {
            let mut events = Map::new();
            for h in &handlers {
                let item = if tool_event(&h.event) {
                    group(h)
                } else {
                    handler(h)
                };
                events
                    .entry(h.event.clone())
                    .or_insert_with(|| json!([]))
                    .as_array_mut()
                    .unwrap()
                    .push(item);
            }
            entries.push(Entry {
                parent: vec![],
                key: name.into(),
                value: Value::Object(events),
                append: false,
            });
        }
        "Grok" => {
            let mut events = Map::new();
            for h in &handlers {
                events
                    .entry(h.event.clone())
                    .or_insert_with(|| json!([]))
                    .as_array_mut()
                    .unwrap()
                    .push(group(h));
            }
            file = Some(json!({"hooks": events}));
        }
        "GitHub Copilot" => {
            let mut events = Map::new();
            for h in &handlers {
                let mut item = json!({"type":"command","bash":h.command});
                if let Some(t) = h.timeout {
                    item["timeoutSec"] = json!(t);
                }
                if let Some(m) = &h.matcher {
                    item["matcher"] = json!(m);
                }
                events
                    .entry(h.event.clone())
                    .or_insert_with(|| json!([]))
                    .as_array_mut()
                    .unwrap()
                    .push(item);
            }
            file = Some(json!({"version":1,"hooks":events}));
        }
        "Kiro" => {
            let several = handlers.len() > 1;
            let list = handlers
                .iter()
                .enumerate()
                .map(|(i, h)| {
                    let mut item = json!({
                        "name": if several { format!("{name}-{}", i + 1) } else { name.into() },
                        "trigger": h.event,
                        "action": {"type":"command","command":h.command},
                    });
                    if let Some(m) = &h.matcher {
                        item["matcher"] = json!(m);
                    }
                    if let Some(t) = h.timeout {
                        item["timeout"] = json!(t);
                    }
                    item
                })
                .collect::<Vec<_>>();
            file = Some(json!({"version":"v1","hooks":list}));
        }
        other => anyhow::bail!("{other} has no hooks"),
    }
    let file = file
        .map(|value| serde_json::to_string_pretty(&value).map(|s| s + "\n"))
        .transpose()?;
    Ok(Rendered {
        entries,
        file,
        dropped,
        wider,
    })
}

#[cfg(test)]
mod tests {
    use super::super::{Binding, unwrap};
    use super::*;

    fn binding(event: &str, matcher: Option<&str>) -> Binding {
        Binding {
            event: event.into(),
            matcher: matcher.map(String::from),
            command: "python3 \"${CLAUDE_PLUGIN_ROOT}\"/hooks/guard/check.py".into(),
            timeout: Some(5),
            local: false,
            extra: Map::from_iter([("async".to_string(), json!(true))]),
        }
    }

    fn hook() -> Hook {
        Hook {
            dialect: Dialect::Claude,
            bindings: vec![
                binding("PreToolUse", Some("Bash|Edit")),
                binding("SessionStart", Some("compact")),
                binding("TeammateIdle", None),
            ],
        }
    }

    #[test]
    fn claude_code_keeps_its_own_settings() -> Result<()> {
        let out = render(&hook(), "Claude Code", "Claude Code", "guard", None)?;
        assert_eq!(out.entries.len(), 3);
        assert_eq!(out.entries[0].value["hooks"][0]["async"], true);
        assert!(out.dropped.is_empty());
        let root = Path::new("/lib/root");
        let out = render(&hook(), "Claude Code", "Codex", "guard", Some(root))?;
        assert_eq!(
            out.entries[0].value["hooks"][0]["command"],
            "python3 \"/lib/root\"/hooks/guard/check.py"
        );
        assert_eq!(out.dropped, ["async setting", "TeammateIdle event"]);
        Ok(())
    }

    #[test]
    fn gemini_gets_its_events_tools_and_an_adapter() -> Result<()> {
        let out = render(&hook(), "Claude Code", "Gemini CLI", "guard", None)?;
        let first = &out.entries[0];
        assert_eq!(first.key, "BeforeTool");
        assert_eq!(first.value["matcher"], "run_shell_command|replace");
        let handler = &first.value["hooks"][0];
        assert_eq!(handler["timeout"], 5000);
        let command = handler["command"].as_str().unwrap();
        assert!(command.contains(" hook run --from gemini --to claude -- "));
        let (dialect, inner) = unwrap(command).unwrap();
        assert_eq!(
            (dialect, inner.as_str()),
            (Dialect::Claude, hook().bindings[0].command.as_str())
        );
        assert_eq!(out.wider, ["every SessionStart, not only compact"]);
        Ok(())
    }

    #[test]
    fn hook_files_for_kiro_copilot_and_grok() -> Result<()> {
        let kiro = render(&hook(), "Claude Code", "Kiro", "guard", None)?;
        let doc: Value = serde_json::from_str(kiro.file.as_deref().unwrap())?;
        let matchers = doc["hooks"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|h| h["matcher"].as_str())
            .collect::<Vec<_>>();
        assert_eq!(matchers, ["shell", "write"]);
        assert!(kiro.wider.iter().any(|d| d == "every write tool"));
        // Kiro names its tools its own way.
        let command = doc["hooks"][0]["action"]["command"].as_str().unwrap();
        assert!(command.contains(" hook run --from kiro --to claude -- "));
        assert!(!kiro.dropped.iter().any(|d| d.ends_with("context")));
        let copilot = render(&hook(), "Claude Code", "GitHub Copilot", "guard", None)?;
        let doc: Value = serde_json::from_str(copilot.file.as_deref().unwrap())?;
        assert_eq!(doc["hooks"]["PreToolUse"][0]["timeoutSec"], 5);
        assert!(
            !doc["hooks"]["PreToolUse"][0]["bash"]
                .as_str()
                .unwrap()
                .contains("hook run")
        );
        assert!(copilot.dropped.iter().any(|d| d == "SessionStart context"));
        let grok = render(&hook(), "Claude Code", "Grok", "guard", None)?;
        let file = grok.file.unwrap();
        assert!(file.contains("--from grok --to claude"));
        // Grok would skip the hook over a variable that it doesn't know.
        assert!(!file.contains("${"));
        assert!(grok.dropped.iter().any(|d| d == "SessionStart context"));
        let antigravity = render(&hook(), "Claude Code", "Antigravity", "guard", None)?;
        assert_eq!(antigravity.entries[0].key, "guard");
        assert_eq!(
            antigravity.entries[0].value["PreToolUse"][0]["matcher"],
            "run_command|edit_file"
        );
        assert!(antigravity.entries[0].value["SessionStart"][0]["command"].is_string());
        Ok(())
    }

    #[test]
    fn codex_finds_the_project_folder() -> Result<()> {
        let mut hook = hook();
        hook.bindings[0].command =
            "\"$CLAUDE_PROJECT_DIR\"/.claude/hooks/a.sh ${CLAUDE_PROJECT_DIR}/b $CLAUDE_PROJECT_DIRS".into();
        let out = render(&hook, "Claude Code", "Codex", "guard", None)?;
        assert_eq!(
            out.entries[0].value["hooks"][0]["command"],
            "\"${CLAUDE_PROJECT_DIR:-$PWD}\"/.claude/hooks/a.sh ${CLAUDE_PROJECT_DIR:-$PWD}/b $CLAUDE_PROJECT_DIRS"
        );
        let same = render(&hook, "Codex", "Codex", "guard", None)?;
        assert_eq!(
            same.entries[0].value["hooks"][0]["command"],
            hook.bindings[0].command.as_str()
        );
        Ok(())
    }

    #[test]
    fn untranslatable_matchers_and_events_block() {
        let only = Hook {
            dialect: Dialect::Claude,
            bindings: vec![binding("PreToolUse", Some("Notebook.*"))],
        };
        let error = render(&only, "Claude Code", "Gemini CLI", "x", None)
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains("cannot match this pattern"), "{error}");
        let cursor = Hook {
            dialect: Dialect::Cursor,
            ..only
        };
        assert!(render(&cursor, "Cursor", "Claude Code", "x", None).is_err());
    }
}
