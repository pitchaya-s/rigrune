//! Translate subagents and slash commands between harness formats. Only what
//! every format shares carries over: the name, the description and the
//! prompt. The review lists every other field, so nothing is lost silently.
use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::path::Path;

pub(crate) struct Translation {
    pub file: String,
    pub name: String,
    pub body: String,
    pub dropped: Vec<String>,
    /// The original limited its tools or permissions and the copy cannot.
    pub tool_limits: bool,
}

/// Harnesses that share a format exchange files unchanged. Translation runs
/// only between different formats, and only to harnesses listed here.
pub(crate) fn format(kind: &str, harness: &str) -> Option<&'static str> {
    Some(match (kind, harness) {
        // Grok reads Claude Code's agent format, `name` included.
        ("Agent", "Claude Code" | "Grok") => "claude",
        ("Agent", "Cursor") => "cursor",
        ("Agent", "Gemini CLI") => "gemini",
        ("Agent", "Antigravity") => "antigravity",
        ("Agent", "GitHub Copilot") => "copilot",
        ("Agent", "OpenCode") => "opencode",
        ("Agent", "Kilo Code") => "kilo",
        ("Agent", "Codex") => "codex",
        ("Agent", "Kiro") => "kiro",
        ("Command", "Claude Code") => "claude",
        ("Command", "OpenCode") => "opencode",
        ("Command", "Kilo Code") => "kilo",
        ("Command", "Gemini CLI") => "gemini",
        _ => return None,
    })
}

// Fields that narrow what an agent or command may do. Dropping one widens
// the copy, so the review calls it out separately.
const LIMITS: &[&str] = &[
    "tools",
    "disallowedTools",
    "allowed-tools",
    "disallowed-tools",
    "allowedTools",
    "excludedTools",
    "permissionMode",
    "permission",
    "permissions",
    "readonly",
    "features",
    "commandExecutionPolicy",
];

pub(crate) fn translate(
    kind: &str,
    path: &Path,
    text: &str,
    from: &str,
    to: &str,
) -> Result<Translation> {
    let note = format!(
        "Translated by RigRune from a {from} {}. Edit the original instead.",
        kind.to_lowercase()
    );
    let (name, (file, body), fields) = match kind {
        "Agent" => {
            let agent = Agent::read(path, text)?;
            let out = agent.render(to, &note)?;
            (agent.name, out, agent.fields)
        }
        "Command" => {
            let command = Command::read(path, text)?;
            let out = command.render(to, &note)?;
            (command.name, out, command.fields)
        }
        _ => bail!("Only agents and commands can be translated"),
    };
    let dropped: Vec<String> = fields
        .iter()
        .filter(|(key, value)| {
            // Defaults every target already applies are not losses.
            !matches!(
                (key.as_str(), value.as_str()),
                ("mode", Some("subagent")) | ("kind", Some("local")) | ("model", Some("inherit"))
            )
        })
        .map(|(key, _)| key.clone())
        .collect();
    Ok(Translation {
        tool_limits: dropped.iter().any(|key| LIMITS.contains(&key.as_str())),
        file,
        name,
        body,
        dropped,
    })
}

/// Check a Markdown agent or command in Claude Code's format, or a file of
/// instructions, and return its description. Downloads and library folders use this before listing one.
pub(crate) fn inspect(kind: &str, text: &str) -> Result<String> {
    ensure!(!text.contains('\0'), "The file is not text");
    if kind == super::instructions::KIND {
        return Ok(String::new());
    }
    let (mut fields, body) = frontmatter(text)?;
    let description = take_text(&mut fields, "description")?;
    match kind {
        "Agent" => {
            ensure!(!body.trim().is_empty(), "The agent has no instructions");
            description.context("The agent has no description")
        }
        "Command" => {
            ensure!(!body.trim().is_empty(), "The command has no prompt");
            Ok(description.unwrap_or_default())
        }
        _ => bail!("Expected an agent or a command"),
    }
}

/// Whether a command runs shell commands when someone uses it.
pub(crate) fn runs_shell(text: &str) -> bool {
    text.contains("!`") || text.lines().any(|l| l.trim_start().starts_with("```!"))
}

struct Agent {
    name: String,
    description: String,
    prompt: String,
    fields: Map<String, Value>,
}

impl Agent {
    fn read(path: &Path, text: &str) -> Result<Self> {
        let file = path
            .file_name()
            .and_then(|f| f.to_str())
            .context("Invalid file name")?;
        let (mut fields, prompt) = match path.extension().and_then(|e| e.to_str()) {
            Some("md") => {
                let (fields, body) = frontmatter(text)?;
                (fields, body.to_owned())
            }
            Some("toml") => {
                let mut fields = table(text)?;
                let prompt = take_text(&mut fields, "developer_instructions")?;
                (fields, prompt.unwrap_or_default())
            }
            Some("json") => {
                let mut fields: Map<String, Value> =
                    serde_json::from_str(text).context("Cannot read the agent's JSON")?;
                let prompt = take_text(&mut fields, "prompt")?.unwrap_or_default();
                ensure!(
                    !prompt.starts_with("file://"),
                    "The prompt is kept in a separate file. Paste it into the agent first."
                );
                (fields, prompt)
            }
            _ => bail!("Unknown agent format"),
        };
        let stem = match file.strip_suffix(".agent.md") {
            Some(stem) => stem,
            None => path.file_stem().and_then(|s| s.to_str()).unwrap_or(file),
        };
        let name = take_text(&mut fields, "name")?.unwrap_or_else(|| stem.to_owned());
        let description = take_text(&mut fields, "description")?
            .context("Add a description to the agent first")?;
        let prompt = prompt.trim().to_owned();
        ensure!(!prompt.is_empty(), "The agent has no instructions");
        Ok(Self {
            name,
            description,
            prompt,
            fields,
        })
    }

    fn render(&self, to: &str, note: &str) -> Result<(String, String)> {
        // Gemini CLI and Cursor restrict names. Apply the strictest rule so a
        // translated agent keeps one name everywhere.
        ensure!(
            !self.name.is_empty()
                && self.name.len() <= 64
                && self.name.starts_with(|c: char| c.is_ascii_alphanumeric())
                && self
                    .name
                    .chars()
                    .all(|c| { c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' }),
            "Rename the agent using lowercase letters, digits and hyphens first"
        );
        let markdown = |fields: &[(&str, &str)]| {
            let mut out = format!("---\n# {note}\n");
            for (key, value) in fields {
                out.push_str(&format!("{key}: {}\n", quote(value)));
            }
            out + "---\n\n" + &self.prompt + "\n"
        };
        let (name, description) = (self.name.as_str(), self.description.as_str());
        Ok(match to {
            "claude" | "cursor" | "gemini" | "antigravity" => (
                format!("{name}.md"),
                markdown(&[("name", name), ("description", description)]),
            ),
            "copilot" => {
                ensure!(
                    self.prompt.chars().count() <= 30_000,
                    "GitHub Copilot agents are limited to 30,000 characters"
                );
                (
                    format!("{name}.agent.md"),
                    markdown(&[("name", name), ("description", description)]),
                )
            }
            // The file name sets the agent's name. Without `mode`, OpenCode
            // would add it as a primary agent rather than a subagent.
            "opencode" | "kilo" => (
                format!("{name}.md"),
                markdown(&[("description", description), ("mode", "subagent")]),
            ),
            "codex" => {
                #[derive(Serialize)]
                struct Codex<'a> {
                    name: &'a str,
                    description: &'a str,
                    developer_instructions: &'a str,
                }
                let body = toml::to_string_pretty(&Codex {
                    name,
                    description,
                    developer_instructions: &self.prompt,
                })?;
                (format!("{name}.toml"), format!("# {note}\n{body}"))
            }
            // Kiro CLI loads JSON agents only. Without `tools` a Kiro agent
            // has none, unlike every other harness.
            "kiro" => (
                format!("{name}.json"),
                serde_json::to_string_pretty(&json!({
                    "name": name,
                    "description": description,
                    "prompt": self.prompt,
                    "tools": ["*"],
                }))? + "\n",
            ),
            _ => bail!("No agent format for this harness"),
        })
    }
}

struct Command {
    name: String,
    description: Option<String>,
    /// The prompt, with `$ARGUMENTS` standing for the typed arguments.
    template: String,
    fields: Map<String, Value>,
}

impl Command {
    fn read(path: &Path, text: &str) -> Result<Self> {
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .context("Invalid file name")?
            .to_owned();
        let (description, template, fields) = match path.extension().and_then(|e| e.to_str()) {
            Some("md") => {
                let (mut fields, body) = frontmatter(text)?;
                ensure!(
                    !fields.contains_key("arguments"),
                    "The command uses named arguments. Translate it by hand."
                );
                let description = take_text(&mut fields, "description")?;
                (description, body.trim().to_owned(), fields)
            }
            Some("toml") => {
                let mut fields = table(text)?;
                let prompt =
                    take_text(&mut fields, "prompt")?.context("The command has no prompt")?;
                let description = take_text(&mut fields, "description")?;
                for (marker, what) in [("!{", "runs shell commands"), ("@{", "inserts files")] {
                    ensure!(
                        !prompt.contains(marker),
                        "The command {what} with {marker}…}}. Translate it by hand."
                    );
                }
                ensure!(
                    !prompt.contains("$ARGUMENTS"),
                    "The command contains the text $ARGUMENTS. Translate it by hand."
                );
                (
                    description,
                    prompt.replace("{{args}}", "$ARGUMENTS"),
                    fields,
                )
            }
            _ => bail!("Unknown command format"),
        };
        ensure!(!template.is_empty(), "The command has no prompt");
        Ok(Self {
            name,
            description,
            template,
            fields,
        })
    }

    fn render(&self, to: &str, note: &str) -> Result<(String, String)> {
        let name = &self.name;
        match to {
            "claude" | "opencode" | "kilo" => {
                // Each harness runs !`…` blocks itself, and they count
                // numbered arguments from different positions.
                ensure!(
                    !runs_shell(&self.template),
                    "The command runs shell commands with !`…`. Translate it by hand."
                );
                ensure!(
                    !self.template.contains("$ARGUMENTS[")
                        && !self
                            .template
                            .as_bytes()
                            .windows(2)
                            .any(|w| w[0] == b'$' && w[1].is_ascii_digit()),
                    "The command uses numbered arguments such as $1. Use $ARGUMENTS instead."
                );
                let head = match &self.description {
                    Some(description) => {
                        format!(
                            "---\n# {note}\ndescription: {}\n---\n\n",
                            quote(description)
                        )
                    }
                    None => String::new(),
                };
                Ok((format!("{name}.md"), head + &self.template + "\n"))
            }
            "gemini" => {
                for marker in ["!{", "@{", "{{args}}"] {
                    ensure!(
                        !self.template.contains(marker),
                        "The command contains {marker}, which Gemini CLI would expand. Translate it by hand."
                    );
                }
                #[derive(Serialize)]
                struct Gemini<'a> {
                    #[serde(skip_serializing_if = "Option::is_none")]
                    description: Option<&'a str>,
                    prompt: String,
                }
                let body = toml::to_string_pretty(&Gemini {
                    description: self.description.as_deref(),
                    prompt: self.template.replace("$ARGUMENTS", "{{args}}"),
                })?;
                Ok((format!("{name}.toml"), format!("# {note}\n{body}")))
            }
            _ => bail!("No command format for this harness"),
        }
    }
}

/// The fields a Markdown, TOML or JSON resource declares. Unreadable files
/// have none.
pub(crate) fn fields(path: &Path, text: &str) -> Map<String, Value> {
    match path.extension().and_then(|e| e.to_str()) {
        Some("toml") => table(text).unwrap_or_default(),
        Some("json") => serde_json::from_str(text).unwrap_or_default(),
        _ => frontmatter(text).map(|(f, _)| f).unwrap_or_default(),
    }
}

/// Split Markdown into its YAML frontmatter and body. A file without
/// frontmatter has no fields.
pub(crate) fn frontmatter(text: &str) -> Result<(Map<String, Value>, &str)> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let Some(rest) = text
        .strip_prefix("---")
        .and_then(|r| r.strip_prefix("\r\n").or_else(|| r.strip_prefix('\n')))
    else {
        return Ok((Map::new(), text));
    };
    let mut offset = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == "---" {
            let yaml = &rest[..offset];
            let value: Value = if yaml.trim().is_empty() {
                json!({})
            } else {
                serde_saphyr::from_str(yaml)
                    .ok()
                    .or_else(|| loose(yaml))
                    .context("Cannot read the YAML frontmatter")?
            };
            let Value::Object(fields) = value else {
                bail!("The frontmatter is not a list of fields")
            };
            return Ok((fields, &rest[offset + line.len()..]));
        }
        offset += line.len();
    }
    bail!("The frontmatter has no closing ---")
}

/// Claude Code accepts frontmatter that strict YAML rejects, most often an
/// unquoted description containing ": ". Read the top-level fields line by
/// line instead. Nested values stay as text, which is enough to list them.
fn loose(yaml: &str) -> Option<Value> {
    let mut fields = Map::new();
    let mut lines = yaml.lines().peekable();
    while let Some(line) = lines.next() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = line.split_once(':')?;
        if key.is_empty()
            || !key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        {
            return None;
        }
        let mut block = vec![];
        while let Some(next) = lines.next_if(|l| l.trim().is_empty() || l.starts_with([' ', '\t']))
        {
            block.push(next.trim());
        }
        while block.last() == Some(&"") {
            block.pop();
        }
        let value = value.trim();
        let text = if value.starts_with('|') {
            block.join("\n")
        } else if value.starts_with('>') || value.is_empty() {
            block.join(if value.is_empty() { "\n" } else { " " })
        } else if let Some(inner) = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
            serde_json::from_str(value).unwrap_or_else(|_| inner.to_owned())
        } else if let Some(inner) = value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
            inner.replace("''", "'")
        } else {
            // A plain value can continue on indented lines.
            std::iter::once(value)
                .chain(block)
                .collect::<Vec<_>>()
                .join(" ")
        };
        fields.insert(key.to_owned(), Value::String(text));
    }
    Some(Value::Object(fields))
}

fn table(text: &str) -> Result<Map<String, Value>> {
    let table: toml::Table = toml::from_str(text).context("Cannot read the TOML")?;
    match serde_json::to_value(table)? {
        Value::Object(fields) => Ok(fields),
        _ => bail!("Cannot read the TOML"),
    }
}

fn take_text(fields: &mut Map<String, Value>, key: &str) -> Result<Option<String>> {
    match fields.remove(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.trim().to_owned()).filter(|t| !t.is_empty())),
        Some(_) => bail!("`{key}` must be text"),
    }
}

// A JSON string is also a valid YAML double-quoted scalar.
fn quote(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLAUDE: &str = "---\nname: reviewer\ndescription: \"Reviews: diffs\"\ntools: Read, Grep\nmodel: sonnet\n---\n\nYou review code.\nBe brief.\n";

    fn agent(to: &str) -> Translation {
        translate(
            "Agent",
            Path::new("/h/.claude/agents/reviewer.md"),
            CLAUDE,
            "Claude Code",
            to,
        )
        .unwrap()
    }

    #[test]
    fn agents_keep_name_description_and_prompt_in_every_format() {
        for to in [
            "claude",
            "cursor",
            "gemini",
            "antigravity",
            "copilot",
            "opencode",
            "kilo",
        ] {
            let t = agent(to);
            let (fields, body) = frontmatter(&t.body).unwrap();
            assert_eq!(body.trim(), "You review code.\nBe brief.", "{to}");
            assert_eq!(fields["description"], "Reviews: diffs", "{to}");
            if matches!(to, "opencode" | "kilo") {
                assert_eq!(t.file, "reviewer.md");
                assert_eq!(fields["mode"], "subagent");
            } else {
                assert_eq!(fields["name"], "reviewer", "{to}");
            }
        }
        assert_eq!(agent("copilot").file, "reviewer.agent.md");

        let codex: toml::Table = toml::from_str(&agent("codex").body).unwrap();
        assert_eq!(codex["name"].as_str(), Some("reviewer"));
        assert_eq!(codex["description"].as_str(), Some("Reviews: diffs"));
        assert_eq!(
            codex["developer_instructions"].as_str(),
            Some("You review code.\nBe brief.")
        );

        let kiro: Value = serde_json::from_str(&agent("kiro").body).unwrap();
        assert_eq!(
            kiro,
            json!({"name":"reviewer","description":"Reviews: diffs","prompt":"You review code.\nBe brief.","tools":["*"]})
        );
    }

    #[test]
    fn the_review_lists_dropped_fields_and_lost_tool_limits() {
        let t = agent("codex");
        assert_eq!(t.dropped, ["model", "tools"]);
        assert!(t.tool_limits);
        let t = translate(
            "Agent",
            Path::new("/p/.opencode/agents/helper.md"),
            "---\ndescription: Helps\nmode: subagent\n---\nHelp.",
            "OpenCode",
            "claude",
        )
        .unwrap();
        assert!(t.dropped.is_empty() && !t.tool_limits);
        assert!(t.body.contains("name: \"helper\""));
    }

    #[test]
    fn codex_and_kiro_agents_translate_back_to_markdown() {
        let codex = "name = \"planner\"\ndescription = \"Plans\"\nmodel = \"gpt-6\"\ndeveloper_instructions = \"\"\"\nPlan first.\n\"\"\"\n";
        let t = translate(
            "Agent",
            Path::new("/h/.codex/agents/planner.toml"),
            codex,
            "Codex",
            "gemini",
        )
        .unwrap();
        assert_eq!(t.file, "planner.md");
        assert!(t.body.ends_with("---\n\nPlan first.\n"));
        assert_eq!(t.dropped, ["model"]);
        let kiro =
            r#"{"name":"docs","description":"Writes docs","prompt":"Write.","tools":["read"]}"#;
        let t = translate(
            "Agent",
            Path::new("/h/.kiro/agents/docs.json"),
            kiro,
            "Kiro",
            "claude",
        )
        .unwrap();
        assert!(t.tool_limits);
        let linked = r#"{"description":"Writes docs","prompt":"file://./docs.md"}"#;
        let error = translate(
            "Agent",
            Path::new("/h/.kiro/agents/docs.json"),
            linked,
            "Kiro",
            "claude",
        );
        assert!(error.err().unwrap().to_string().contains("separate file"));
    }

    #[test]
    fn agents_that_cannot_carry_over_are_refused() {
        for (text, reason) in [
            ("---\nname: x\n---\nBody", "description"),
            ("---\nname: x\ndescription: d\n---\n", "no instructions"),
            (
                "---\nname: Big_Name\ndescription: d\n---\nBody",
                "lowercase",
            ),
            ("---\n  name: [x\n---\nBody", "YAML"),
            ("---\nname: x\ndescription: d\nBody", "closing"),
        ] {
            let error = translate(
                "Agent",
                Path::new("/h/a/x.md"),
                text,
                "Claude Code",
                "codex",
            )
            .err()
            .unwrap()
            .to_string();
            assert!(error.contains(reason), "{error}");
        }
    }

    #[test]
    fn frontmatter_that_only_claude_code_accepts_still_reads() {
        let text = "---\nname: helper\ndescription: Use when: tests fail, or CI is red\ntools:\n  - Read\n  - Grep\nnotes: |\n  First line\n  Second line\nlabel: 'it''s'\n---\nHelp.";
        let (fields, body) = frontmatter(text).unwrap();
        assert_eq!(body, "Help.");
        assert_eq!(fields["description"], "Use when: tests fail, or CI is red");
        assert_eq!(fields["notes"], "First line\nSecond line");
        assert_eq!(fields["label"], "it's");
        let t = translate(
            "Agent",
            Path::new("/h/a/helper.md"),
            text,
            "Claude Code",
            "codex",
        )
        .unwrap();
        assert_eq!(t.dropped, ["label", "notes", "tools"]);
    }

    #[test]
    fn commands_map_their_argument_placeholder() {
        let md = "---\ndescription: Fix an issue\nallowed-tools: Bash(git:*)\n---\nFix issue $ARGUMENTS.\n";
        let t = translate(
            "Command",
            Path::new("/p/.claude/commands/fix.md"),
            md,
            "Claude Code",
            "gemini",
        )
        .unwrap();
        assert_eq!(t.file, "fix.toml");
        let gemini: toml::Table = toml::from_str(&t.body).unwrap();
        assert_eq!(gemini["prompt"].as_str(), Some("Fix issue {{args}}."));
        assert_eq!(gemini["description"].as_str(), Some("Fix an issue"));
        assert!(t.tool_limits);

        let back = translate(
            "Command",
            Path::new("/p/.gemini/commands/fix.toml"),
            &t.body,
            "Gemini CLI",
            "opencode",
        )
        .unwrap();
        assert_eq!(back.file, "fix.md");
        let (fields, body) = frontmatter(&back.body).unwrap();
        assert_eq!(fields["description"], "Fix an issue");
        assert_eq!(body.trim(), "Fix issue $ARGUMENTS.");

        let plain = translate(
            "Command",
            Path::new("/p/.opencode/commands/hi.md"),
            "Say hi.",
            "OpenCode",
            "claude",
        )
        .unwrap();
        assert_eq!(plain.body, "Say hi.\n");
    }

    #[test]
    fn commands_that_would_run_differently_are_refused() {
        for (path, text, to) in [
            ("/c/x.md", "Run !`git status` now", "opencode"),
            ("/c/x.md", "```!\ngit status\n```", "kilo"),
            ("/c/x.md", "Compare $1 with $2", "opencode"),
            ("/c/x.md", "Use $ARGUMENTS[0]", "claude"),
            ("/c/x.md", "---\narguments: [a]\n---\nUse $a", "gemini"),
            ("/c/x.md", "Literal !{rm} text", "gemini"),
            ("/c/x.toml", "prompt = \"Status: !{git status}\"", "claude"),
            ("/c/x.toml", "prompt = \"Read @{README.md}\"", "claude"),
            ("/c/x.toml", "prompt = \"Costs $5\"", "claude"),
        ] {
            assert!(
                translate("Command", Path::new(path), text, "Claude Code", to).is_err(),
                "{text} → {to}"
            );
        }
    }
}
