//! Find hooks in every harness's files. A file lists one hook per command,
//! with each event that runs it. A library keeps one hook per file.
use super::{Binding, Dialect, Hook, canonical_event, canonical_matcher, command_name, unwrap};
use crate::inventory::{Inventory, Resource, parse_config, read_text};
use anyhow::{Context, Result, bail};
use serde_json::{Map, Value};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, PartialEq)]
enum Format {
    /// `{"hooks": {Event: [{matcher, hooks: [handler]}]}}`, also in TOML.
    Nested,
    /// `{"hooks": {Event: [handler with matcher]}}`.
    Flat,
    /// `{"hooks": [{name, trigger, matcher, action, timeout}]}`.
    Kiro,
    /// `{name: {Event: [...]}}`.
    Antigravity,
}

struct Source {
    home: &'static str,
    project: &'static str,
    harness: &'static str,
    format: Format,
    /// A folder of hook files rather than one file.
    folder: bool,
}

const SOURCES: &[Source] = &[
    Source {
        home: ".claude/settings.json",
        project: ".claude/settings.json",
        harness: "Claude Code",
        format: Format::Nested,
        folder: false,
    },
    Source {
        home: "",
        project: ".claude/settings.local.json",
        harness: "Claude Code",
        format: Format::Nested,
        folder: false,
    },
    Source {
        home: ".codex/hooks.json",
        project: ".codex/hooks.json",
        harness: "Codex",
        format: Format::Nested,
        folder: false,
    },
    Source {
        home: ".codex/config.toml",
        project: ".codex/config.toml",
        harness: "Codex",
        format: Format::Nested,
        folder: false,
    },
    Source {
        home: ".gemini/settings.json",
        project: ".gemini/settings.json",
        harness: "Gemini CLI",
        format: Format::Nested,
        folder: false,
    },
    Source {
        home: ".gemini/config/hooks.json",
        project: ".agents/hooks.json",
        harness: "Antigravity",
        format: Format::Antigravity,
        folder: false,
    },
    Source {
        home: ".copilot/hooks",
        project: ".github/hooks",
        harness: "GitHub Copilot",
        format: Format::Flat,
        folder: true,
    },
    Source {
        home: ".copilot/settings.json",
        project: ".github/copilot/settings.json",
        harness: "GitHub Copilot",
        format: Format::Flat,
        folder: false,
    },
    Source {
        home: ".grok/hooks",
        project: ".grok/hooks",
        harness: "Grok",
        format: Format::Nested,
        folder: true,
    },
    Source {
        home: ".kiro/hooks",
        project: ".kiro/hooks",
        harness: "Kiro",
        format: Format::Kiro,
        folder: true,
    },
    Source {
        home: ".cursor/hooks.json",
        project: ".cursor/hooks.json",
        harness: "Cursor",
        format: Format::Flat,
        folder: false,
    },
];

/// Harnesses that run a hook file where it is. The first owns it.
pub(crate) fn readers(harness: &'static str, path: &Path, project: bool) -> Vec<&'static str> {
    let mut readers = vec![harness];
    match harness {
        "Claude Code" => {
            readers.extend(["Cursor", "Grok"]);
            if project {
                readers.push("GitHub Copilot")
            }
        }
        "Cursor" if path.ends_with(".cursor/hooks.json") => readers.push("Grok"),
        _ => (),
    }
    readers
}

fn dialect_of(harness: &str) -> Dialect {
    match harness {
        "Cursor" => Dialect::Cursor,
        other => super::dialect(other).unwrap_or(Dialect::Claude),
    }
}

/// Bindings grouped by the script they run, in file order. Antigravity
/// groups them under names of its own.
#[derive(Default)]
struct Commands {
    order: Vec<String>,
    hooks: BTreeMap<String, (Hook, Option<String>)>,
    by_name: bool,
}

impl Commands {
    fn add(&mut self, harness: &str, mut binding: Binding, name: Option<&str>) {
        let mut dialect = dialect_of(harness);
        if let Some((inner, command)) = unwrap(&binding.command) {
            dialect = inner;
            binding.command = command;
        }
        if harness == "GitHub Copilot" && binding.local {
            dialect = Dialect::Copilot;
        }
        let key = match name {
            Some(name) if self.by_name => name.to_owned(),
            _ => command_name(&binding.command),
        };
        let entry = self.hooks.entry(key.clone()).or_insert_with(|| {
            self.order.push(key);
            (
                Hook {
                    dialect,
                    bindings: vec![],
                },
                name.map(String::from),
            )
        });
        // A command bound to both of Copilot's event styles keeps the portable one.
        if entry.0.dialect == Dialect::Copilot && dialect == Dialect::Claude {
            entry.0.dialect = Dialect::Claude
        }
        entry.0.bindings.push(binding);
    }
}

fn seconds(value: &Value, millis: bool) -> Option<u64> {
    let n = value.as_f64().filter(|n| *n > 0.0)?;
    Some(if millis {
        (n / 1000.0).ceil() as u64
    } else {
        n.ceil() as u64
    })
}

/// A command handler's binding and the name its harness gives it, or None
/// for other handler types.
fn handler(
    harness: &'static str,
    event: &str,
    matcher: Option<&str>,
    value: &Value,
) -> Option<(Binding, Option<String>)> {
    let map = value.as_object()?;
    if map.get("type").is_some_and(|t| t != "command") {
        return None;
    }
    let command = ["command", "bash"]
        .iter()
        .find_map(|key| map.get(*key)?.as_str())?
        .trim();
    if command.is_empty() {
        return None;
    }
    // Copilot and Cursor's camelCase events stay with them.
    let local_event = matches!(harness, "GitHub Copilot" | "Cursor")
        && event.starts_with(|c: char| c.is_ascii_lowercase());
    let (matcher, local_matcher) = canonical_matcher(harness, matcher);
    let millis = harness == "Gemini CLI";
    let timeout = ["timeout", "timeoutSec"]
        .iter()
        .find_map(|key| seconds(map.get(*key)?, millis && *key == "timeout"));
    let extra = map
        .iter()
        .filter(|(key, _)| {
            !matches!(
                key.as_str(),
                "type" | "command" | "bash" | "timeout" | "timeoutSec" | "matcher" | "name"
            ) && !(harness == "Gemini CLI" && *key == "description")
        })
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect::<Map<_, _>>();
    let name = map
        .get("name")
        .and_then(Value::as_str)
        .filter(|_| harness == "Gemini CLI")
        .map(String::from);
    let binding = Binding {
        event: canonical_event(harness, event),
        matcher,
        command: command.into(),
        timeout,
        local: local_event || local_matcher,
        extra,
    };
    Some((binding, name))
}

fn parse(harness: &'static str, format: Format, doc: &Value) -> Result<Commands> {
    let mut found = Commands {
        by_name: format == Format::Antigravity,
        ..Default::default()
    };
    let events = |value: &Value| -> Result<Vec<(String, Value)>> {
        match value {
            Value::Null => Ok(vec![]),
            Value::Object(map) => Ok(map
                .iter()
                .filter(|(_, v)| v.is_array())
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect()),
            _ => bail!("Expected hooks to be an object"),
        }
    };
    // Nested groups hold handlers. Flat lists are the handlers.
    let handlers = |found: &mut Commands, event: &str, item: &Value, name: Option<&str>| {
        let matcher = item.get("matcher").and_then(Value::as_str);
        let list = match item.get("hooks").and_then(Value::as_array) {
            Some(list) => list.clone(),
            None => vec![item.clone()],
        };
        for value in &list {
            if let Some((binding, own)) = handler(harness, event, matcher, value) {
                found.add(harness, binding, own.as_deref().or(name))
            }
        }
    };
    match format {
        Format::Nested | Format::Flat => {
            for (event, list) in events(&doc["hooks"])? {
                for item in list.as_array().into_iter().flatten() {
                    handlers(&mut found, &event, item, None)
                }
            }
        }
        Format::Kiro => {
            for item in doc["hooks"].as_array().into_iter().flatten() {
                if item.get("enabled") == Some(&Value::Bool(false)) {
                    continue;
                }
                let (Some(trigger), Some(action)) = (item["trigger"].as_str(), item.get("action"))
                else {
                    continue;
                };
                let mut value = action.clone();
                if let (Some(timeout), Some(map)) = (item.get("timeout"), value.as_object_mut()) {
                    map.insert("timeout".into(), timeout.clone());
                }
                if let (Some(matcher), Some(map)) = (item.get("matcher"), value.as_object_mut()) {
                    map.insert("matcher".into(), matcher.clone());
                }
                handlers(&mut found, trigger, &value, item["name"].as_str())
            }
        }
        Format::Antigravity => {
            for (name, entry) in doc.as_object().into_iter().flatten() {
                if entry.get("enabled") == Some(&Value::Bool(false)) {
                    continue;
                }
                for (event, list) in events(entry)? {
                    for item in list.as_array().into_iter().flatten() {
                        handlers(&mut found, &event, item, Some(name))
                    }
                }
            }
        }
    }
    Ok(found)
}

/// Valid resource names, unique within one file.
fn unique(base: &str, taken: &mut Vec<String>) -> String {
    let base = super::clean_name(base);
    let mut name = base.clone();
    let mut n = 2;
    while taken.contains(&name) {
        name = format!("{base}-{n}");
        n += 1;
    }
    taken.push(name.clone());
    name
}

fn push(
    inv: &mut Inventory,
    path: &Path,
    name: String,
    hook: Hook,
    readers: Vec<&'static str>,
    scope: &str,
) {
    inv.items.push(Resource {
        links: vec![],
        locations: BTreeMap::new(),
        id: format!("hook:{}#{name}", path.display()),
        description: hook.describe(),
        name,
        kind: "Hook",
        path: path.to_owned(),
        readers,
        scope: scope.into(),
        server: None,
        hook: Some(hook),
    });
}

pub fn discover(inv: &mut Inventory, catalog: &crate::Catalog, root: &Path, project: bool) {
    let scope = if project { "Project" } else { "Home" };
    for source in SOURCES {
        let rel = if project { source.project } else { source.home };
        if rel.is_empty() {
            continue;
        }
        let path = catalog.resolve_path(root, project, rel);
        if !path.exists() {
            continue;
        }
        let reason = if !source.folder {
            inv.follow(catalog, &path).err().map(|e| e.to_string())
        } else if path.canonicalize().ok().as_ref() != Some(&path) {
            Some(crate::inventory::LINKED.into())
        } else {
            None
        };
        if let Some(reason) = reason {
            inv.warnings.push(format!("{} · {reason}", path.display()));
            continue;
        }
        let files: Vec<PathBuf> = if source.folder {
            let Ok(entries) = fs::read_dir(&path) else {
                continue;
            };
            let mut files = entries
                .take(3000)
                .flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
                .map(|e| e.path())
                .collect::<Vec<_>>();
            files.sort();
            files
        } else if path.is_file() {
            vec![path.clone()]
        } else {
            continue;
        };
        for file in files {
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            if source.harness == "Kiro" && name.ends_with(".kiro.hook") {
                inv.items.push(Resource {
                    links: vec![],
                    locations: BTreeMap::new(),
                    id: format!("native:{}", file.display()),
                    name: name.to_string(),
                    kind: "Hook",
                    readers: vec!["Kiro"],
                    scope: scope.into(),
                    description:
                        "Kiro IDE hook. It asks Kiro's agent to act, so only Kiro runs it.".into(),
                    path: file,
                    server: None,
                    hook: None,
                });
                continue;
            }
            if source.folder && file.extension().is_none_or(|e| e != "json") {
                continue;
            }
            let found = match parse_config(&file)
                .and_then(|doc| parse(source.harness, source.format, &doc))
            {
                Ok(found) => found,
                Err(e) => {
                    inv.warnings.push(format!("{} · {e}", file.display()));
                    continue;
                }
            };
            let readers = readers(source.harness, &file, project);
            let single = source.folder && found.order.len() == 1;
            let mut taken = vec![];
            for key in &found.order {
                let (hook, preferred) = found.hooks[key].clone();
                let base = if single {
                    file.file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string()
                } else {
                    preferred.unwrap_or_else(|| key.clone())
                };
                let name = unique(&base, &mut taken);
                push(inv, &file, name, hook, readers.clone(), scope);
            }
        }
    }
}

/// Read a library hook file: Claude Code's format, as in a plugin's
/// `hooks/hooks.json`.
pub fn parse_library(text: &str) -> Result<Hook> {
    crate::mcp::unique_json(text)?;
    let doc: Value = jsonc_parser::parse_to_serde_value(text, &Default::default())
        .ok()
        .flatten()
        .context("Invalid JSON")?;
    let hooks = doc
        .get("hooks")
        .filter(|h| h.is_object())
        .context("Expected a hooks object in Claude Code's format")?;
    let found = parse(
        "Claude Code",
        Format::Nested,
        &serde_json::json!({"hooks":hooks}),
    )?;
    let bindings = found
        .order
        .iter()
        .flat_map(|command| found.hooks[command].0.bindings.clone())
        .collect::<Vec<_>>();
    anyhow::ensure!(!bindings.is_empty(), "No command hooks in this file");
    Ok(Hook {
        dialect: Dialect::Claude,
        bindings,
    })
}

/// Hook files in a library folder: `hooks/NAME.json`.
pub fn library_hooks(root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(root.join("hooks")) else {
        return vec![];
    };
    let mut files = entries
        .take(3000)
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect::<Vec<_>>();
    files.sort();
    files
}

pub fn discover_library(inv: &mut Inventory, root: &Path) {
    let folder = root.join("hooks");
    if root.join("SKILL.md").exists() || !folder.is_dir() {
        return;
    }
    if folder.canonicalize().ok().as_ref() != Some(&folder) {
        inv.warnings.push(format!(
            "{} · {}",
            folder.display(),
            crate::inventory::LINKED
        ));
        return;
    }
    for file in library_hooks(root) {
        let name = file
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        match read_text(&file).and_then(|text| parse_library(&text)) {
            Ok(hook) => push(
                inv,
                &file,
                name,
                hook,
                vec![crate::native::LIBRARY_READER],
                "Source",
            ),
            Err(e) => inv.warnings.push(format!("{} · {e}", file.display())),
        }
    }
}

/// Every command in a set of written entries, as written by RigRune and as
/// discovery reads it back.
pub fn commands(entries: &[super::Entry]) -> Vec<String> {
    fn walk(value: &Value, out: &mut Vec<String>) {
        match value {
            Value::Object(map) => {
                for (key, v) in map {
                    if matches!(key.as_str(), "command" | "bash")
                        && let Some(s) = v.as_str()
                    {
                        out.push(s.to_owned());
                        if let Some((_, inner)) = unwrap(s) {
                            out.push(inner)
                        }
                    } else {
                        walk(v, out)
                    }
                }
            }
            Value::Array(list) => list.iter().for_each(|v| walk(v, out)),
            _ => (),
        }
    }
    let mut out = vec![];
    for entry in entries {
        walk(&entry.value, &mut out)
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn hooks(harness: &'static str, format: Format, doc: Value) -> Vec<Hook> {
        let found = parse(harness, format, &doc).unwrap();
        found
            .order
            .iter()
            .map(|c| found.hooks[c].0.clone())
            .collect()
    }

    #[test]
    fn commands_group_their_events() {
        let doc = json!({"hooks":{
            "PreToolUse":[{"matcher":"Bash","hooks":[{"type":"command","command":"guard.sh","timeout":5,"statusMessage":"Checking"}]}],
            "Stop":[{"hooks":[{"type":"command","command":"guard.sh"},{"type":"prompt","prompt":"x"}]}],
            "PostToolUse":[{"matcher":"Edit","hooks":[{"type":"command","command":"fmt.sh"}]}]
        }});
        let found = hooks("Claude Code", Format::Nested, doc);
        assert_eq!(found.len(), 2);
        let guard = &found
            .iter()
            .find(|h| h.bindings[0].command == "guard.sh")
            .unwrap();
        assert_eq!(guard.bindings.len(), 2);
        assert_eq!(guard.bindings[0].timeout, Some(5));
        assert_eq!(guard.bindings[0].extra["statusMessage"], "Checking");
    }

    #[test]
    fn each_format_reads_into_claude_terms() {
        let gemini = hooks(
            "Gemini CLI",
            Format::Nested,
            json!({"hooks":{"BeforeTool":[{"matcher":"run_shell_command","hooks":[{"type":"command","command":"g.sh","timeout":1500,"name":"guard"}]}]}}),
        );
        let b = &gemini[0].bindings[0];
        assert_eq!(
            (
                b.event.as_str(),
                b.matcher.as_deref(),
                b.timeout,
                gemini[0].dialect
            ),
            ("PreToolUse", Some("Bash"), Some(2), Dialect::Gemini)
        );
        let kiro = hooks(
            "Kiro",
            Format::Kiro,
            json!({"version":"v1","hooks":[
                {"name":"lint","trigger":"PostToolUse","matcher":"write","action":{"type":"command","command":"lint.sh"},"timeout":30},
                {"name":"off","trigger":"Stop","action":{"type":"command","command":"off.sh"},"enabled":false}
            ]}),
        );
        assert_eq!((kiro.len(), kiro[0].dialect), (1, Dialect::Kiro));
        assert_eq!(
            kiro[0].bindings[0].matcher.as_deref(),
            Some("Write|Edit|MultiEdit|NotebookEdit")
        );
        let copilot = hooks(
            "GitHub Copilot",
            Format::Flat,
            json!({"version":1,"hooks":{
                "PreToolUse":[{"type":"command","bash":"c.sh","timeoutSec":10,"matcher":"Bash"}],
                "subagentStart":[{"type":"command","bash":"c.sh"}],
                "agentStop":[{"type":"command","bash":"own.sh"}]
            }}),
        );
        assert_eq!(copilot[0].dialect, Dialect::Claude);
        assert!(copilot[0].bindings.iter().any(|b| b.local));
        assert_eq!(copilot[1].dialect, Dialect::Copilot);
        let antigravity = hooks(
            "Antigravity",
            Format::Antigravity,
            json!({"guard":{"PreToolUse":[{"matcher":"run_command","hooks":[{"type":"command","command":"a.sh"}]}],"SessionStart":[{"type":"command","command":"a.sh"}]}}),
        );
        assert_eq!(antigravity[0].bindings.len(), 2);
        assert_eq!(antigravity[0].bindings[0].matcher.as_deref(), Some("Bash"));
    }
}
