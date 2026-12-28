//! Hooks: commands a harness runs on events such as a tool call or the end of
//! a turn. Each harness keeps them in its own format. RigRune reads every
//! format into one model in Claude Code's terms, then writes each back out.
mod adapter;
mod discover;
pub(crate) use discover::readers as file_readers;
mod patch;
mod render;

pub use adapter::run;
pub(crate) use discover::{commands, discover, discover_library, parse_library};
pub(crate) use patch::{Entry, contains, empty, input, insert, remove};
pub(crate) use render::{Destination, Rendered, destination, patched, render};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// `item` written for `to`. Library hooks find their scripts in the library.
pub fn render_item(item: &crate::inventory::Resource, to: &str) -> anyhow::Result<Rendered> {
    use anyhow::Context;
    let hook = item
        .hook
        .as_ref()
        .context("This hook runs only where it is")?;
    let root = (item.readers.first() == Some(&crate::native::LIBRARY_READER))
        .then(|| item.path.parent().and_then(std::path::Path::parent))
        .flatten();
    render(hook, crate::native::owner(item), to, &item.name, root)
}

/// A hook as a file in Claude Code's format, for sharing.
pub fn export(item: &crate::inventory::Resource) -> anyhow::Result<String> {
    if item.readers.first() == Some(&crate::native::LIBRARY_READER) {
        return crate::inventory::read_text(&item.path);
    }
    anyhow::ensure!(
        crate::native::owner(item) == "Claude Code",
        "Only hooks in Claude Code's settings or a library folder can be shared"
    );
    let mut events = Map::new();
    for entry in render_item(item, "Claude Code")?.entries {
        if let Value::Array(list) = events.entry(entry.key).or_insert(Value::Array(vec![])) {
            list.push(entry.value)
        }
    }
    Ok(serde_json::to_string_pretty(&serde_json::json!({ "hooks": events }))? + "\n")
}

/// Call `visit` with every command in a hooks object.
pub(crate) fn each(value: &Value, visit: &mut impl FnMut(&str)) {
    match value {
        Value::Object(map) => {
            for (key, value) in map {
                match value.as_str() {
                    Some(command) if key == "command" => visit(command),
                    _ => each(value, visit),
                }
            }
        }
        Value::Array(list) => list.iter().for_each(|value| each(value, visit)),
        _ => (),
    }
}

/// Change every command in a hooks object.
pub(crate) fn rewrite(value: &mut Value, change: &impl Fn(&str) -> String) {
    match value {
        Value::Object(map) => {
            for (key, value) in map.iter_mut() {
                match value.as_str() {
                    Some(command) if key == "command" => *value = Value::String(change(command)),
                    _ => rewrite(value, change),
                }
            }
        }
        Value::Array(list) => list.iter_mut().for_each(|value| rewrite(value, change)),
        _ => (),
    }
}

pub(crate) const PLUGIN_ROOT: &str = "CLAUDE_PLUGIN_ROOT";

/// Where a command names a file in its plugin's folder, as in
/// `"${CLAUDE_PLUGIN_ROOT}"/hooks/run.sh`: the slash after the folder.
fn plugin_slashes(command: &str) -> impl Iterator<Item = usize> {
    command.match_indices(PLUGIN_ROOT).filter_map(|(at, _)| {
        let rest = &command[at + PLUGIN_ROOT.len()..];
        let path = rest.trim_start_matches(['}', '"', '\'']);
        path.starts_with('/').then(|| command.len() - path.len())
    })
}

/// Leave out what a command falls back to without its plugin's folder, as in
/// `${CLAUDE_PLUGIN_ROOT:-.}/run.sh`. A library hook always has the folder.
pub(crate) fn no_fallback(command: &str) -> String {
    let start = format!("${{{PLUGIN_ROOT}:-");
    let mut out = command.to_owned();
    while let Some(at) = out.find(&start) {
        let Some(end) = out[at..].find('}') else {
            break;
        };
        out.replace_range(at + start.len() - 2..at + end, "");
    }
    out
}

/// The files a plugin's command names, relative to the plugin's folder.
pub(crate) fn plugin_files(command: &str) -> impl Iterator<Item = &str> {
    plugin_slashes(command).filter_map(|slash| {
        let path = &command[slash + 1..];
        let end = path.find(|c: char| c.is_whitespace() || "\"'`;&|<>()$\\".contains(c));
        let path = path[..end.unwrap_or(path.len())].trim_end_matches('/');
        // `/*` and a folder on its own name no file.
        (!path.is_empty() && !path.contains('*')).then_some(path)
    })
}

/// Whether a command reads its plugin's folder from the environment, as in
/// `node -e "require(process.env.CLAUDE_PLUGIN_ROOT + …)" hooks/run.js`.
fn reads_folder(command: &str) -> bool {
    command
        .match_indices(PLUGIN_ROOT)
        .any(|(at, _)| !command[..at].ends_with(['$', '{']))
}

/// Words that may be files in the plugin's folder, when the command puts the
/// two together itself.
pub(crate) fn loose_files(command: &str) -> impl Iterator<Item = &str> {
    let words = reads_folder(command).then(|| command.split_whitespace());
    let words = words.into_iter().flatten();
    words.map(|word| word.trim_matches(['"', '\'']).trim_start_matches("./"))
}

/// Whether a command is only one, so that setting a variable before it works.
fn single(command: &str) -> bool {
    let mut quote = None;
    let mut chars = command.chars();
    while let Some(c) = chars.next() {
        match quote {
            Some(end) if c == end => quote = None,
            Some('"') | None if c == '\\' => _ = chars.next(),
            Some(_) => (),
            None if c == '"' || c == '\'' => quote = Some(c),
            None if ";&|()`\n".contains(c) => return false,
            None => (),
        }
    }
    true
}

/// Point a plugin's command at the scripts the library keeps in
/// `hooks/NAME/`. A script that looks for the plugin itself finds that folder.
pub(crate) fn replant(command: &str, name: &str, reads_root: bool) -> String {
    let mut out = command.to_owned();
    for slash in plugin_slashes(command)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        out.insert_str(slash, &format!("/hooks/{name}"));
    }
    if (reads_root && out != command || reads_folder(command)) && single(command) {
        out = format!("{PLUGIN_ROOT}=\"${{{PLUGIN_ROOT}}}/hooks/{name}\" {out}");
    }
    out
}

/// Point a command at scripts moved into a library hook's folder. Each move
/// is the path a hook catalog installs a script to, then its new path.
pub(crate) fn relocate(command: &str, moves: &[(String, String)]) -> String {
    let mut out = command.to_owned();
    for (destination, target) in moves {
        let (prefixes, rest): (&[&str], &str) = match destination.strip_prefix("~/") {
            Some(rest) => (
                &["\"$HOME\"/", "\"${HOME}\"/", "${HOME}/", "$HOME/", "~/"],
                rest,
            ),
            None => (
                &[
                    "\"$CLAUDE_PROJECT_DIR\"/",
                    "\"${CLAUDE_PROJECT_DIR}\"/",
                    "${CLAUDE_PROJECT_DIR}/",
                    "$CLAUDE_PROJECT_DIR/",
                    "./",
                ],
                destination.trim_start_matches("./"),
            ),
        };
        for prefix in prefixes {
            out = out.replace(&format!("{prefix}{rest}"), target);
        }
        // A bare relative path, as its own word.
        if !destination.starts_with("~/") {
            let mut result = String::new();
            let mut tail = out.as_str();
            while let Some(at) = tail.find(rest) {
                let before = tail[..at].chars().last().or_else(|| result.chars().last());
                result.push_str(&tail[..at]);
                if before.is_none_or(|c| c.is_whitespace() || "\"'=".contains(c)) {
                    result.push_str(target);
                } else {
                    result.push_str(rest);
                }
                tail = &tail[at + rest.len()..];
            }
            result.push_str(tail);
            out = result;
        }
    }
    out
}

/// Harnesses that run a discovered hook from its own file, the owner first.
/// Library hooks run nowhere until deployed.
pub fn readers(item: &crate::inventory::Resource) -> Vec<&'static str> {
    if item.readers.first() == Some(&crate::native::LIBRARY_READER) {
        return vec![];
    }
    discover::readers(
        crate::native::owner(item),
        &item.path,
        item.scope == "Project",
    )
}

/// The JSON a command reads on stdin and writes on stdout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Dialect {
    /// Claude Code. Codex and Copilot's Claude-style events send the same.
    Claude,
    Gemini,
    Grok,
    Antigravity,
    /// Claude Code's fields with Kiro's own tool names.
    Kiro,
    /// Copilot's own camelCase events. Only Copilot runs these.
    Copilot,
    /// Only Cursor runs hooks in its own file.
    Cursor,
}

impl Dialect {
    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Gemini => "gemini",
            Self::Grok => "grok",
            Self::Antigravity => "antigravity",
            Self::Kiro => "kiro",
            Self::Copilot => "copilot",
            Self::Cursor => "cursor",
        }
    }
}

/// The dialect a harness speaks to the commands it runs.
pub fn dialect(harness: &str) -> Option<Dialect> {
    Some(match harness {
        "Claude Code" | "Codex" | "GitHub Copilot" => Dialect::Claude,
        "Gemini CLI" => Dialect::Gemini,
        "Kiro" => Dialect::Kiro,
        "Grok" => Dialect::Grok,
        "Antigravity" => Dialect::Antigravity,
        _ => return None,
    })
}

/// One or more commands with the events that run them.
#[derive(Clone, Debug, PartialEq)]
pub struct Hook {
    pub dialect: Dialect,
    pub bindings: Vec<Binding>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Binding {
    /// Claude Code's name for the event, or the source's own name when Claude
    /// Code has no such event.
    pub event: String,
    /// A matcher in Claude Code's tool names. None runs on every occurrence.
    pub matcher: Option<String>,
    pub command: String,
    /// Seconds.
    pub timeout: Option<u64>,
    /// The event or matcher has meaning only in the harness it came from.
    pub local: bool,
    /// Other handler settings, as the source wrote them.
    pub extra: Map<String, Value>,
}

impl Hook {
    pub fn commands(&self) -> Vec<&str> {
        let mut seen = Vec::new();
        for binding in &self.bindings {
            if !seen.contains(&binding.command.as_str()) {
                seen.push(&binding.command);
            }
        }
        seen
    }

    /// The events and what runs on them, in a sentence.
    pub fn describe(&self) -> String {
        let mut events: Vec<String> = Vec::new();
        for binding in &self.bindings {
            let text = match &binding.matcher {
                Some(m) => format!("{} on {}", binding.event, m.replace('|', ", ")),
                None => binding.event.clone(),
            };
            if !events.contains(&text) {
                events.push(text);
            }
        }
        let commands = self.commands();
        let mut command: String = commands.first().copied().unwrap_or_default().to_owned();
        if command.chars().count() > 160 {
            command = command.chars().take(159).collect::<String>() + "…";
        }
        let more = match commands.len() {
            0 | 1 => String::new(),
            n => format!(" and {} more", n - 1),
        };
        let mut list = events.join("; ");
        if list.chars().count() > 240 {
            list = list.chars().take(239).collect::<String>() + "…";
        }
        format!("Runs on {list}. Command: {command}{more}")
    }
}

/// Events whose matcher names a tool.
const TOOL_EVENTS: [&str; 5] = [
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "PermissionRequest",
    "PermissionDenied",
];

fn tool_event(event: &str) -> bool {
    TOOL_EVENTS.contains(&event)
}

const CLAUDE_EVENTS: &[&str] = &[
    "SessionStart",
    "Setup",
    "UserPromptSubmit",
    "PreToolUse",
    "PermissionRequest",
    "PermissionDenied",
    "PostToolUse",
    "PostToolUseFailure",
    "PostToolBatch",
    "Notification",
    "SubagentStart",
    "SubagentStop",
    "TaskCreated",
    "TaskCompleted",
    "TeammateIdle",
    "Stop",
    "StopFailure",
    "PreCompact",
    "PostCompact",
    "InstructionsLoaded",
    "ConfigChange",
    "CwdChanged",
    "FileChanged",
    "WorktreeCreate",
    "WorktreeRemove",
    "Elicitation",
    "ElicitationResult",
    "SessionEnd",
];
const CODEX_EVENTS: &[&str] = &[
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PermissionRequest",
    "PostToolUse",
    "PreCompact",
    "PostCompact",
    "SubagentStart",
    "SubagentStop",
    "Stop",
    "SessionEnd",
    "PreModelRequest",
    "PostModelRequest",
    "Interrupt",
];
const GROK_EVENTS: &[&str] = &[
    "SessionStart",
    "SessionEnd",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "PermissionDenied",
    "Stop",
    "StopFailure",
    "Notification",
    "SubagentStart",
    "SubagentStop",
    "PreCompact",
    "PostCompact",
];
/// Copilot's Claude-style event names. Its camelCase events are its own.
const COPILOT_EVENTS: &[&str] = &[
    "SessionStart",
    "SessionEnd",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "PermissionRequest",
    "Stop",
    "SubagentStop",
    "PreCompact",
];
const KIRO_EVENTS: &[&str] = &[
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PermissionRequest",
    "Stop",
    "SubagentStop",
    "PreCompact",
    "PostCompact",
    "SessionEnd",
];
/// Claude Code's name, then Gemini CLI's.
const GEMINI_EVENTS: &[(&str, &str)] = &[
    ("SessionStart", "SessionStart"),
    ("SessionEnd", "SessionEnd"),
    ("UserPromptSubmit", "BeforeAgent"),
    ("Stop", "AfterAgent"),
    ("PreToolUse", "BeforeTool"),
    ("PostToolUse", "AfterTool"),
    ("Notification", "Notification"),
    ("PreCompact", "PreCompress"),
    ("BeforeModel", "BeforeModel"),
    ("AfterModel", "AfterModel"),
    ("BeforeToolSelection", "BeforeToolSelection"),
];
const ANTIGRAVITY_EVENTS: &[(&str, &str)] = &[
    ("SessionStart", "SessionStart"),
    ("PreToolUse", "PreToolUse"),
    ("PostToolUse", "PostToolUse"),
    ("Stop", "Stop"),
    ("PreInvocation", "PreInvocation"),
    ("PostInvocation", "PostInvocation"),
];

/// A harness's name for an event given in Claude Code's terms.
fn native_event(harness: &str, event: &str) -> Option<&'static str> {
    let same = |list: &'static [&'static str]| list.iter().find(|e| **e == event).copied();
    match harness {
        "Claude Code" => same(CLAUDE_EVENTS),
        "Codex" => same(CODEX_EVENTS),
        "Grok" => same(GROK_EVENTS),
        "GitHub Copilot" => same(COPILOT_EVENTS),
        "Kiro" => same(KIRO_EVENTS),
        "Gemini CLI" => GEMINI_EVENTS.iter().find(|e| e.0 == event).map(|e| e.1),
        "Antigravity" => ANTIGRAVITY_EVENTS
            .iter()
            .find(|e| e.0 == event)
            .map(|e| e.1),
        _ => None,
    }
}

/// Claude Code's name for a harness's event, or the event itself.
fn canonical_event(harness: &str, event: &str) -> String {
    let table = match harness {
        "Gemini CLI" => GEMINI_EVENTS,
        "Antigravity" => ANTIGRAVITY_EVENTS,
        "Kiro" if event == "agentSpawn" => return "SessionStart".into(),
        _ => return event.into(),
    };
    table
        .iter()
        .find(|e| e.1 == event)
        .map_or(event, |e| e.0)
        .into()
}

/// Claude Code's tool names and each harness's equivalents.
const GEMINI_TOOLS: &[(&str, &str)] = &[
    ("Bash", "run_shell_command"),
    ("Read", "read_file"),
    ("Write", "write_file"),
    ("Edit", "replace"),
    ("MultiEdit", "replace"),
    ("Glob", "glob"),
    ("Grep", "search_file_content"),
    ("WebFetch", "web_fetch"),
    ("WebSearch", "google_web_search"),
    ("LS", "list_directory"),
    ("TodoWrite", "write_todos"),
];
const ANTIGRAVITY_TOOLS: &[(&str, &str)] = &[
    ("Bash", "run_command"),
    ("Read", "read_file"),
    ("Write", "write_file"),
    ("Edit", "edit_file"),
    ("MultiEdit", "edit_file"),
    ("WebSearch", "search_web"),
    ("Task", "invoke_subagent"),
    ("Agent", "invoke_subagent"),
];
/// Kiro matches categories of tools.
const KIRO_TOOLS: &[(&str, &str)] = &[
    ("Bash", "shell"),
    ("Read", "read"),
    ("Glob", "read"),
    ("Grep", "read"),
    ("LS", "read"),
    ("Write", "write"),
    ("Edit", "write"),
    ("MultiEdit", "write"),
    ("NotebookEdit", "write"),
    ("WebFetch", "web"),
    ("WebSearch", "web"),
    ("Task", "subagent"),
    ("Agent", "subagent"),
];

fn tools(harness: &str) -> Option<&'static [(&'static str, &'static str)]> {
    match harness {
        "Gemini CLI" => Some(GEMINI_TOOLS),
        "Antigravity" => Some(ANTIGRAVITY_TOOLS),
        "Kiro" => Some(KIRO_TOOLS),
        _ => None,
    }
}

/// A matcher as a list of plain tool names, or None for a pattern.
fn names(matcher: &str) -> Option<Vec<&str>> {
    matcher
        .split('|')
        .map(str::trim)
        .map(|token| {
            let plain = |s: &str| {
                !s.is_empty()
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            };
            let mcp = token.strip_prefix("mcp__").is_some_and(|rest| {
                let (server, tool) = rest.split_once("__").unwrap_or((rest, ".*"));
                plain(server) && (tool == ".*" || tool == "*" || plain(tool))
            });
            (plain(token) || mcp).then_some(token)
        })
        .collect()
}

/// Matchers that run on everything.
fn every(matcher: &str) -> bool {
    matches!(matcher.trim(), "" | "*" | ".*")
}

/// Read a harness's matcher into Claude Code's tool names. Returns the
/// matcher and whether it stays local to that harness.
fn canonical_matcher(harness: &str, matcher: Option<&str>) -> (Option<String>, bool) {
    let Some(matcher) = matcher.filter(|m| !every(m)) else {
        return (None, false);
    };
    let Some(table) = tools(harness) else {
        return (Some(matcher.into()), false);
    };
    let mut out: Vec<&str> = Vec::new();
    let mut mcp = Vec::new();
    for token in matcher.split('|').map(str::trim) {
        if harness == "Kiro"
            && let Some(server) = token.strip_prefix('@')
        {
            let (server, tool) = server.split_once('/').unwrap_or((server, ".*"));
            mcp.push(format!("mcp__{server}__{tool}"));
            continue;
        }
        let found = table
            .iter()
            .filter(|(_, native)| *native == token)
            .map(|(claude, _)| *claude)
            .collect::<Vec<_>>();
        if found.is_empty() {
            return (Some(matcher.into()), true);
        }
        // Gemini and Antigravity map one name back. Kiro's categories cover several.
        let found = if harness == "Kiro" {
            found
        } else {
            found[..1].to_vec()
        };
        for name in found {
            if !out.contains(&name) {
                out.push(name)
            }
        }
    }
    let mut all = out.into_iter().map(String::from).collect::<Vec<_>>();
    all.extend(mcp);
    (Some(all.join("|")), false)
}

/// A word a shell reads as itself, or the word in single quotes.
pub(crate) fn quote(word: &str) -> String {
    if !word.is_empty()
        && word
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_./=:,@%+-".contains(&b))
    {
        word.into()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

/// Split a command line into words, as a POSIX shell would before expansion.
/// Returns None for constructs it cannot read, such as an open quote.
fn words(line: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();
    let mut word: Option<String> = None;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' | '\n' => {
                if let Some(w) = word.take() {
                    out.push(w)
                }
            }
            '\'' => {
                let w = word.get_or_insert_default();
                loop {
                    match chars.next()? {
                        '\'' => break,
                        c => w.push(c),
                    }
                }
            }
            '"' => {
                let w = word.get_or_insert_default();
                loop {
                    match chars.next()? {
                        '"' => break,
                        '\\' => {
                            let next = chars.next()?;
                            if !matches!(next, '"' | '\\' | '$' | '`') {
                                w.push('\\')
                            }
                            w.push(next)
                        }
                        c => w.push(c),
                    }
                }
            }
            '\\' => word.get_or_insert_default().push(chars.next()?),
            c => word.get_or_insert_default().push(c),
        }
    }
    out.extend(word);
    Some(out)
}

/// The command a RigRune adapter runs, with the dialect that command reads.
/// Commands RigRune wrote are read back as the hook they came from.
pub(crate) fn unwrap(command: &str) -> Option<(Dialect, String)> {
    let words = words(command)?;
    let [exe, hook, run, from, _, to, to_value, dashes, inner] = words.as_slice() else {
        return None;
    };
    // Test and development builds carry a suffix.
    let program = exe.rsplit('/').next()?;
    if !(program == "rigrune" || program.starts_with("rigrune-"))
        || hook != "hook"
        || run != "run"
        || from != "--from"
        || to != "--to"
        || dashes != "--"
    {
        return None;
    }
    let dialect = <Dialect as clap::ValueEnum>::from_str(to_value, false).ok()?;
    Some((dialect, inner.clone()))
}

/// A short name for a command: its script, else the program it runs.
pub(crate) fn command_name(command: &str) -> String {
    const SCRIPTS: [&str; 12] = [
        "sh", "bash", "zsh", "py", "js", "mjs", "cjs", "ts", "rb", "pl", "cmd", "ps1",
    ];
    const RUNNERS: [&str; 22] = [
        "env", "exec", "command", "sh", "bash", "zsh", "node", "python", "python3", "bun", "deno",
        "ruby", "perl", "npx", "uvx", "bunx", "pnpm", "dlx", "uv", "run", "tsx", "cd",
    ];
    let words =
        words(command).unwrap_or_else(|| command.split_whitespace().map(String::from).collect());
    let base = |word: &str| {
        word.trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or("")
            .to_owned()
    };
    let script = words.iter().find_map(|word| {
        let file = base(word);
        let (stem, ext) = file.rsplit_once('.')?;
        SCRIPTS
            .contains(&ext.to_ascii_lowercase().as_str())
            .then(|| stem.to_owned())
    });
    let program = || {
        words
            .iter()
            .filter(|w| !w.starts_with('-') && !w.contains('=') && !w.is_empty())
            .map(|w| {
                let w = w.strip_prefix('@').map_or(w.as_str(), |scoped| {
                    scoped.split_once('/').map_or(scoped, |(_, name)| name)
                });
                base(w.split('@').next().unwrap_or(w))
            })
            .find(|w| !w.is_empty() && !RUNNERS.contains(&w.as_str()))
    };
    clean_name(&script.or_else(program).unwrap_or_default())
}

/// A valid resource name from free text.
pub(crate) fn clean_name(raw: &str) -> String {
    let name = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '-'
            }
        })
        .collect::<String>();
    let name = name
        .trim_matches(['-', '.', '_'])
        .chars()
        .take(64)
        .collect::<String>();
    if name.is_empty() { "hook".into() } else { name }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_come_from_scripts_then_programs() {
        for (command, name) in [
            ("python3 .claude/hooks/change-logger.py", "change-logger"),
            (
                "bash \"$CLAUDE_PROJECT_DIR\"/.claude/hooks/plan-gate.sh",
                "plan-gate",
            ),
            ("npx -y @acme/guard@latest check", "guard"),
            ("FOO=1 node ~/bin/notify.mjs --quiet", "notify"),
            ("/usr/local/bin/orca-hook status", "orca-hook"),
            ("echo done", "echo"),
            ("'unterminated", "unterminated"),
        ] {
            assert_eq!(command_name(command), name, "{command}");
        }
    }

    #[test]
    fn catalog_scripts_move_into_the_library() {
        let moves = [
            (
                ".claude/hooks/gate.sh".to_string(),
                "${CLAUDE_PLUGIN_ROOT}/hooks/gate/gate.sh".to_string(),
            ),
            (
                "~/.claude/scripts/game/start.sh".to_string(),
                "${CLAUDE_PLUGIN_ROOT}/hooks/game/game/start.sh".to_string(),
            ),
        ];
        for (command, expected) in [
            (
                "bash \"$CLAUDE_PROJECT_DIR\"/.claude/hooks/gate.sh",
                "bash ${CLAUDE_PLUGIN_ROOT}/hooks/gate/gate.sh",
            ),
            (
                "bash .claude/hooks/gate.sh",
                "bash ${CLAUDE_PLUGIN_ROOT}/hooks/gate/gate.sh",
            ),
            (
                "bash /srv/.claude/hooks/gate.sh",
                "bash /srv/.claude/hooks/gate.sh",
            ),
            (
                "bash $HOME/.claude/scripts/game/start.sh",
                "bash ${CLAUDE_PLUGIN_ROOT}/hooks/game/game/start.sh",
            ),
        ] {
            assert_eq!(relocate(command, &moves), expected);
        }
    }

    #[test]
    fn adapter_commands_unwrap_to_their_source() {
        let inner = "python3 '/opt/my hooks/check.py' --strict";
        let line = format!(
            "{} hook run --from gemini --to claude -- {}",
            quote("/usr/bin/rigrune"),
            quote(inner)
        );
        assert_eq!(unwrap(&line), Some((Dialect::Claude, inner.into())));
        assert_eq!(
            unwrap("rigrune hook run --from gemini --to nope -- x"),
            None
        );
        assert_eq!(
            unwrap("other hook run --from gemini --to claude -- x"),
            None
        );
    }

    #[test]
    fn matchers_read_back_into_claude_tool_names() {
        assert_eq!(
            canonical_matcher("Gemini CLI", Some("run_shell_command|replace")),
            (Some("Bash|Edit".into()), false)
        );
        assert_eq!(
            canonical_matcher("Kiro", Some("write")),
            (Some("Write|Edit|MultiEdit|NotebookEdit".into()), false)
        );
        assert_eq!(
            canonical_matcher("Kiro", Some("@github/create_issue")),
            (Some("mcp__github__create_issue".into()), false)
        );
        assert_eq!(
            canonical_matcher("Gemini CLI", Some("mcp_github_.*")),
            (Some("mcp_github_.*".into()), true)
        );
        assert_eq!(canonical_matcher("Codex", Some("*")), (None, false));
        assert_eq!(
            names("Edit|mcp__github__.*"),
            Some(vec!["Edit", "mcp__github__.*"])
        );
        assert_eq!(names("Ed.t"), None);
    }
}
