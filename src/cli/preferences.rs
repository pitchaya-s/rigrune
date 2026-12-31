//! The settings someone can change from a terminal, as the app's Settings
//! names them. The app keeps more under the same roof, such as column widths.
use super::client::{safe, set, write_line};
use anyhow::{Result, bail, ensure};
use serde_json::{Value, json};

struct Setting {
    key: &'static str,
    /// What to type, with the default first. Empty when it's a number.
    choices: &'static [&'static str],
    about: &'static str,
}

const fn setting(
    key: &'static str,
    choices: &'static [&'static str],
    about: &'static str,
) -> Setting {
    Setting {
        key,
        choices,
        about,
    }
}

const ON: &[&str] = &["on", "off"];
const OFF: &[&str] = &["off", "on"];
/// The app stores this order as an empty string.
const RECOMMENDED: &str = "recommended";
const RELATED: &str = "discover:relatedCount";

const PANELS: [(&str, &[Setting]); 5] = [
    (
        "Appearance",
        &[
            setting("theme", &["system", "light", "dark"], "Theme"),
            setting(
                "accent",
                &["Teal", "Violet", "Blue", "Rose"],
                "Accent color",
            ),
            setting(
                "motion",
                &["system", "off", "subtle", "full"],
                "How much the app moves",
            ),
        ],
    ),
    (
        "Interface",
        &[
            setting("sidebar:counts", ON, "Show totals in the sidebar"),
            setting("library:details", ON, "Show the details panel"),
            setting("library:compact", OFF, "Fit more resources on screen"),
            setting(
                "library:confirm-delete",
                ON,
                "Ask before deleting a resource",
            ),
        ],
    ),
    (
        "Editor",
        &[
            setting("editor:fontSize", &["14", "12", "16", "18"], "Font size"),
            setting("editor:wrap", ON, "Wrap long lines"),
        ],
    ),
    (
        "Privacy",
        &[
            setting(
                "secrets:hide",
                ON,
                "Take secrets out of server output and what you share",
            ),
            setting(
                "sessions:search",
                ON,
                "Keep messages on this computer to search sessions",
            ),
            setting(
                "suggestions:update",
                ON,
                "Get new counts of what public projects use each week",
            ),
            setting(
                "editor:private",
                OFF,
                "Open files with account details, read-only",
            ),
        ],
    ),
    (
        "Workspace",
        &[
            setting("discover:view", &["list", "grid"], "Marketplace layout"),
            setting(
                "discover:sort",
                &[RECOMMENDED, "installs", "name", "publisher"],
                "Sort results",
            ),
            setting("discover:hideOwned", OFF, "Hide results you already have"),
            setting(RELATED, &[], "Related skills per section"),
            setting("discover:skills.sh", ON, "Search skills.sh"),
            setting("discover:skillsmp", ON, "Search SkillsMP"),
            setting("discover:agentskills", ON, "Search AgentSkills.in"),
            setting("discover:copilot", ON, "Search Awesome Copilot"),
            setting("discover:plugins", ON, "Search Claude Code plugins"),
            setting("discover:aitmpl", ON, "Search aitmpl.com"),
            setting("discover:claudeskills", ON, "Search claudeskills.info"),
            setting("discover:mcpRegistry", ON, "Search the MCP Registry"),
            setting("discover:githubMcp", ON, "Search GitHub's MCP Registry"),
            setting("discover:docker", ON, "Search Docker's MCP catalog"),
            setting(
                "deploy:group",
                &["collection", "location"],
                "What the rows in Everywhere are grouped by",
            ),
            setting(
                "accounts:switching",
                ON,
                "Save accounts and switch between them",
            ),
        ],
    ),
];

pub(super) fn keys() -> impl Iterator<Item = (&'static str, &'static str)> {
    let settings = PANELS.iter().flat_map(|(_, settings)| settings.iter());
    settings.map(|setting| (setting.key, setting.about))
}

fn find(key: &str) -> Option<&'static Setting> {
    let mut settings = PANELS.iter().flat_map(|(_, settings)| settings.iter());
    settings.find(|setting| setting.key.eq_ignore_ascii_case(key))
}

fn shown(setting: &Setting, value: &Value) -> String {
    match value {
        Value::Null => setting.choices.first().unwrap_or(&"6").to_string(),
        Value::Bool(on) => if *on { "on" } else { "off" }.into(),
        Value::String(s) if s.is_empty() => RECOMMENDED.into(),
        Value::String(s) => safe(s),
        other => other.to_string(),
    }
}

/// What to store for what someone typed. JSON works too.
fn parsed(setting: &Setting, typed: &str) -> Option<Value> {
    if setting.choices.is_empty() {
        return typed
            .parse::<u64>()
            .ok()
            .filter(|n| *n > 0)
            .map(Value::from);
    }
    let on_off = setting.choices.contains(&"on");
    let typed = match typed.trim_matches('"') {
        "true" | "yes" if on_off => "on",
        "false" | "no" if on_off => "off",
        "" => RECOMMENDED,
        other => other,
    };
    let mut choices = setting.choices.iter();
    let choice = choices.find(|choice| choice.eq_ignore_ascii_case(typed))?;
    Some(match *choice {
        "on" if on_off => json!(true),
        "off" if on_off => json!(false),
        RECOMMENDED => json!(""),
        number if number.parse::<u64>().is_ok() => json!(number.parse::<u64>().ok()),
        word => json!(word),
    })
}

pub(super) fn list(saved: &Value) -> Result<()> {
    let settings = || PANELS.iter().flat_map(|(_, settings)| settings.iter());
    let value = |setting: &Setting| shown(setting, &saved[setting.key]);
    let key = settings().map(|s| s.key.len()).max().unwrap_or(0);
    let wide = settings().map(|s| value(s).len()).max().unwrap_or(0);
    for (panel, settings) in PANELS {
        write_line(panel)?;
        for setting in settings {
            let value = value(setting);
            let choices = match setting.choices {
                [] => ": a number above 0".into(),
                ["on", _] | ["off", "on"] => String::new(),
                all => format!(": {}", all.join(", ")),
            };
            write_line(format!(
                "  {:key$}  {value:wide$}  {}{choices}",
                setting.key, setting.about
            ))?;
        }
        write_line("")?;
    }
    write_line(
        "Change one with rigrune settings set KEY VALUE.\nHarnesses, budgets and machines have their own commands: harness, budget and machine.",
    )
}

/// Save what someone typed. Returns the key and what is stored for it.
pub(super) fn change(key: &str, typed: &str) -> Result<(String, Value)> {
    let Some(setting) = find(key) else {
        // Scripts can also set what the app keeps for itself.
        let value = serde_json::from_str(typed).unwrap_or_else(|_| json!(typed));
        ensure!(
            set(key, value.clone()).is_ok(),
            "No setting is called {key}, or it doesn't take that. Run rigrune settings to see them."
        );
        return Ok((key.into(), value));
    };
    let Some(value) = parsed(setting, typed) else {
        match setting.choices.split_last() {
            None => bail!("{} takes a number above 0.", setting.key),
            Some((last, rest)) => {
                bail!("{} takes {} or {last}.", setting.key, rest.join(", "))
            }
        }
    };
    set(setting.key, value.clone())?;
    Ok((setting.key.into(), value))
}

pub(super) fn describe(key: &str, value: &Value) -> String {
    match find(key) {
        Some(setting) => format!("{} is {}.", setting.key, shown(setting, value)),
        None => format!("{key} is {value}."),
    }
}
