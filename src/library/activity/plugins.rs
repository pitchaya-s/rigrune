//! What the plugins of Claude Code add. They aren't in the library, because
//! Claude Code installs and updates them itself.
use super::{
    Kind,
    logs::Call,
    plain,
    weight::{self, Off},
};
use crate::{Catalog, inventory::Resource, inventory::read_text};
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

const HARNESS: &str = "Claude Code";

#[derive(Serialize)]
pub(super) struct Plugin {
    harness: &'static str,
    name: String,
    path: PathBuf,
    /// How many of each kind it has.
    parts: BTreeMap<&'static str, usize>,
    /// Estimated tokens at the start of a session. MCP servers aren't counted.
    tokens: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    last: Option<String>,
}

fn json(path: &Path) -> Value {
    read_text(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Paths in one key of a manifest: a string or a list of them.
fn listed(root: &Path, value: &Value) -> Vec<PathBuf> {
    let list = value.as_array().map_or(std::slice::from_ref(value), |v| v);
    list.iter()
        .filter_map(Value::as_str)
        .map(|path| root.join(path.trim_start_matches("./")))
        .collect()
}

fn inside(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries.take(1000).map(|entry| entry.path()).collect()
}

/// The skill folders, agent files and command files that Claude Code loads.
fn parts(root: &Path) -> Vec<(&'static str, PathBuf)> {
    let manifest = json(&root.join(".claude-plugin/plugin.json"));
    let mut folders = listed(root, &manifest["skills"]);
    folders.push(root.join("skills"));
    let mut skills = folders
        .iter()
        .flat_map(|folder| inside(folder).into_iter().chain([folder.clone()]))
        .filter(|path| path.join("SKILL.md").is_file())
        .collect::<Vec<_>>();
    skills.sort();
    skills.dedup();
    let documents = |key: &str| {
        let from = match &manifest[key] {
            Value::Null => vec![root.join(key)],
            value => listed(root, value),
        };
        from.into_iter()
            .flat_map(|path| match path.is_dir() {
                true => inside(&path),
                false => vec![path],
            })
            .filter(|path| path.is_file() && path.extension().is_some_and(|e| e == "md"))
            .collect::<Vec<_>>()
    };
    let kinds = [
        ("Skill", skills),
        ("Agent", documents("agents")),
        ("Command", documents("commands")),
    ];
    kinds
        .into_iter()
        .flat_map(|(kind, paths)| paths.into_iter().map(move |path| (kind, path)))
        .collect()
}

fn servers(root: &Path) -> usize {
    let file = json(&root.join(".mcp.json"));
    let manifest = json(&root.join(".claude-plugin/plugin.json"));
    // Some plugins leave out the outer key.
    let own = file.get("mcpServers").unwrap_or(&file);
    let count = |v: &Value| v.as_object().map_or(0, |map| map.len());
    count(own) + count(&manifest["mcpServers"])
}

/// The plugins that are on for every project.
pub(super) fn read<'a>(
    home: &Path,
    catalog: &Catalog,
    calls: impl Iterator<Item = (&'a Call, &'a String)> + Clone,
) -> Vec<Plugin> {
    let settings = json(&catalog.at_home(home, ".claude/settings.json"));
    let installed = json(&catalog.at_home(home, ".claude/plugins/installed_plugins.json"));
    let on = settings["enabledPlugins"].as_object().into_iter().flatten();
    on.filter(|(_, on)| **on == true)
        .filter_map(|(id, _)| {
            let entries = installed["plugins"][id].as_array()?;
            let entry = entries.iter().find(|entry| entry["scope"] == "user")?;
            let root = PathBuf::from(entry["installPath"].as_str()?);
            let name = id.split('@').next().unwrap_or(id).to_owned();
            let mut found = BTreeMap::new();
            let mut tokens = 0;
            for (kind, path) in parts(&root) {
                let item = Resource {
                    id: String::new(),
                    name: format!("{name}:"),
                    kind,
                    path,
                    links: vec![],
                    locations: BTreeMap::new(),
                    readers: vec![HARNESS],
                    scope: String::new(),
                    description: String::new(),
                    server: None,
                    hook: None,
                };
                let text = weight::text(&item);
                let fields = weight::fields(&item, &text);
                *found.entry(kind).or_default() += 1;
                // Claude Code lists each one as `plugin:name`.
                let own = weight::tokens(home, &item, &text, &fields, &Off::default());
                tokens += own
                    .get(HARNESS)
                    .map_or(0, |n| n + item.name.len().div_ceil(4) as u64);
            }
            match servers(&root) {
                0 => {}
                count => {
                    found.insert("MCP", count);
                }
            }
            let server = format!("plugin_{}_", plain(Kind::Mcp, &name));
            let last = calls
                .clone()
                .filter(|(call, _)| {
                    call.harness == HARNESS
                        && match call.kind {
                            Kind::Mcp => plain(Kind::Mcp, &call.name).starts_with(&server),
                            _ => call.name.starts_with(&format!("{name}:")),
                        }
                })
                .map(|(_, time)| time.clone())
                .max();
            Some(Plugin {
                harness: HARNESS,
                name,
                path: root,
                parts: found,
                tokens,
                last,
            })
        })
        .collect()
}
