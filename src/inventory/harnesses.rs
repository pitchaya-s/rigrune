use serde::Serialize;
#[derive(Serialize)]
pub struct Harness {
    pub name: &'static str,
    pub user: &'static str,
    pub project: &'static str,
    pub mcp_user: Option<&'static str>,
    pub mcp_project: Option<&'static str>,
    /// Its skills go into a project as copies, since it skips the links.
    pub project_copies: bool,
}

pub fn harnesses() -> Vec<Harness> {
    [
        (
            "Codex",
            ".codex/skills",
            ".codex/skills",
            Some(".codex/config.toml"),
            Some(".codex/config.toml"),
        ),
        (
            "Claude Code",
            ".claude/skills",
            ".claude/skills",
            Some(".claude.json"),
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
            "_agents/skills",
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
        project_copies: super::links::unread(name, "Skill", true, true).is_some(),
    })
    .collect()
}

/// Every skill folder some harness scans, with the harnesses that read it at
/// home and in a project. Several harnesses also read other tools' folders.
pub fn skill_folders(project: bool) -> Vec<(&'static str, Vec<&'static str>)> {
    let agents = vec![
        "Antigravity",
        "Codex",
        "Cursor",
        "Gemini CLI",
        "GitHub Copilot",
        "Grok",
        "Kilo Code",
        "Kiro",
        "OpenCode",
    ];
    let mut claude = vec!["Claude Code", "Cursor", "Grok", "Kilo Code", "OpenCode"];
    if project {
        claude.push("GitHub Copilot")
    }
    let mut codex = vec!["Codex"];
    if !project {
        codex.push("Cursor")
    }
    let mut folders = vec![
        (".agents/skills", agents),
        (".claude/skills", claude),
        (".codex/skills", codex),
        (".cursor/skills", vec!["Cursor", "Grok"]),
    ];
    for h in harnesses() {
        let dir = if project { h.project } else { h.user };
        if !folders.iter().any(|(d, _)| *d == dir) {
            folders.push((dir, vec![h.name]));
        }
    }
    if project {
        folders.push((".opencode/skill", vec!["OpenCode"]));
    } else {
        folders.extend([
            (".kilocode/skills", vec!["Kilo Code"]),
            (".gemini/antigravity/skills", vec!["Antigravity"]),
            (".gemini/antigravity-cli/skills", vec!["Antigravity"]),
            // OpenCode also scans singular folders and ~/.opencode.
            (".config/opencode/skill", vec!["OpenCode"]),
            (".opencode/skills", vec!["OpenCode"]),
        ]);
    }
    for (_, names) in &mut folders {
        names.sort_unstable();
    }
    folders
}

/// Harnesses that read a skill folder by default.
pub fn readers(path: &str, project: bool) -> Vec<&'static str> {
    skill_folders(project)
        .into_iter()
        .find(|(dir, _)| *dir == path)
        .map(|(_, names)| names)
        .unwrap_or_default()
}
