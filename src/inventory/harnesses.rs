use serde::Serialize;
#[derive(Serialize)]
pub struct Harness {
    pub name: &'static str,
    pub user: &'static str,
    pub project: &'static str,
    pub mcp_user: Option<&'static str>,
    pub mcp_project: Option<&'static str>,
    /// "supported" or "experimental". See `SUPPORTED`.
    pub support: &'static str,
}

/// Harnesses whose file locations and formats the tests cover and whose
/// breakages are fixed first. The others work, but their
/// formats change often and are checked less closely.
pub const SUPPORTED: [&str; 5] = ["Claude Code", "Codex", "Cursor", "Gemini CLI", "OpenCode"];
pub fn support(name: &str) -> &'static str {
    if SUPPORTED.contains(&name) {
        "supported"
    } else {
        "experimental"
    }
}

pub fn harnesses() -> Vec<Harness> {
    let shared = ".agents/skills";
    [
        (
            "Codex",
            shared,
            shared,
            Some(".codex/config.toml"),
            Some(".codex/config.toml"),
        ),
        (
            "Claude Code",
            ".claude/skills",
            ".claude/skills",
            None,
            Some(".mcp.json"),
        ),
        (
            "OpenCode",
            ".config/opencode/skills",
            ".opencode/skills",
            Some(".config/opencode/opencode.json"),
            Some("opencode.json"),
        ),
        (
            "Kiro",
            ".kiro/skills",
            ".kiro/skills",
            Some(".kiro/settings/mcp.json"),
            Some(".kiro/settings/mcp.json"),
        ),
        (
            "Antigravity",
            ".gemini/config/skills",
            shared,
            Some(".gemini/config/mcp_config.json"),
            None,
        ),
        (
            "GitHub Copilot",
            ".copilot/skills",
            ".github/skills",
            Some(".copilot/mcp-config.json"),
            Some(".github/mcp.json"),
        ),
        (
            "Kilo Code",
            ".kilo/skills",
            ".kilo/skills",
            Some(".config/kilo/kilo.jsonc"),
            Some("kilo.jsonc"),
        ),
        (
            "Gemini CLI",
            ".gemini/skills",
            ".gemini/skills",
            Some(".gemini/settings.json"),
            Some(".gemini/settings.json"),
        ),
        (
            "Cursor",
            ".cursor/skills",
            ".cursor/skills",
            Some(".cursor/mcp.json"),
            Some(".cursor/mcp.json"),
        ),
        (
            "Windsurf",
            ".codeium/windsurf/skills",
            ".windsurf/skills",
            None,
            None,
        ),
        ("Cline", ".cline/skills", ".cline/skills", None, None),
        ("Pi", ".pi/agent/skills", ".pi/skills", None, None),
        ("Amp", ".config/agents/skills", shared, None, None),
        ("Goose", shared, shared, None, None),
        ("Hermes", ".hermes/skills", ".hermes/skills", None, None),
        ("OpenClaw", ".openclaw/skills", "skills", None, None),
        (
            "Grok",
            ".grok/skills",
            ".grok/skills",
            Some(".grok/config.toml"),
            Some(".grok/config.toml"),
        ),
    ]
    .into_iter()
    .map(|(name, user, project, mcp_user, mcp_project)| Harness {
        name,
        user,
        project,
        mcp_user,
        mcp_project,
        support: support(name),
    })
    .collect()
}

pub fn readers(path: &str, project: bool) -> Vec<&'static str> {
    let mut names: Vec<_> = harnesses()
        .into_iter()
        .filter(|h| {
            if project {
                h.project == path
            } else {
                h.user == path
            }
        })
        .map(|h| h.name)
        .collect();
    match path {
        ".agents/skills" => names.extend([
            "GitHub Copilot",
            "Kiro",
            "Gemini CLI",
            "OpenCode",
            "Kilo Code",
            "Cline",
            "OpenClaw",
            if project { "Hermes" } else { "Grok" },
        ]),
        ".claude/skills" => {
            names.extend(["OpenCode", "Kilo Code", "Grok"]);
            if project {
                names.push("GitHub Copilot")
            }
        }
        _ => (),
    }
    names.sort();
    names.dedup();
    names
}
