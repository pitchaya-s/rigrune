//! Resolve the skill directories and MCP files scanned in each scope.
use super::{Inventory, harnesses, skill_folders};
use crate::Catalog;
use anyhow::{Context, Result, ensure};
use std::{collections::BTreeMap, path::Path};

#[derive(Clone, Copy)]
pub(super) enum Scope {
    Home,
    Project,
    Source,
}

struct Locations {
    roots: BTreeMap<&'static str, Vec<&'static str>>,
    configs: Vec<(&'static str, &'static str, &'static str)>,
}

impl Locations {
    fn for_scope(scope: Scope) -> Self {
        let mut roots = BTreeMap::new();
        let mut configs = vec![];
        if matches!(scope, Scope::Source) {
            roots.insert("", vec!["Local folder"]);
            // Plugins and dotfiles keep skills next to agents and commands.
            roots.insert("skills", vec!["Local folder"]);
            configs.push((".mcp.json", "Local folder", "mcpServers"));
        } else {
            let project = matches!(scope, Scope::Project);
            roots.extend(skill_folders(project));
            for h in harnesses() {
                if let Some(path) = if project { h.mcp_project } else { h.mcp_user }
                    && matches!(h.name, "Cursor" | "Claude Code" | "Kiro")
                {
                    configs.push((path, h.name, "mcpServers"));
                }
            }
            if !project {
                configs.extend([
                    (".copilot/mcp-config.json", "GitHub Copilot", "mcpServers"),
                    (
                        ".gemini/config/mcp_config.json",
                        "Antigravity",
                        "mcpServers",
                    ),
                ]);
            } else {
                configs.extend([
                    (".github/mcp.json", "GitHub Copilot", "mcpServers"),
                    (".vscode/mcp.json", "Copilot · VS Code", "servers"),
                ]);
            }
            configs.extend([
                (".codex/config.toml", "Codex", "mcp_servers"),
                (".grok/config.toml", "Grok", "mcp_servers"),
                (".gemini/settings.json", "Gemini CLI", "mcpServers"),
                (
                    if project {
                        "opencode.json"
                    } else {
                        ".config/opencode/opencode.json"
                    },
                    "OpenCode",
                    "mcp",
                ),
                (
                    if project {
                        "opencode.jsonc"
                    } else {
                        ".config/opencode/opencode.jsonc"
                    },
                    "OpenCode",
                    "mcp",
                ),
                (
                    if project {
                        "kilo.jsonc"
                    } else {
                        ".config/kilo/kilo.jsonc"
                    },
                    "Kilo Code",
                    "mcp",
                ),
                (
                    if project {
                        "kilo.json"
                    } else {
                        ".config/kilo/kilo.json"
                    },
                    "Kilo Code",
                    "mcp",
                ),
            ]);
        }
        Self { roots, configs }
    }
}

// Use the same directory and alias rules for Settings as for discovery.
pub fn home_readers(inventory: &Inventory) -> BTreeMap<&'static str, Vec<&'static str>> {
    let Locations { roots, configs } = Locations::for_scope(Scope::Home);
    let mut result = BTreeMap::new();
    for &dir in crate::catalog::roots::CHOICES {
        let under = |path: &str| Path::new(path).starts_with(dir);
        let mut names = roots
            .iter()
            .filter(|(path, _)| under(path))
            .flat_map(|(path, readers)| {
                readers
                    .iter()
                    .copied()
                    .filter(|h| !inventory.imports.ignores(h, path))
            })
            .collect::<Vec<_>>();
        for (path, reader, _) in &configs {
            if under(path) {
                let mut readers = super::config::mcp_readers(reader, false);
                inventory.imports.filter(reader, "MCP", false, &mut readers);
                names.extend(readers);
            }
        }
        names.sort_unstable();
        names.dedup();
        result.insert(dir, names);
    }
    result
}

impl Inventory {
    pub(super) fn inspect(&mut self, catalog: &Catalog, base: &Path, scope: Scope) -> Result<()> {
        ensure!(base.try_exists()?, "this folder is no longer there");
        ensure!(
            base.is_absolute() && base.canonicalize()? == base && base.is_dir(),
            "use an existing physical directory"
        );
        let start = self.items.len();
        let resolve = |rel: &str| catalog.resolve_path(base, !matches!(scope, Scope::Home), rel);
        let home = matches!(scope, Scope::Home);
        let reaches = |path: &Path, h: &str| !home || catalog.reaches(base, path, h);
        let Locations { roots, configs } = Locations::for_scope(scope);
        if matches!(scope, Scope::Source) {
            crate::native::discover_library(self, base);
            crate::hooks::discover_library(self, base);
        } else {
            let project = matches!(scope, Scope::Project);
            crate::native::discover(self, catalog, base, project);
            crate::hooks::discover(self, catalog, base, project);
        }
        let (scope, location) = match scope {
            Scope::Home => ("Home", "Home"),
            Scope::Source => ("Source", "Source"),
            Scope::Project => ("Project", base.to_str().context("Non UTF-8 project path")?),
        };
        // Folders inside a skill belong to that skill.
        let whole = ["SKILL.md", "skills/SKILL.md"]
            .iter()
            .any(|file| base.join(file).exists());
        for (dir, mut readers) in roots {
            if whole && scope == "Source" && dir == "skills" {
                continue;
            }
            let root = resolve(dir);
            readers.retain(|h| !self.imports.ignores(h, dir) && reaches(&root, h));
            if let Err(e) = self.skills(&root, scope, location, readers) {
                self.warnings.push(format!("{} · {e}", root.display()));
            }
        }
        for (file, h, key) in configs {
            let path = resolve(file);
            if let Err(e) = self.servers(catalog, &path, scope, h, key) {
                self.warnings.push(format!("{} · {e}", path.display()));
            }
        }
        for item in &mut self.items[start..] {
            // Skills can have links in folders that weren't moved.
            if item.kind != "Skill" {
                item.readers.retain(|h| reaches(&item.path, h));
            }
            if let Some(&owner) = item.readers.first() {
                self.imports
                    .filter(owner, item.kind, scope == "Project", &mut item.readers);
            }
            item.locations
                .insert(location.to_owned(), item.readers.clone());
        }
        Ok(())
    }
}
