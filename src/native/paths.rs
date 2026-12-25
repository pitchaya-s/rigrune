//! Harness file layout shared by discovery and deployment.
use crate::inventory::{Inventory, Resource};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

type Native = (&'static str, &'static str, &'static str, &'static str);
// Home path, project path, kind, reader. Empty entries have no shared equivalent.
const FILES: &[Native] = &[
    (".grok/config.toml", ".grok/config.toml", "Settings", "Grok"),
    (
        ".claude/settings.json",
        ".claude/settings.json",
        "Settings",
        "Claude Code",
    ),
    ("", ".claude/settings.local.json", "Settings", "Claude Code"),
    ("", ".mcp.json", "Settings", "Claude Code"),
    (
        ".codex/config.toml",
        ".codex/config.toml",
        "Settings",
        "Codex",
    ),
    (
        ".config/opencode/opencode.json",
        "opencode.json",
        "Settings",
        "OpenCode",
    ),
    (
        ".config/opencode/opencode.jsonc",
        "opencode.jsonc",
        "Settings",
        "OpenCode",
    ),
    (
        ".gemini/settings.json",
        ".gemini/settings.json",
        "Settings",
        "Gemini CLI",
    ),
    (
        ".config/kilo/kilo.json",
        "kilo.json",
        "Settings",
        "Kilo Code",
    ),
    (
        ".config/kilo/kilo.jsonc",
        "kilo.jsonc",
        "Settings",
        "Kilo Code",
    ),
    (
        ".kiro/settings/mcp.json",
        ".kiro/settings/mcp.json",
        "Settings",
        "Kiro",
    ),
    (
        ".gemini/config/mcp_config.json",
        "",
        "Settings",
        "Antigravity",
    ),
    (
        ".copilot/mcp-config.json",
        ".github/mcp.json",
        "Settings",
        "GitHub Copilot",
    ),
    ("", ".vscode/mcp.json", "Settings", "Copilot · VS Code"),
    (".cursor/mcp.json", ".cursor/mcp.json", "Settings", "Cursor"),
    (
        ".claude/plugins/installed_plugins.json",
        "",
        "Plugins",
        "Claude Code",
    ),
];
const FOLDERS: &[Native] = &[
    (".claude/agents", ".claude/agents", "Agent", "Claude Code"),
    (".grok/agents", ".grok/agents", "Agent", "Grok"),
    (".grok/rules", ".grok/rules", "Rule", "Grok"),
    (".agents/commands", "", "Command", "Grok"),
    (".codex/agents", ".codex/agents", "Agent", "Codex"),
    (".kiro/agents", ".kiro/agents", "Agent", "Kiro"),
    (
        ".config/opencode/agents",
        ".opencode/agents",
        "Agent",
        "OpenCode",
    ),
    (
        ".copilot/agents",
        ".github/agents",
        "Agent",
        "GitHub Copilot",
    ),
    (".gemini/agents", ".gemini/agents", "Agent", "Gemini CLI"),
    (".cursor/agents", ".cursor/agents", "Agent", "Cursor"),
    (
        ".gemini/config/agents",
        ".agents/agents",
        "Agent",
        "Antigravity",
    ),
    (".config/kilo/agents", ".kilo/agents", "Agent", "Kilo Code"),
    (
        ".claude/commands",
        ".claude/commands",
        "Command",
        "Claude Code",
    ),
    (
        ".gemini/commands",
        ".gemini/commands",
        "Command",
        "Gemini CLI",
    ),
    (
        ".config/opencode/commands",
        ".opencode/commands",
        "Command",
        "OpenCode",
    ),
    (
        ".config/kilo/commands",
        ".kilo/commands",
        "Command",
        "Kilo Code",
    ),
    (".claude/rules", ".claude/rules", "Rule", "Claude Code"),
    (".codex/rules", ".codex/rules", "Rule", "Codex"),
    (".cursor/rules", ".cursor/rules", "Rule", "Cursor"),
    (".kiro/steering", ".kiro/steering", "Rule", "Kiro"),
    ("", ".github/instructions", "Rule", "GitHub Copilot"),
];

/// Harnesses that read a native file where it is. The first owns its format.
pub(crate) fn native_readers(
    kind: &str,
    owner: &'static str,
    project: bool,
    markdown: bool,
) -> Vec<&'static str> {
    let mut readers = vec![owner];
    if (kind == "Rule" && matches!(owner, "Claude Code" | "Cursor") && markdown)
        || (matches!(kind, "Agent" | "Command") && owner == "Claude Code")
    {
        readers.push("Grok");
    }
    if kind == "Agent" && owner == "Claude Code" {
        readers.push("Cursor");
    }
    if project
        && owner == "Claude Code"
        && matches!(kind, "Agent" | "Rule" | "Command" | "Settings")
    {
        readers.push("GitHub Copilot");
    }
    readers
}

/// A native file as the library lists it.
pub(super) fn native(
    path: PathBuf,
    kind: &'static str,
    readers: Vec<&'static str>,
    project: bool,
) -> Resource {
    Resource {
        links: vec![],
        locations: BTreeMap::new(),
        id: format!("native:{}", path.display()),
        name: path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string(),
        kind,
        path,
        readers,
        scope: if project { "Project" } else { "Home" }.into(),
        description: String::new(),
        server: None,
        hook: None,
    }
}

pub fn discover(inv: &mut Inventory, catalog: &crate::Catalog, root: &Path, project: bool) {
    super::instructions::discover(inv, catalog, root, project);
    let mut files: BTreeMap<PathBuf, (&'static str, Vec<&'static str>)> = BTreeMap::new();
    let place = if project {
        root.to_string_lossy().into_owned()
    } else {
        "Home".into()
    };
    for (home, workspace, kind, h) in FILES.iter().chain(FOLDERS) {
        let location = if project { *workspace } else { *home };
        if location.is_empty() {
            continue;
        }
        let path = catalog.resolve_path(root, project, location);
        if !path.exists() {
            continue;
        }
        let native_readers = |markdown| {
            let mut readers = native_readers(kind, h, project, markdown);
            readers.retain(|h| project || catalog.reaches(root, &path, h));
            readers
        };
        let single = FILES.contains(&(*home, *workspace, *kind, *h));
        if single {
            if let Err(reason) = inv.follow(catalog, &path) {
                inv.warnings.push(format!("{} · {reason}", path.display()));
                continue;
            }
            if path.is_file() {
                let readers = native_readers(true);
                files
                    .entry(path)
                    .or_insert((*kind, vec![]))
                    .1
                    .extend(readers)
            }
        } else if path.canonicalize().ok().as_ref() != Some(&path) {
            let readers = native_readers(true);
            inv.link(path, kind, &place, project, readers);
        } else if let Ok(entries) = fs::read_dir(&path) {
            for entry in entries.take(3000).flatten() {
                let item = entry.path();
                let markdown = item.extension().is_some_and(|s| s == "md");
                if !matches!(
                    item.extension().and_then(|s| s.to_str()),
                    Some("md" | "mdc" | "toml" | "json" | "jsonc" | "rules")
                ) || (*h == "Grok" && *kind == "Rule" && !markdown)
                {
                    continue;
                }
                let readers = native_readers(markdown);
                match entry.file_type() {
                    Ok(t) if t.is_file() => {
                        files.insert(item, (*kind, readers));
                    }
                    Ok(t) if t.is_symlink() => inv.link(item, kind, &place, project, readers),
                    _ => {}
                }
            }
        }
    }
    for (path, (kind, readers)) in files {
        // Kiro keeps its instructions among its steering rules.
        let mut item = native(path, kind, readers, project);
        if matches!(kind, "Agent" | "Command" | "Rule")
            && let Ok(text) = crate::inventory::read_text(&item.path)
            && let Some(Value::String(text)) =
                super::translate::fields(&item.path, &text).remove("description")
            && !text.trim().is_empty()
        {
            let words = text.split_whitespace().collect::<Vec<_>>();
            item.description = words.join(" ").chars().take(400).collect();
        }
        if !inv.items.iter().any(|i| i.id == item.id) {
            inv.items.push(item);
        }
    }
}

/// Library folders keep agents and commands in Claude Code's format, as in a
/// Claude Code plugin: `agents/NAME.md` and `commands/NAME.md`. Instructions
/// that you keep for several harnesses are in `instructions/NAME.md`. A folder
/// that is itself a skill keeps them as part of that skill.
pub const LIBRARY: [(&str, &str); 2] = [("agents", "Agent"), ("commands", "Command")];

pub fn discover_library(inv: &mut Inventory, root: &Path) {
    if root.join("SKILL.md").exists() {
        return;
    }
    let instructions = ("instructions", super::instructions::KIND);
    for (folder, kind) in LIBRARY.into_iter().chain([instructions]) {
        let path = root.join(folder);
        // A skill can have the name of a folder.
        if !path.is_dir() || path.join("SKILL.md").exists() {
            continue;
        }
        if path.canonicalize().ok().as_ref() != Some(&path) {
            inv.warnings
                .push(format!("{} · {}", path.display(), crate::inventory::LINKED));
            continue;
        }
        let Ok(entries) = fs::read_dir(&path) else {
            continue;
        };
        for entry in entries.take(3000).flatten() {
            let item = entry.path();
            if !entry.file_type().is_ok_and(|t| t.is_file())
                || item.extension().is_none_or(|e| e != "md")
                // GitHub Copilot's rules for some files, not for a whole project.
                || item.to_string_lossy().ends_with(".instructions.md")
            {
                continue;
            }
            let description = crate::inventory::read_text(&item)
                .and_then(|text| match kind {
                    super::instructions::KIND => Ok(String::new()),
                    _ => super::translate::inspect(kind, &text),
                })
                .unwrap_or_else(|error| {
                    format!("Cannot read this {}: {error}", kind.to_lowercase())
                });
            inv.items.push(Resource {
                links: vec![],
                locations: BTreeMap::new(),
                id: format!("native:{}", item.display()),
                name: entry.file_name().to_string_lossy().to_string(),
                kind,
                path: item,
                readers: vec![LIBRARY_READER],
                scope: "Source".into(),
                description,
                server: None,
                hook: None,
            });
        }
    }
}

/// Library folders have no harness of their own. Their agents and commands
/// use Claude Code's format.
pub const LIBRARY_READER: &str = "Local folder";
pub fn owner(item: &Resource) -> &'static str {
    match item.readers.first() {
        None | Some(&LIBRARY_READER) => "Claude Code",
        Some(reader) => reader,
    }
}

pub fn destination(
    catalog: &crate::Catalog,
    kind: &str,
    h: &str,
    base: &Path,
    project: bool,
    name: &str,
) -> Option<PathBuf> {
    if !matches!(kind, "Agent" | "Command" | "Rule") {
        return None;
    }
    let spec = FILES
        .iter()
        .chain(FOLDERS)
        .find(|(_, _, k, reader)| *k == kind && *reader == h)?;
    let rel = if project { spec.1 } else { spec.0 };
    if rel.is_empty() {
        return None;
    }
    Some(catalog.resolve_path(base, project, rel).join(name))
}
