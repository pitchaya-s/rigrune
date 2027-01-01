//! How each harness learns about the private folder. All of these were tried
//! with the harness itself.
//!
//! - Claude Code, GitHub Copilot and Cursor load a plugin from a folder.
//! - OpenCode and Kilo Code read one more settings folder.
//! - Antigravity reads `.agents` in an added workspace folder.
//! - Codex takes settings as arguments. It lists skills by name and location,
//!   and so do the instructions here.
//! - Grok, Kiro and Gemini CLI only take another home.
use super::overlay::{Overlay, folder, settings, write};
use crate::{Catalog, native::translate};
use anyhow::{Context, Result};
use serde_json::{Map, Value, json};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};

pub(super) struct Wiring<'a> {
    home: &'a Path,
    catalog: &'a Catalog,
    /// The private folder.
    area: &'a Path,
    /// The home in it that the resources were deployed to.
    base: PathBuf,
    /// Skills from a plugin show up under its name.
    name: String,
    pub args: Vec<OsString>,
    /// Arguments for a harness that answers a prompt and may only read.
    pub limits: Vec<OsString>,
    pub env: BTreeMap<&'static str, OsString>,
    pub notes: Vec<String>,
    /// What the harness can't get this way: a kind, and which one if not all.
    pub left: Vec<(&'static str, Option<String>)>,
    pub overlay: Option<Overlay>,
}

impl<'a> Wiring<'a> {
    pub fn new(home: &'a Path, catalog: &'a Catalog, area: &'a Path, name: &str) -> Self {
        let words = name.to_lowercase();
        let words = words
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|word| !word.is_empty())
            .collect::<Vec<_>>();
        let name = match words.is_empty() {
            true => "rigrune".into(),
            false => words.join("-"),
        };
        Self {
            home,
            catalog,
            area,
            base: area.join("home"),
            name,
            args: vec![],
            limits: vec![],
            env: BTreeMap::new(),
            notes: vec![],
            left: vec![],
            overlay: None,
        }
    }

    pub fn connect(&mut self, harness: &str, cwd: &Path) -> Result<()> {
        match harness {
            "Claude Code" => self.claude(),
            "GitHub Copilot" => self.copilot(),
            "Cursor" => self.plugin(".cursor", ".cursor-plugin"),
            "OpenCode" => self.config("OPENCODE_CONFIG_DIR", ".config/opencode", "opencode.json"),
            "Kilo Code" => {
                let skills = self.base.join(".kilo/skills");
                if skills.exists() {
                    let to = self.base.join(".config/kilo");
                    folder(&to)?;
                    fs::rename(skills, to.join("skills"))?;
                }
                self.config("KILO_CONFIG_DIR", ".config/kilo", "kilo.jsonc")
            }
            "Antigravity" => self.antigravity(),
            "Codex" => self.codex(cwd),
            "Grok" => {
                self.relocate("GROK_HOME", ".grok", "")?;
                // Someone else's leader knows nothing about this folder.
                let file = self.area.join("overlay/config.toml");
                let mut config = settings(&file)?;
                config["cli"]["use_leader"] = json!(false);
                fs::remove_file(&file).ok();
                write(&file, &toml::to_string(&config)?)
            }
            "Kiro" => self.relocate("KIRO_HOME", ".kiro", ""),
            "Gemini CLI" => {
                self.relocate("GEMINI_CLI_HOME", ".gemini", ".gemini")?;
                // It looks for shared skills in the same home.
                let agents = self.catalog.at_home(self.home, ".agents");
                if agents.is_dir() {
                    std::os::unix::fs::symlink(agents, self.area.join("overlay/.agents"))?;
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Leave only what it takes to read files and open skills: no commands, no
    /// changes to files and no MCP tools. Each of these was tried with settings
    /// that allow everything. Modes such as `plan` didn't hold there.
    pub fn limit(&mut self, harness: &str, cwd: &Path) -> Result<()> {
        let mut limits = vec![];
        match harness {
            "Claude Code" => {
                limits.extend(["--strict-mcp-config", "--tools=Skill,Read,Glob,Grep"]);
            }
            "Codex" => {
                // It lists skills from here by itself, as it does once they
                // are deployed. How it lists them decides what it opens.
                let skills = self.base.join(".codex/skills");
                if skills.exists() {
                    folder(&cwd.join(".agents"))?;
                    fs::rename(skills, cwd.join(".agents/skills"))?;
                }
                limits.extend(["--sandbox", "read-only", "--skip-git-repo-check"]);
                limits.extend([
                    "-c",
                    "approval_policy=\"never\"",
                    "-c",
                    "features.apps=false",
                    // It reads what others wrote, so nothing goes out.
                    "-c",
                    "web_search=\"disabled\"",
                ]);
                let own = settings(&self.codex_home().join("config.toml")).unwrap_or_default();
                let names = own["mcp_servers"].as_object();
                let names = names.into_iter().flatten().map(|(name, _)| name);
                for name in names.filter(|name| **name == key(name)) {
                    self.limits.extend([
                        "-c".into(),
                        format!("mcp_servers.{name}.enabled=false").into(),
                    ]);
                }
            }
            "OpenCode" | "Kilo Code" => {
                // The rules of an agent come after all the others.
                let agent = json!({"agent": {"rigrune-test": {"mode": "primary", "permission": {
                    "*": "deny", "skill": "allow", "read": "allow", "glob": "allow",
                    "grep": "allow", "list": "allow",
                }}}});
                let variable = match harness {
                    "OpenCode" => "OPENCODE_CONFIG_CONTENT",
                    _ => "KILO_CONFIG_CONTENT",
                };
                self.env.insert(variable, agent.to_string().into());
                limits.extend(["--agent", "rigrune-test"]);
            }
            "Cursor" => {
                // It reads these rules from the folder it starts in.
                let rules = json!({"permissions": {"allow": [], "deny": [
                    "Shell(*)", "Write(**)", "Mcp(*:*)", "WebFetch(*)",
                ]}});
                write(&cwd.join(".cursor/cli.json"), &rules.to_string())?;
                limits.extend(["--trust", "--output-format", "stream-json"]);
            }
            "GitHub Copilot" => limits.extend([
                "--available-tools=skill,view,glob,grep",
                "--disable-builtin-mcps",
                "--no-ask-user",
            ]),
            "Antigravity" => limits.extend([
                "--no-server",
                "--settings",
                r#"{"permissions":{"deny":["command(*)","mcp(*)","write_file(*)","read_url(*)","execute_url(*)"]}}"#,
            ]),
            "Gemini CLI" => {
                let file = self.area.join("limits.toml");
                write(
                    &file,
                    "[[rule]]\ntoolName = \"*\"\ndecision = \"deny\"\npriority = 998\n\n\
                     [[rule]]\ntoolName = [\"activate_skill\", \"read_file\", \"list_directory\", \
                     \"glob\", \"grep_search\"]\ndecision = \"allow\"\npriority = 999\n",
                )?;
                self.env.insert("GEMINI_CLI_TRUST_WORKSPACE", "true".into());
                self.limits.extend(["--policy".into(), file.into()]);
                limits.push("--allowed-mcp-server-names=rigrune-none");
            }
            "Kiro" => {
                let rules = ["shell", "fs_write", "mcp", "web_fetch", "subagent"].map(|name| {
                    format!("  - capability: {name}\n    effect: deny\n    match: [\"**\"]\n")
                });
                let file = self.base.join(".kiro/settings/permissions.yaml");
                write(&file, &format!("rules:\n{}", rules.concat()))?;
                // An agent of the user's can allow more.
                limits.extend(["--agent", "kiro_default"]);
                limits.push("--trust-tools=read,glob,grep,disclose_context");
            }
            "Grok" => {
                limits.extend(["--tools", "read_file,grep,list_dir"]);
                limits.extend(["--disallowed-tools", "use_tool,search_tool"]);
                limits.extend(["--disable-web-search", "--no-subagents"]);
            }
            _ => anyhow::bail!("{harness} can't be tested"),
        }
        self.limits.extend(limits.into_iter().map(OsString::from));
        Ok(())
    }

    fn codex_home(&self) -> PathBuf {
        match std::env::var_os("CODEX_HOME") {
            Some(path) if !path.is_empty() => PathBuf::from(path),
            _ => self.catalog.at_home(self.home, ".codex"),
        }
    }

    fn flag(&mut self, flag: &str, value: impl Into<OsString>) {
        self.args.extend([flag.into(), value.into()]);
    }

    /// Turn a deployed settings folder into a plugin.
    fn plugin(&mut self, root: &str, manifest: &str) -> Result<()> {
        let root = self.base.join(root);
        let about = json!({
            "name": self.name,
            "version": "1.0.0",
            "description": "Added by RigRune for this run",
        });
        write(&root.join(manifest).join("plugin.json"), &about.to_string())?;
        self.flag("--plugin-dir", root);
        Ok(())
    }

    fn claude(&mut self) -> Result<()> {
        let root = self.base.join(".claude");
        folder(&root)?;
        let servers = settings(&self.base.join(".claude.json"))?;
        if let Some(servers) = servers.get("mcpServers") {
            let text = json!({"mcpServers": servers}).to_string();
            write(&root.join(".mcp.json"), &text)?;
        }
        let file = root.join("settings.json");
        if let Some(hooks) = settings(&file)?.get("hooks") {
            let text = json!({"hooks": hooks}).to_string();
            write(&root.join("hooks/hooks.json"), &text)?;
        }
        self.plugin(".claude", ".claude-plugin")?;
        let mut files = vec![root.join("CLAUDE.md")];
        files.extend(entries(&root.join("rules")));
        if let Some(text) = texts(&files) {
            let file = self.area.join("instructions.md");
            write(&file, &text)?;
            self.flag("--append-system-prompt-file", file);
        }
        Ok(())
    }

    fn copilot(&mut self) -> Result<()> {
        let root = self.base.join(".copilot");
        folder(&root)?;
        let file = root.join("mcp-config.json");
        if file.exists() {
            fs::rename(file, root.join(".mcp.json"))?;
        }
        let mut hooks = Map::new();
        for file in entries(&root.join("hooks")) {
            let Value::Object(events) = settings(&file)?["hooks"].take() else {
                continue;
            };
            for (event, list) in events {
                let all = hooks.entry(event).or_insert_with(|| json!([]));
                if let (Value::Array(all), Value::Array(list)) = (all, list) {
                    all.extend(list);
                }
            }
        }
        if !hooks.is_empty() {
            let text = json!({"version": 1, "hooks": hooks}).to_string();
            write(&root.join("hooks.json"), &text)?;
        }
        if let Some(text) = texts(&[root.join("copilot-instructions.md")]) {
            let place = self.area.join("instructions");
            // It only looks for this kind of file in these folders.
            let file = place.join(".github/instructions/rigrune.instructions.md");
            write(&file, &format!("---\napplyTo: \"**\"\n---\n{text}\n"))?;
            let mut all = OsString::new();
            if let Some(own) = std::env::var_os("COPILOT_CUSTOM_INSTRUCTIONS_DIRS") {
                all.push(own);
                all.push(",");
            }
            all.push(place);
            self.env.insert("COPILOT_CUSTOM_INSTRUCTIONS_DIRS", all);
        }
        self.plugin(".copilot", ".claude-plugin")
    }

    /// One more settings folder, which holds agents, commands and skills too.
    fn config(&mut self, variable: &'static str, root: &str, file: &str) -> Result<()> {
        let own = self.catalog.at_home(self.home, root).join("AGENTS.md");
        let root = self.base.join(root);
        folder(&root)?;
        // They read one instruction file: the one in this folder.
        let instructions = root.join("AGENTS.md");
        if instructions.exists() {
            let moved = self.area.join("instructions.md");
            fs::rename(&instructions, &moved)?;
            let file = root.join(file);
            let mut config = settings(&file)?;
            config["instructions"] = json!([moved]);
            fs::remove_file(&file).ok();
            write(&file, &config.to_string())?;
        }
        if own.is_file() {
            fs::copy(own, &instructions)?;
        }
        if std::env::var_os(variable).is_some() {
            self.notes.push(format!(
                "Not used: {variable} from your environment, because this run needs it"
            ));
        }
        self.env.insert(variable, root.into());
        Ok(())
    }

    fn antigravity(&mut self) -> Result<()> {
        let workspace = self.area.join("workspace");
        folder(&workspace)?;
        let agents = workspace.join(".agents");
        fs::rename(self.base.join(".gemini/config"), &agents)?;
        let instructions = agents.join("AGENTS.md");
        if instructions.exists() {
            fs::rename(instructions, workspace.join("AGENTS.md"))?;
        }
        self.flag("--add-dir", workspace);
        Ok(())
    }

    /// Point the harness at a home that is the user's own and more.
    fn relocate(&mut self, variable: &'static str, root: &str, inside: &str) -> Result<()> {
        let own = match std::env::var_os(variable) {
            Some(path) if !path.is_empty() => PathBuf::from(path).join(inside),
            _ => self.catalog.at_home(self.home, root),
        };
        let home = self.area.join("overlay");
        folder(&home)?;
        let mut overlay = Overlay::default();
        overlay.lay(&own, &self.base.join(root), &home.join(inside))?;
        self.overlay = Some(overlay);
        self.env.insert(variable, home.into());
        Ok(())
    }

    fn codex(&mut self, cwd: &Path) -> Result<()> {
        let root = self.base.join(".codex");
        let own = settings(&self.codex_home().join("config.toml")).unwrap_or_default();
        let deployed = settings(&root.join("config.toml"))?;
        let servers = deployed["mcp_servers"].as_object();
        for (name, server) in servers.into_iter().flatten() {
            if own["mcp_servers"].get(name).is_some() {
                self.notes.push(format!(
                    "Left out: {name}: Codex already has a server with this name"
                ));
                self.left.push(("MCP", Some(name.clone())));
                continue;
            }
            // Others can see arguments. What RigRune deploys never holds a
            // secret, only the names of variables.
            self.override_codex(&format!("mcp_servers.{}", key(name)), server)?;
        }
        for file in entries(&root.join("agents")) {
            let agent = settings(&file)?;
            let stem = file.file_stem().unwrap_or_default().to_string_lossy();
            let name = agent["name"].as_str().unwrap_or(&stem);
            let role = json!({
                "description": agent["description"],
                "config_file": file,
            });
            self.override_codex(&format!("agents.{}", key(name)), &role)?;
        }
        if root.join("hooks.json").exists() {
            self.notes
                .push("Left out: hooks: Codex only runs hooks from its own settings".into());
            self.left.push(("Hook", None));
        }
        let mut parts = vec![];
        let skills = entries(&root.join("skills"));
        let skills = skills.iter().filter_map(|folder| {
            let file = folder.join("SKILL.md");
            let text = fs::read_to_string(&file).ok()?;
            let (fields, _) = translate::frontmatter(&text).ok()?;
            let name = folder.file_name()?.to_string_lossy();
            let about = fields.get("description").and_then(Value::as_str);
            let about = about.unwrap_or_default().trim().replace('\n', " ");
            Some(format!("- {name}: {about} (file: {})", file.display()))
        });
        let skills = skills.collect::<Vec<_>>();
        if !skills.is_empty() {
            parts.push(format!(
                "These skills are available too. When a task matches a description, or someone names the skill, read its SKILL.md in full before anything else and follow it. Paths in it start from its own folder.\n{}",
                skills.join("\n")
            ));
        }
        parts.extend(texts(&[root.join("AGENTS.md")]));
        if !parts.is_empty() {
            // This takes the place of the user's own, so pass that along.
            let near = cwd.ancestors().filter_map(|folder| {
                let config = settings(&folder.join(".codex/config.toml")).ok()?;
                Some(config["developer_instructions"].as_str()?.to_owned())
            });
            let own = own["developer_instructions"].as_str().map(str::to_owned);
            parts.extend(near.chain(own).next());
            parts.reverse();
            let text = parts.join("\n\n");
            self.override_codex("developer_instructions", &json!(text))?;
        }
        Ok(())
    }

    fn override_codex(&mut self, key: &str, value: &Value) -> Result<()> {
        let value = toml::Value::try_from(value).context("Codex can't take this setting")?;
        self.flag("-c", format!("{key}={value}"));
        Ok(())
    }
}

/// Codex splits the name of a setting at each dot.
fn key(name: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    name.replace(|c| !plain(c), "_")
}

fn entries(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut paths = entries.map(|entry| entry.path()).collect::<Vec<_>>();
    paths.sort();
    paths
}

/// The files that exist, one after the other.
fn texts(files: &[PathBuf]) -> Option<String> {
    let texts = files.iter().filter_map(|f| fs::read_to_string(f).ok());
    let texts = texts.map(|text| text.trim().to_owned()).collect::<Vec<_>>();
    (!texts.is_empty()).then(|| texts.join("\n\n"))
}
