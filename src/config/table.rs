//! What every shared setting is called in each harness. This is the only
//! place that knows their names and values.
use super::docs::{DENIED, Docs, split};
use serde_json::{Value, json};

pub(super) enum Kind {
    /// One of these, by its name in the file and in the app.
    Choice(&'static [(&'static str, &'static str)]),
    Switch,
    /// A number of days, or `forever`.
    Days,
    /// Whatever the harness calls it.
    Text,
}

pub(super) struct Setting {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    pub kind: Kind,
}

pub(super) const SWITCH: [(&str, &str); 2] = [("on", "On"), ("off", "Off")];
/// Takes a harness's own value out, so that its default counts.
pub(super) const DEFAULT: &str = "default";
pub(super) const FOREVER: &str = "forever";

const EFFORT: [(&str, &str); 5] = [
    ("low", "Low"),
    ("medium", "Medium"),
    ("high", "High"),
    ("xhigh", "Extra high"),
    ("max", "Max"),
];
const APPROVALS: [(&str, &str); 5] = [
    ("plan", "Plan first"),
    ("ask", "Ask"),
    ("edits", "Allow edits"),
    ("auto", "Auto"),
    ("all", "Allow all"),
];
const THEME: [(&str, &str); 3] = [("auto", "Auto"), ("light", "Light"), ("dark", "Dark")];

macro_rules! settings {
    ($($group:literal { $($id:literal $name:literal $kind:expr, $about:literal;)* })*) => {
        pub(super) const GROUPS: &[(&str, &[Setting])] = &[
            $(($group, &[$(Setting { id: $id, name: $name, about: $about, kind: $kind },)*]),)*
        ];
    };
}
settings! {
    "Model" {
        "model" "Model" Kind::Text, "The model a new session starts with, as the harness names it.";
        "effort" "Effort" Kind::Choice(&EFFORT), "How much the model thinks before it answers.";
        "thinking" "Show thinking" Kind::Switch, "Show what the model thinks, not only its answer.";
    }
    "Access" {
        "approvals" "Approvals" Kind::Choice(&APPROVALS), "What a harness may do without asking you. With Auto, a model checks each step and asks about the risky ones.";
        "sandbox" "Sandbox" Kind::Switch, "Run commands where they can only change the project.";
        "network" "Network in sandbox" Kind::Switch, "Let commands in the sandbox reach the internet.";
        "search" "Web search" Kind::Switch, "Let the agent search the web.";
        "gitignore" "Skip ignored files" Kind::Switch, "Leave files in .gitignore out of file searches.";
    }
    "Privacy" {
        "credit" "Credit in commits" Kind::Switch, "Name the harness as an author of the commits and pull requests it writes.";
        "telemetry" "Telemetry" Kind::Switch, "Send usage data to the maker of the harness.";
        "sharing" "Sessions online" Kind::Switch, "Let a harness put sessions online, to share them or open them elsewhere.";
        "surveys" "Feedback surveys" Kind::Switch, "Ask you how a session went.";
    }
    "Sessions" {
        "memory" "Memory" Kind::Switch, "Let the harness keep notes for later sessions.";
        "compact" "Compact when full" Kind::Switch, "Summarize the conversation when it gets too long for the model.";
        "checkpoints" "Checkpoints" Kind::Switch, "Save files before each edit, so that you can go back.";
        "keep" "Keep sessions" Kind::Days, "How long old sessions stay on this computer.";
    }
    "Interface" {
        "updates" "Update itself" Kind::Switch, "Look for new versions of the harness when it starts.";
        "notifications" "Notifications" Kind::Switch, "Tell you when a harness is done or needs an answer.";
        "theme" "Theme" Kind::Choice(&THEME), "Colors in the terminal.";
        "vim" "Vim keys" Kind::Switch, "Edit the prompt with Vim keys.";
        "tips" "Tips" Kind::Switch, "Show tips at the start or while you wait.";
        "motion" "Animations" Kind::Switch, "Show moving spinners and effects.";
        "reader" "Screen reader" Kind::Switch, "Show plain text that a screen reader can follow.";
    }
}

pub(super) fn settings() -> impl Iterator<Item = &'static Setting> {
    GROUPS.iter().flat_map(|(_, settings)| *settings)
}

impl Setting {
    pub(super) fn find(id: &str) -> Option<&'static Self> {
        settings().find(|setting| setting.id == id)
    }
    pub(super) fn choices(&self) -> &'static [(&'static str, &'static str)] {
        match self.kind {
            Kind::Choice(choices) => choices,
            Kind::Switch => &SWITCH,
            Kind::Days | Kind::Text => &[],
        }
    }
    /// How a value reads in a sentence.
    pub(super) fn label(&self, value: &str) -> String {
        if value == DEFAULT {
            return "the default".into();
        }
        let known = self.choices().iter().find(|(id, _)| *id == value);
        match (known, &self.kind) {
            (Some((_, label)), _) => (*label).into(),
            (None, Kind::Days) if value == "1" => "1 day".into(),
            (None, Kind::Days) if value == FOREVER => "Forever".into(),
            (None, Kind::Days) => format!("{value} days"),
            _ => value.into(),
        }
    }
    /// Values worth trying when working out what a harness has now.
    pub(super) fn known(&self) -> Vec<&'static str> {
        match self.kind {
            Kind::Days => vec![FOREVER],
            _ => self.choices().iter().map(|(id, _)| *id).collect(),
        }
    }
}

/// What has to be in a file.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Put {
    /// Any of these will do, where null is nothing at all. The first one is
    /// written.
    Any(Vec<Value>),
    /// Anything but the first, where the second one is written.
    But(Value, Value),
    /// Taken out if it is this.
    Not(Value),
    Gone,
    /// A list with, or without, this entry.
    Has(&'static str),
    Lacks(&'static str),
    /// What a tool may do in OpenCode and Kilo Code, next to its rules.
    Tool(&'static str),
    Untool,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Key {
    /// Which of the harness's documents.
    pub slot: usize,
    pub path: Vec<String>,
    pub put: Put,
}

pub(super) struct Way {
    pub keys: Vec<Key>,
    /// What else someone should know before they choose this.
    pub note: Option<&'static str>,
}

/// The harnesses, with their names in the file and the documents each one
/// keeps settings in. A document can be spread over several files, where a
/// later one counts more. The number is the one to make.
pub(super) struct Host {
    pub harness: &'static str,
    pub id: &'static str,
    pub docs: &'static [(&'static [&'static str], usize)],
}

pub(super) const HOSTS: [Host; 10] = [
    Host {
        harness: "Claude Code",
        id: "claude",
        docs: &[(&[".claude/settings.json"], 0)],
    },
    Host {
        harness: "Codex",
        id: "codex",
        docs: &[(&[".codex/config.toml"], 0)],
    },
    Host {
        harness: "OpenCode",
        id: "opencode",
        docs: &[
            (
                &[
                    ".config/opencode/config.json",
                    ".config/opencode/opencode.json",
                    ".config/opencode/opencode.jsonc",
                ],
                1,
            ),
            (
                &[".config/opencode/tui.json", ".config/opencode/tui.jsonc"],
                0,
            ),
        ],
    },
    Host {
        harness: "Cursor",
        id: "cursor",
        docs: &[(&[".cursor/cli-config.json"], 0)],
    },
    Host {
        harness: "GitHub Copilot",
        id: "copilot",
        docs: &[(&[".copilot/settings.json"], 0)],
    },
    Host {
        harness: "Antigravity",
        id: "antigravity",
        docs: &[(&[".gemini/antigravity-cli/settings.json"], 0)],
    },
    Host {
        harness: "Gemini CLI",
        id: "gemini",
        docs: &[(&[".gemini/settings.json"], 0)],
    },
    Host {
        harness: "Kiro",
        id: "kiro",
        docs: &[
            (&[".kiro/settings/cli.json"], 0),
            (&[".kiro/settings/sandbox.json"], 0),
            (&[".kiro/settings/permissions.yaml"], 0),
            (&[".kiro/settings/kiro_cli_theme.json"], 0),
        ],
    },
    Host {
        harness: "Kilo Code",
        id: "kilo",
        docs: &[
            (
                &[
                    ".config/kilo/config.json",
                    ".config/kilo/kilo.json",
                    ".config/kilo/kilo.jsonc",
                    ".config/kilo/opencode.json",
                    ".config/kilo/opencode.jsonc",
                ],
                2,
            ),
            (&[".config/kilo/tui.json", ".config/kilo/tui.jsonc"], 0),
        ],
    },
    Host {
        harness: "Grok",
        id: "grok",
        docs: &[(&[".grok/config.toml"], 0)],
    },
];

fn any(path: &str, values: &[&str]) -> Key {
    let values = values.iter().map(|value| json!(value)).collect();
    put(path, Put::Any(values))
}
fn is(path: &str, value: impl Into<Value>) -> Key {
    put(path, Put::Any(vec![value.into()]))
}
fn put(path: &str, put: Put) -> Key {
    Key {
        slot: 0,
        path: split(path),
        put,
    }
}
fn not(path: &str, value: impl Into<Value>) -> Key {
    self::put(path, Put::Not(value.into()))
}
fn gone(path: &str) -> Key {
    put(path, Put::Gone)
}
/// The same key in another document of the harness.
fn of(slot: usize, key: Key) -> Key {
    Key { slot, ..key }
}
/// A variable that turns something off.
fn unless(on: bool, name: &str) -> Key {
    let path = format!("env/{name}");
    match on {
        true => gone(&path),
        false => any(&path, &["1", "true"]),
    }
}

/// Whether Claude Code runs commands in its sandbox without asking.
const SANDBOXED: &str = "sandbox/autoAllowBashIfSandboxed";
pub(super) const NONE: &str = "It has no setting for this";

/// What to write so that a harness has `setting` at `value`, or why it can't.
/// `docs` is what its files say now.
pub(super) fn way(
    harness: &str,
    setting: &Setting,
    value: &str,
    docs: &Docs,
) -> Result<Way, &'static str> {
    if value == DEFAULT {
        return defaults(harness, setting, docs);
    }
    let mut note = None;
    let on = value == "on";
    let flip = |path: &str| vec![is(path, on)];
    let against = |path: &str| vec![is(path, !on)];
    let days = value.parse::<u64>().ok();
    let keys = match (harness, setting.id) {
        ("Claude Code", "model") => vec![is("model", value)],
        ("Claude Code", "effort") => {
            let level = match value {
                "max" => {
                    note = Some(
                        "Extra high is the most that Claude Code saves. Max lasts for one session.",
                    );
                    "xhigh"
                }
                level => level,
            };
            let mut keys = vec![];
            for model in claude_models(docs) {
                keys.push(is(&format!("modelSettings/{model}/effortLevel"), level));
            }
            keys.push(is("effortLevel", level));
            keys
        }
        ("Claude Code", "thinking") => flip("showThinkingSummaries"),
        ("Claude Code", "approvals") => {
            let mode = "permissions/defaultMode";
            let mut keys = vec![match value {
                "plan" => is(mode, "plan"),
                "ask" => any(mode, &["default", "manual"]),
                "edits" => is(mode, "acceptEdits"),
                "auto" => is(mode, "auto"),
                _ => is(mode, "bypassPermissions"),
            }];
            // It runs commands in its sandbox without asking otherwise.
            let sandboxed = docs.get(0, "sandbox/enabled") == Some(&json!(true));
            match value {
                "ask" if sandboxed => keys.push(is(SANDBOXED, false)),
                "auto" | "all" => keys.push(not(SANDBOXED, false)),
                _ => (),
            }
            keys
        }
        ("Claude Code", "sandbox") => {
            let mut keys = flip("sandbox/enabled");
            let mode = docs
                .get(0, "permissions/defaultMode")
                .and_then(Value::as_str);
            if on && matches!(mode, Some("default" | "manual")) {
                keys.push(is(SANDBOXED, false));
            } else if on && docs.get(0, SANDBOXED) != Some(&json!(false)) {
                note = Some(
                    "Claude Code runs commands in its sandbox without asking, unless Approvals is Ask.",
                );
            }
            keys
        }
        ("Claude Code", "network") => {
            return Err("It asks about each new address, so there is nothing to turn on or off");
        }
        ("Claude Code", "search") => vec![put(
            "permissions/deny",
            match on {
                true => Put::Lacks("WebSearch"),
                false => Put::Has("WebSearch"),
            },
        )],
        ("Claude Code", "gitignore") => flip("respectGitignore"),
        ("Claude Code", "credit") if on => vec![
            not("attribution/commit", ""),
            not("attribution/pr", ""),
            not("attribution/sessionUrl", false),
            not("includeCoAuthoredBy", false),
        ],
        ("Claude Code", "credit") => vec![
            is("attribution/commit", ""),
            is("attribution/pr", ""),
            is("attribution/sessionUrl", false),
        ],
        ("Claude Code", "telemetry") => {
            if !on {
                note = Some(
                    "Claude Code then also stops loading the switches for features that arrive gradually.",
                );
            }
            vec![
                unless(on, "DISABLE_TELEMETRY"),
                unless(on, "DISABLE_ERROR_REPORTING"),
            ]
        }
        ("Claude Code", "surveys") => vec![unless(on, "CLAUDE_CODE_DISABLE_FEEDBACK_SURVEY")],
        ("Claude Code", "memory") => flip("autoMemoryEnabled"),
        ("Claude Code", "compact") => flip("autoCompactEnabled"),
        ("Claude Code", "checkpoints") => flip("fileCheckpointingEnabled"),
        // It always deletes old sessions at some point.
        ("Claude Code", "keep") => vec![is("cleanupPeriodDays", days.unwrap_or(LONG))],
        ("Claude Code", "updates") => vec![unless(on, "DISABLE_AUTOUPDATER")],
        ("Claude Code", "notifications") => {
            let (path, off) = ("preferredNotifChannel", json!("notifications_disabled"));
            vec![match on {
                true => put(path, Put::But(off, json!("auto"))),
                false => is(path, off),
            }]
        }
        ("Claude Code", "theme") => vec![match value {
            "auto" => is("theme", "auto"),
            "light" => any("theme", &["light", "light-daltonized", "light-ansi"]),
            _ => any("theme", &["dark", "dark-daltonized", "dark-ansi"]),
        }],
        ("Claude Code" | "GitHub Copilot", "vim") => {
            vec![is("editorMode", if on { "vim" } else { "normal" })]
        }
        ("Claude Code", "tips") => flip("spinnerTipsEnabled"),
        ("Claude Code", "motion") => against("prefersReducedMotion"),
        ("Claude Code", "reader") => flip("axScreenReader"),

        ("Codex", "model") => vec![is("model", value)],
        ("Codex", "effort") => vec![is("model_reasoning_effort", value)],
        ("Codex", "thinking") => against("hide_agent_reasoning"),
        ("Codex", "approvals") => {
            let (policy, reviewer) = ("approval_policy", "approvals_reviewer");
            let ask = |who: Vec<Value>, sandbox: &str| {
                vec![
                    is(policy, "on-request"),
                    put(reviewer, Put::Any(who)),
                    is("sandbox_mode", sandbox),
                ]
            };
            let user = || vec![json!("user"), Value::Null];
            match value {
                "plan" => return Err("It can't start in plan mode. Press Shift+Tab there"),
                "ask" => ask(user(), "read-only"),
                "edits" => {
                    note =
                        Some("Codex also runs commands that stay in its sandbox without asking.");
                    ask(user(), "workspace-write")
                }
                "auto" => ask(vec![json!("auto_review")], "workspace-write"),
                _ => {
                    note = Some(
                        "Codex never asks then. What its sandbox stops still fails, unless Sandbox is off.",
                    );
                    vec![is(policy, "never")]
                }
            }
        }
        ("Codex", "sandbox") => vec![match on {
            true => any("sandbox_mode", &["workspace-write", "read-only"]),
            false => is("sandbox_mode", "danger-full-access"),
        }],
        ("Codex", "network") => flip("sandbox_workspace_write/network_access"),
        ("Codex", "search") => vec![match on {
            true => put("web_search", Put::But(json!("disabled"), json!("cached"))),
            false => is("web_search", "disabled"),
        }],
        ("Codex", "credit") => {
            return Err("It follows the setting of your ChatGPT workspace");
        }
        ("Codex", "telemetry") => flip("analytics/enabled"),
        ("Codex", "memory") => flip("features/memories"),
        ("Codex", "updates") => flip("check_for_update_on_startup"),
        ("Codex", "notifications") => vec![match on {
            true => put("tui/notifications", Put::But(json!(false), json!(true))),
            false => is("tui/notifications", false),
        }],
        ("Codex", "vim") => flip("tui/vim_mode_default"),
        ("Codex", "tips") => flip("tui/show_tooltips"),
        ("Codex", "motion") => flip("tui/animations"),

        ("OpenCode" | "Kilo Code", "model") => {
            if !value.contains('/') {
                return Err("Write the model as provider/model");
            }
            vec![is("model", value)]
        }
        ("OpenCode" | "Kilo Code", "approvals") => {
            if docs.get(0, "permissions").is_some() {
                return Err("Its permissions are a list, which RigRune doesn't change here");
            }
            let tools = |edit, bash| {
                vec![
                    put("permission/edit", Put::Tool(edit)),
                    put("permission/bash", Put::Tool(bash)),
                    not("default_agent", "plan"),
                ]
            };
            match value {
                "plan" => vec![is("default_agent", "plan")],
                "ask" => tools("ask", "ask"),
                "edits" => tools("allow", "ask"),
                "auto" => return Err("It has no model that checks each step"),
                _ => tools("allow", "allow"),
            }
        }
        ("OpenCode" | "Kilo Code", "sandbox" | "network") => {
            return Err("It runs commands without a sandbox");
        }
        ("OpenCode", "search") => vec![match on {
            true => not("permission/websearch", "deny"),
            false => put("permission/websearch", Put::Tool("deny")),
        }],
        ("Kilo Code", "search") => flip("web_search"),
        ("OpenCode" | "Kilo Code", "sharing") => vec![match on {
            true => any("share", &["manual", "auto"]),
            false => is("share", "disabled"),
        }],
        ("Kilo Code", "telemetry") => flip("experimental/openTelemetry"),
        ("OpenCode" | "Kilo Code", "compact") => flip("compaction/auto"),
        ("OpenCode" | "Kilo Code", "checkpoints") => flip("snapshot"),
        ("Kilo Code", "keep") => match days {
            Some(days) => vec![
                is("retention/enabled", true),
                is("retention/maxAgeDays", days),
            ],
            None => vec![is("retention/enabled", false)],
        },
        ("OpenCode" | "Kilo Code", "updates") => vec![match on {
            true => put("autoupdate", Put::But(json!(false), json!(true))),
            false => is("autoupdate", false),
        }],
        ("OpenCode" | "Kilo Code", "notifications") => vec![of(1, is("attention/enabled", on))],

        ("Cursor", "approvals") => vec![is(
            "approvalMode",
            match value {
                "ask" => "allowlist",
                "auto" => "auto-review",
                "all" => "unrestricted",
                _ => return Err("It can't do this. Choose Ask, Auto or Allow all"),
            },
        )],
        ("Cursor", "sandbox") => vec![is("sandbox/mode", if on { "enabled" } else { "disabled" })],
        ("Cursor", "credit") => vec![
            is("attribution/attributeCommitsToAgent", on),
            is("attribution/attributePRsToAgent", on),
        ],
        ("Cursor", "vim") => flip("editor/vimMode"),

        ("GitHub Copilot", "model") => vec![is("model", value)],
        ("GitHub Copilot", "effort") => vec![is("effortLevel", value)],
        ("GitHub Copilot", "thinking") => flip("showReasoning"),
        ("GitHub Copilot", "approvals") => {
            let mode = |mode: &str| {
                vec![
                    is("defaultPermissionMode", mode),
                    not("defaultMode", "plan"),
                ]
            };
            match value {
                "plan" => vec![is("defaultMode", "plan")],
                "ask" => mode("manual"),
                "edits" => return Err("It can't allow edits and still ask about commands"),
                "auto" => mode("assisted"),
                _ => mode("allow-all"),
            }
        }
        ("GitHub Copilot", "sandbox") => flip("sandbox/enabled"),
        ("GitHub Copilot", "network") => flip("sandbox/userPolicy/network/allowOutbound"),
        ("GitHub Copilot", "gitignore") => flip("respectGitignore"),
        ("GitHub Copilot", "credit") => flip("includeCoAuthoredBy"),
        ("GitHub Copilot", "sharing") => flip("remoteExport"),
        ("GitHub Copilot", "memory") => flip("memory"),
        ("GitHub Copilot", "updates") => flip("autoUpdate"),
        ("GitHub Copilot", "notifications") => flip("notifications"),
        ("GitHub Copilot", "tips") => flip("showTipsOnStartup"),
        ("GitHub Copilot", "reader") => flip("screenReader"),

        ("Antigravity", "model") => vec![is("model", value)],
        ("Antigravity", "effort") => {
            return Err("Its models have the effort in their name, such as Gemini Helium (High)");
        }
        ("Antigravity", "thinking") => flip("showThinking"),
        ("Antigravity", "approvals") => {
            let mode = |mode: &str| {
                vec![
                    is("agentMode", mode),
                    any("toolPermission", &["request-review", "strict"]),
                ]
            };
            match value {
                "plan" => mode("plan"),
                "ask" => mode(""),
                "edits" => mode("accept-edits"),
                "auto" => {
                    note = Some("Antigravity needs its sandbox for this.");
                    let mut keys = mode("auto");
                    keys.push(is("enableTerminalSandbox", true));
                    keys
                }
                _ => vec![is("agentMode", ""), is("toolPermission", "always-proceed")],
            }
        }
        ("Antigravity", "sandbox") => flip("enableTerminalSandbox"),
        ("Antigravity", "telemetry") => {
            return Err("Choose it under /config there. It's saved with your account");
        }
        ("Antigravity", "surveys") => flip("showFeedbackSurvey"),
        ("Antigravity", "updates") => {
            return Err("Set the variable AGY_CLI_DISABLE_AUTO_UPDATE to 1 in your shell instead");
        }
        ("Antigravity", "notifications") => flip("notifications"),
        ("Antigravity", "theme") => vec![match value {
            "auto" => any("colorScheme", &["adaptive", "terminal"]),
            "light" => any(
                "colorScheme",
                &["light", "solarized light", "colorblind-friendly light"],
            ),
            _ => any(
                "colorScheme",
                &[
                    "dark",
                    "solarized dark",
                    "colorblind-friendly dark",
                    "tokyo night",
                ],
            ),
        }],
        ("Antigravity", "vim") => vec![is("editorMode", if on { "vim" } else { "default" })],
        ("Antigravity", "tips") => flip("showTips"),
        ("Antigravity", "motion") => vec![match on {
            true => put("runningLightSpeed", Put::But(json!("off"), json!("medium"))),
            false => is("runningLightSpeed", "off"),
        }],

        ("Gemini CLI", "model") => vec![is("model/name", value)],
        ("Gemini CLI", "thinking") => {
            vec![is("ui/inlineThinkingMode", if on { "full" } else { "off" })]
        }
        ("Gemini CLI", "approvals") => vec![is(
            "general/defaultApprovalMode",
            match value {
                "plan" => "plan",
                "ask" => "default",
                "edits" => "auto_edit",
                "auto" => return Err("It has no model that checks each step"),
                _ => return Err("It allows this only when you start it with --yolo"),
            },
        )],
        ("Gemini CLI", "sandbox") => flip("security/toolSandboxing"),
        ("Gemini CLI", "network") => flip("tools/sandboxNetworkAccess"),
        ("Gemini CLI", "search") => vec![put(
            "tools/exclude",
            match on {
                true => Put::Lacks("google_web_search"),
                false => Put::Has("google_web_search"),
            },
        )],
        ("Gemini CLI", "gitignore") => flip("context/fileFiltering/respectGitIgnore"),
        ("Gemini CLI", "telemetry") => flip("privacy/usageStatisticsEnabled"),
        ("Gemini CLI", "memory") => flip("experimental/autoMemory"),
        ("Gemini CLI", "checkpoints") => flip("general/checkpointing/enabled"),
        ("Gemini CLI", "keep") => match days {
            Some(days) => vec![
                is("general/sessionRetention/enabled", true),
                is("general/sessionRetention/maxAge", format!("{days}d")),
            ],
            None => vec![is("general/sessionRetention/enabled", false)],
        },
        ("Gemini CLI", "updates") => flip("general/enableAutoUpdate"),
        ("Gemini CLI", "notifications") => flip("general/enableNotifications"),
        ("Gemini CLI", "theme") => match value {
            "auto" => vec![is("ui/autoThemeSwitching", true)],
            "light" => vec![
                is("ui/autoThemeSwitching", false),
                is("ui/theme", "Default Light"),
            ],
            _ => vec![
                is("ui/autoThemeSwitching", false),
                is("ui/theme", "Default"),
            ],
        },
        ("Gemini CLI", "vim") => flip("general/vimMode"),
        ("Gemini CLI", "tips") => against("ui/hideTips"),
        ("Gemini CLI", "motion") => flip("ui/showSpinner"),
        ("Gemini CLI", "reader") => flip("ui/accessibility/screenReader"),

        ("Kiro", "model") => vec![is("chat.defaultModel", value)],
        ("Kiro", "effort") => {
            let model = docs.get(0, "chat.defaultModel").and_then(Value::as_str);
            let family = match model {
                Some(model) if model.starts_with("claude") => "output_config",
                Some(model) if model.starts_with("gpt") => "reasoning",
                _ => {
                    return Err(
                        "It keeps one for each model. Choose a Claude or GPT model for it first",
                    );
                }
            };
            let model = model.unwrap_or_default();
            vec![is(
                &format!("chat.modelDefaults/{model}/{family}/effort"),
                value,
            )]
        }
        ("Kiro", "thinking") => flip("chat.showThinking"),
        ("Kiro", "approvals") => {
            let presets = ["edit-workspace", "approve-for-me", "allow-all"];
            let chosen = match value {
                "plan" => return Err("It can't start in plan mode"),
                "ask" => "",
                "edits" => presets[0],
                "auto" => presets[1],
                _ => presets[2],
            };
            let keys = presets.map(|preset| match preset == chosen {
                true => put("policies", Put::Has(preset)),
                false => put("policies", Put::Lacks(preset)),
            });
            keys.map(|key| of(2, key)).into()
        }
        ("Kiro", "search") => vec![of(
            2,
            put(
                DENIED,
                match on {
                    true => Put::Lacks("web_search"),
                    false => Put::Has("web_search"),
                },
            ),
        )],
        ("Kiro", "sandbox") => vec![of(1, is("enabled", on))],
        ("Kiro", "network") => vec![of(
            1,
            match on {
                true => any("networkAccess", &["DEFAULT_ALLOWED", "COMMON_DEPENDENCIES"]),
                false => is("networkAccess", "DEFAULT_BLOCKED"),
            },
        )],
        ("Kiro", "telemetry") if on => vec![is("telemetry.enabled", true)],
        ("Kiro", "telemetry") => vec![
            is("telemetry.enabled", false),
            is("codeWhisperer.shareCodeWhispererContentWithAWS", false),
        ],
        ("Kiro", "surveys") => flip("chat.surveyPrompt"),
        ("Kiro", "memory") => vec![match on {
            true => any("memory.mode", &["read_write", "read_only"]),
            false => is("memory.mode", "disabled"),
        }],
        ("Kiro", "compact") => against("chat.disableAutoCompaction"),
        ("Kiro", "checkpoints") => flip("chat.enableCheckpoint"),
        ("Kiro", "keep") => vec![is("cleanup.periodDays", days.unwrap_or(LONG))],
        ("Kiro", "updates") => against("app.disableAutoupdates"),
        ("Kiro", "notifications") => flip("chat.enableNotifications"),
        ("Kiro", "theme") => {
            let theme = docs.get(0, "chat.theme").and_then(Value::as_str);
            let theme = theme.unwrap_or("default");
            vec![of(3, is(&format!("themes/{theme}/variant"), value))]
        }
        ("Kiro", "tips") => vec![
            is("chat.enablePromptHints", on),
            is("chat.showThinkingTips", on),
        ],
        ("Kiro", "motion") => flip("chat.allowAnimations"),
        ("Kiro", "reader") => vec![is("chat.screenReader", if on { "on" } else { "off" })],

        ("Grok", "model") => vec![is("models/default", value)],
        ("Grok", "effort") => vec![is("models/default_reasoning_effort", value)],
        ("Grok", "thinking") => flip("ui/show_thinking_blocks"),
        ("Grok", "approvals") => vec![match value {
            "ask" => any("ui/permission_mode", &["ask", "default"]),
            "auto" => is("ui/permission_mode", "auto"),
            "all" => any(
                "ui/permission_mode",
                &["always-approve", "bypassPermissions"],
            ),
            "plan" => {
                return Err("It does this only when you start it with --permission-mode plan");
            }
            _ => {
                return Err(
                    "It does this only when you start it with --permission-mode acceptEdits",
                );
            }
        }],
        ("Grok", "sandbox") => vec![match on {
            true => put(
                "sandbox/profile",
                Put::But(json!("off"), json!("workspace")),
            ),
            false => is("sandbox/profile", "off"),
        }],
        ("Grok", "network") => {
            return Err("It depends on the sandbox profile. See /sandbox there");
        }
        ("Grok", "search") => against("disable_web_search"),
        ("Grok", "gitignore") => flip("tools/respect_gitignore"),
        ("Grok", "telemetry") if on => vec![
            is("features/telemetry", true),
            not("diagnostics/error_reporting", false),
            not("telemetry/trace_upload", false),
        ],
        ("Grok", "telemetry") => vec![
            is("features/telemetry", false),
            is("diagnostics/error_reporting", false),
            is("telemetry/trace_upload", false),
        ],
        ("Grok", "memory") => vec![is("memory/enabled", on), not("memory_v2/enabled", !on)],
        ("Grok", "keep") => vec![is("storage/cleanup_ttl_days", days.unwrap_or(0))],
        ("Grok", "updates") => flip("cli/auto_update"),
        ("Grok", "notifications") => vec![match on {
            true => put(
                "ui/notifications/condition",
                Put::But(json!("never"), json!("unfocused")),
            ),
            false => is("ui/notifications/condition", "never"),
        }],
        ("Grok", "theme") => vec![match value {
            "auto" => any("ui/theme", &["auto", "system"]),
            "light" => any("ui/theme", &["grokday", "grok-day", "light", "day"]),
            _ => any("ui/theme", &["groknight", "grok-night", "dark"]),
        }],
        ("Grok", "vim") => vec![match on {
            true => is("keys/vim", "all"),
            false => is("keys/vim", "off"),
        }],
        ("Grok", "tips") => flip("cli/show_tips"),
        ("OpenCode" | "Kilo Code", "effort") => {
            return Err("Each of its models has variants of its own. Press Ctrl+T there");
        }
        ("Gemini CLI", "effort") => {
            return Err("It sets this for each model, under modelConfigs in its settings");
        }
        ("Codex" | "GitHub Copilot" | "OpenCode" | "Kilo Code", "theme") => {
            return Err("It follows the colors of your terminal");
        }
        _ => return Err(NONE),
    };
    Ok(Way { keys, note })
}

/// The models that Claude Code wants an effort of their own for. Since Opus
/// 5.5 it skips the one for every model in someone's own settings.
fn claude_models(docs: &Docs) -> Vec<String> {
    let mut models = vec![];
    if let Some(model) = docs.get(0, "model").and_then(Value::as_str) {
        let model = model.trim_end_matches("[1m]");
        if model.starts_with("claude-") && !model.contains('/') {
            models.push(model.to_owned());
        }
    }
    if let Some(Value::Object(saved)) = docs.get(0, "modelSettings") {
        let saved = saved
            .iter()
            .filter(|(_, own)| own["effortLevel"].is_string());
        models.extend(saved.map(|(model, _)| model.clone()));
    }
    let newer = [
        "claude-opus-5-6",
        "claude-opus-5-5",
        "claude-sonnet-5-6",
        "claude-sonnet-5-5",
        "claude-haiku-5-5",
        "claude-fable-5-2",
    ];
    models.extend(newer.map(str::to_owned));
    let mut seen = vec![];
    models.retain(|model| {
        let new = !seen.contains(model);
        seen.push(model.clone());
        new
    });
    models
}

/// Harnesses that can't keep sessions for good get a hundred years.
const LONG: u64 = 36_500;

/// Take out whatever any of the choices would write.
fn defaults(harness: &str, setting: &Setting, docs: &Docs) -> Result<Way, &'static str> {
    let values = match setting.kind {
        Kind::Text => vec!["a/b"],
        Kind::Days => vec!["1", FOREVER],
        _ => setting.known(),
    };
    let approvals = setting.id == "approvals";
    let mut keys: Vec<Key> = vec![];
    let mut why = NONE;
    for value in values {
        let found = match way(harness, setting, value, docs) {
            Ok(way) => way.keys,
            Err(reason) => {
                why = reason;
                continue;
            }
        };
        for mut key in found {
            let path = key.path.last().map(String::as_str);
            key.put = match (key.put, path) {
                (Put::Has(entry) | Put::Lacks(entry), _) => Put::Lacks(entry),
                (Put::Tool(_) | Put::Untool, _) => Put::Untool,
                // These belong to more than the approvals, so only what Ask
                // and Plan first put there goes.
                (_, Some("sandbox_mode")) if approvals => Put::Not(json!("read-only")),
                (_, Some("default_agent")) => Put::Not(json!("plan")),
                (_, Some("enableTerminalSandbox")) if approvals => continue,
                _ => Put::Gone,
            };
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
    }
    match keys.is_empty() {
        true => Err(why),
        false => Ok(Way { keys, note: None }),
    }
}

/// The number of days in a harness's own value, or what it stands for.
pub(super) fn days(value: &Value) -> Option<String> {
    let days = match value {
        Value::Number(n) => n.as_u64()?,
        Value::String(text) => text.strip_suffix('d')?.parse().ok()?,
        _ => return None,
    };
    Some(match days {
        0 | LONG.. => FOREVER.into(),
        days => days.to_string(),
    })
}
