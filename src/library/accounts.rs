mod extra;
pub(super) mod launcher;
mod provider_identity;
mod providers;
mod resets;
pub(crate) mod signin;
mod switching;
mod terminal;
pub(super) mod versions;
// Only identity and usage metadata may cross the UI boundary.
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
};

// Default display order for the desktop app and CLI.
pub(crate) const TOOLS: [(&str, &str); 10] = [
    ("Codex", "codex"),
    ("Claude Code", "claude"),
    ("OpenCode", "opencode"),
    ("Cursor", "cursor-agent"),
    ("GitHub Copilot", "copilot"),
    ("Antigravity", "agy"),
    ("Gemini CLI", "gemini"),
    ("Kiro", "kiro-cli"),
    ("Kilo Code", "kilo"),
    ("Grok", "grok"),
];
pub(crate) fn binary(home: &Path, name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    // An app or an SSH session on macOS doesn't have Homebrew on its PATH.
    let homebrew: &[&str] = if crate::system::MACOS {
        &["/opt/homebrew/bin", "/usr/local/bin"]
    } else {
        &[]
    };
    std::env::split_paths(&path)
        .filter(|p| p.is_absolute())
        .chain(
            [
                ".local/bin",
                ".npm-global/bin",
                ".opencode/bin",
                ".kilo/bin",
                ".claude/local",
                ".bun/bin",
                ".volta/bin",
            ]
            .map(|d| home.join(d)),
        )
        .chain(homebrew.iter().map(PathBuf::from))
        .map(|p| p.join(name))
        .find(|p| p.is_file())
}
fn command(bin: &Path, home: &Path) -> Command {
    timed(bin, home, 12)
}
pub(super) fn timed(bin: &Path, home: &Path, seconds: u64) -> Command {
    let mut c = crate::system::limited(bin, 1, seconds);
    c.current_dir(home)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .env("NO_COLOR", "1");
    c
}
/// Asks Codex's app server for one thing, by method and parameters.
type Ask<'a> = dyn FnMut(&str, Value) -> Result<Value> + 'a;

/// Talk to Codex's app server, for at most `seconds`.
fn app_server<T>(
    bin: &Path,
    home: &Path,
    seconds: u64,
    talk: impl FnOnce(&mut Ask) -> Result<T>,
) -> Result<T> {
    let mut child = timed(bin, home, seconds)
        .arg("app-server")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut input = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut id = 0;
    let mut ask = |method: &str, params: Value| -> Result<Value> {
        id += 1;
        writeln!(
            input,
            "{}",
            json!({"id":id,"method":method,"params":params})
        )?;
        for line in lines.by_ref() {
            let msg: Value = serde_json::from_str(&line?)?;
            if msg["id"] == id && msg.get("method").is_none() {
                return msg.get("result").cloned().context("Unavailable");
            }
        }
        bail!("No response")
    };
    let client = json!({"name":"rigrune","version":env!("CARGO_PKG_VERSION")});
    let result = ask("initialize", json!({ "clientInfo": client })).and_then(|_| talk(&mut ask));
    drop(input);
    let _ = child.wait();
    result
}
fn codex(bin: &Path, home: &Path, limits: bool) -> Result<Value> {
    app_server(bin, home, 12, |ask| {
        let a = ask("account/read", json!({"refreshToken":false}))?;
        let account = &a["account"];
        let mut info = json!({"connected":account.is_object(),"name":account["email"],"plan":account["planType"],"method":account["type"]});
        if limits
            && account["type"] == "chatgpt"
            && let Ok(r) = ask("account/rateLimits/read", json!({}))
        {
            let limits = &r["rateLimits"];
            info["limits"]=json!(["primary","secondary"].iter().filter_map(|key|{
       let v=&limits[*key];Some(json!({"percent":v["usedPercent"].as_f64()?,"minutes":v["windowDurationMins"],"reset":v["resetsAt"]}))
     }).collect::<Vec<_>>());
            info["allowed"] = r["ordinaryUsageAllowed"].clone();
            if let Some(saved) = resets::codex(&r) {
                info["resets"] = saved;
            }
        }
        Ok(info)
    })
}
fn status(bin: &Path, home: &Path, name: &str, limits: bool) -> Result<Value> {
    let args: &[&str] = match name {
        "codex" => return codex(bin, home, limits),
        "claude" => &["auth", "status", "--json"],
        "kiro-cli" => &["whoami", "-f", "json"],
        "copilot" => return providers::copilot(bin, home),
        "agy" => return providers::agy(bin, home, limits),
        "opencode" | "kilo" => return providers::opencode(bin, home, name),
        "gemini" => {
            let path = home.join(".gemini/google_accounts.json");
            let d: Value = serde_json::from_str(&crate::inventory::read_text(&path)?)?;
            return Ok(json!({"name":d["active"],"method":"Saved Google account"}));
        }
        _ => return Ok(json!({})),
    };
    let output = command(bin, home)
        .args(args)
        .stderr(Stdio::piped())
        .output()?;
    let mut info = identity(name, &serde_json::from_slice(&output.stdout)?);
    if limits && info["connected"] == true {
        terminal::add_limits(&mut info, bin, home, name);
    }
    Ok(info)
}
// Keep only the identity fields of `claude auth status` and `kiro-cli whoami`.
fn identity(name: &str, d: &Value) -> Value {
    if name == "claude" {
        json!({"name":d["email"],"connected":d["loggedIn"],"method":d["authMethod"],"plan":d["subscriptionType"]})
    } else {
        json!({"name":d["email"],"connected":d["email"].is_string(),"method":d["provider"]})
    }
}
// Compare only the account identifiers. Never include them in the report.
fn same_openai_account(codex: &Path, opencode: &Path) -> Option<bool> {
    #[derive(serde::Deserialize)]
    struct Codex {
        tokens: Tokens,
    }
    #[derive(serde::Deserialize)]
    struct Tokens {
        account_id: String,
    }
    #[derive(serde::Deserialize)]
    struct OpenCode {
        openai: Provider,
    }
    #[derive(serde::Deserialize)]
    struct Provider {
        r#type: String,
        #[serde(rename = "accountId")]
        account_id: String,
    }
    let c: Codex = serde_json::from_str(&crate::inventory::read_text(codex).ok()?).ok()?;
    let o: OpenCode = serde_json::from_str(&crate::inventory::read_text(opencode).ok()?).ok()?;
    Some(
        o.openai.r#type == "oauth"
            && !c.tokens.account_id.trim().is_empty()
            && c.tokens.account_id == o.openai.account_id,
    )
}

fn link_personal_gemini(accounts: &mut [Value], settings: &Path) {
    let Some(email) = accounts
        .iter()
        .find(|a| a["tool"] == "Antigravity" && a["connected"] == true)
        .and_then(|a| a["name"].as_str())
        .map(str::to_owned)
    else {
        return;
    };
    let Some(gemini) = accounts.iter_mut().find(|a| {
        a["tool"] == "Gemini CLI"
            && a["name"]
                .as_str()
                .is_some_and(|name| name.eq_ignore_ascii_case(&email))
    }) else {
        return;
    };
    let Some(config) = crate::inventory::read_settings(settings)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
    else {
        return;
    };
    if config["security"]["auth"]["selectedType"] == "oauth-personal" {
        gemini["sharesAntigravityAccount"] = json!(true);
    }
}

pub(super) fn report(root: &Path, home: &Path, harnesses: Option<&[String]>) -> Result<Value> {
    let jobs = TOOLS
        .iter()
        .filter_map(|&(label, name)| {
            if harnesses.is_some_and(|list| !list.iter().any(|s| s == label)) {
                return None;
            }
            let bin = binary(home, name);
            let home = home.to_owned();
            let root = root.to_owned();
            Some(thread::spawn(move || {
                let mut info = match name {
                    "codex" | "claude" | "kiro-cli" | "agy" | "copilot" | "gemini" | "opencode"
                    | "kilo" => bin
                        .as_deref()
                        .context("CLI unavailable")
                        .and_then(|bin| status(bin, &home, name, true)),
                    _ => extra::status(&home, name),
                }
                .unwrap_or_else(|_| json!({}));
                info["installed"] = json!(bin.is_some());
                info["actions"] = json!(
                    ["manage", "login", "logout"]
                        .into_iter()
                        .filter(|op| bin.is_some() && arguments(name, op).is_some())
                        .collect::<Vec<_>>()
                );
                if bin.is_some() && signin::supported(name) {
                    info["browserLogin"] = json!(true);
                }
                if bin.is_some() && switching::supported(name) {
                    let _ = switching::attach(&root, &home, name, &mut info);
                }
                info["tool"] = json!(label);
                info
            }))
        })
        .collect::<Vec<_>>();
    let mut accounts = jobs
        .into_iter()
        .filter_map(|job| job.join().ok())
        .collect::<Vec<_>>();
    if accounts
        .iter()
        .any(|a| a["tool"] == "Codex" && a["connected"] == true && a["method"] == "chatgpt")
    {
        let root = |key: &str, fallback: &str| {
            std::env::var_os(key)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .unwrap_or_else(|| home.join(fallback))
        };
        let codex = root("CODEX_HOME", ".codex").join("auth.json");
        for item in &mut accounts {
            let dir = match item["tool"].as_str() {
                Some("OpenCode") => "opencode",
                Some("Kilo Code") => "kilo",
                _ => continue,
            };
            if item["providers"]
                .as_array()
                .is_some_and(|p| p.iter().any(|v| v == "OpenAI"))
                && same_openai_account(
                    &codex,
                    &root("XDG_DATA_HOME", ".local/share")
                        .join(dir)
                        .join("auth.json"),
                ) == Some(true)
            {
                item["sharesCodexAccount"] = json!(true);
            }
        }
    }
    if std::env::var_os("GOOGLE_CLOUD_PROJECT").is_none()
        && std::env::var_os("GOOGLE_CLOUD_PROJECT_ID").is_none()
    {
        link_personal_gemini(&mut accounts, &home.join(".gemini/settings.json"));
    }
    super::limits::note(root, &mut accounts);
    Ok(json!({"accounts":accounts}))
}
fn arguments(name: &str, operation: &str) -> Option<&'static [&'static str]> {
    Some(match (name, operation) {
        ("codex" | "kiro-cli" | "agy" | "grok" | "cursor-agent", "login") => &["login"],
        ("codex" | "kiro-cli" | "agy" | "grok" | "cursor-agent", "logout") => &["logout"],
        ("claude" | "opencode" | "kilo", "login") => &["auth", "login"],
        ("claude" | "opencode" | "kilo", "logout") => &["auth", "logout"],
        ("gemini" | "copilot", "manage") => &[],
        _ => return None,
    })
}
pub(crate) fn action_args<'a>(
    name: &str,
    operation: &str,
    email: Option<&'a str>,
    service: Option<&'a str>,
) -> Result<Vec<&'a str>> {
    let mut args = arguments(name, operation)
        .context("Unsupported account action")?
        .to_vec();
    if let Some(email) = email {
        ensure!(
            name == "claude"
                && operation == "login"
                && email.len() <= 254
                && !email.starts_with('-')
                && email.contains('@')
                && !email.chars().any(|c| c.is_whitespace() || c.is_control()),
            "Invalid Claude sign-in address"
        );
        args.extend(["--email", email]);
    }
    if let Some(service) = service {
        ensure!(
            matches!(name, "opencode" | "kilo")
                && operation == "login"
                && matches!(
                    service,
                    "openai" | "anthropic" | "google" | "github-copilot" | "openrouter" | "kilo"
                ),
            "Unsupported provider"
        );
        args.extend(["--provider", service]);
    }
    Ok(args)
}
pub(super) fn manage(
    root: &Path,
    home: &Path,
    provider: &str,
    operation: &str,
    email: Option<&str>,
    service: Option<&str>,
) -> Result<Value> {
    let (_, name) = TOOLS
        .iter()
        .find(|(label, _)| *label == provider)
        .context("Unknown provider")?;
    let bin = binary(home, name).context("CLI not installed")?;
    if matches!(operation, "park-login" | "activate" | "recover") {
        return switching::perform(root, home, name, &bin, operation, email);
    }
    if operation == "use-reset" {
        ensure!(
            *name == "codex",
            "Only saved resets of Codex can be used here"
        );
        return resets::redeem(root, home, &bin, email);
    }
    if operation == "identity" {
        switching::check_supported(name)?;
        return status(&bin, home, name, false);
    }
    let args = action_args(name, operation, email, service)?;
    launcher::Launcher::detect()?.launch(&bin, home, &args)?;
    Ok(json!({}))
}

#[cfg(test)]
mod identity_tests {
    use super::*;
    #[test]
    fn switch_uses_harness_login_and_only_supports_known_options() {
        assert_eq!(
            action_args("codex", "login", None, None).unwrap(),
            ["login"]
        );
        assert_eq!(
            action_args("claude", "login", Some("someone@example.test"), None).unwrap(),
            ["auth", "login", "--email", "someone@example.test"]
        );
        for tool in ["opencode", "kilo"] {
            assert_eq!(
                action_args(tool, "login", None, Some("openai")).unwrap(),
                ["auth", "login", "--provider", "openai"]
            );
        }
        assert!(action_args("codex", "login", Some("a@b"), None).is_err());
        assert!(action_args("claude", "login", Some("--other@x"), None).is_err());
        assert!(action_args("opencode", "login", None, Some("--help")).is_err());
        assert!(action_args("claude", "logout", Some("a@b"), None).is_err());
    }
    #[test]
    fn gemini_only_links_matching_personal_accounts() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        for (auth, name, connected, linked) in [
            ("oauth-personal", "ME@example.test", true, true),
            ("oauth-personal", "other@example.test", true, false),
            ("oauth-personal", "me@example.test", false, false),
            ("vertex-ai", "me@example.test", true, false),
        ] {
            std::fs::write(
                &path,
                json!({"security":{"auth":{"selectedType":auth}}}).to_string(),
            )
            .unwrap();
            let mut rows = [
                json!({"tool":"Gemini CLI","name":name}),
                json!({"tool":"Antigravity","name":"me@example.test","connected":connected}),
            ];
            link_personal_gemini(&mut rows, &path);
            assert_eq!(rows[0]["sharesAntigravityAccount"] == true, linked);
        }
    }
    #[test]
    fn every_settings_harness_has_one_account_adapter() {
        let names = TOOLS.map(|(label, _)| label);
        let settings = crate::inventory::harnesses();
        assert_eq!(settings.len(), names.len());
        for h in settings {
            assert!(names.contains(&h.name), "{}", h.name)
        }
        assert!(arguments("cursor-agent", "manage").is_none());
    }
    #[test]
    fn claude_and_kiro_report_only_identity_fields() {
        let kiro = json!({"accountType":"SocialGitHub","provider":"GitHub","email":"me@example.test","token":"hidden"});
        assert_eq!(
            identity("kiro-cli", &kiro),
            json!({"name":"me@example.test","connected":true,"method":"GitHub"})
        );
        assert_eq!(identity("kiro-cli", &json!({}))["connected"], false);
        let claude = json!({"loggedIn":true,"email":"me@example.test","authMethod":"claude.ai","subscriptionType":"max","orgId":"hidden"});
        assert_eq!(
            identity("claude", &claude),
            json!({"name":"me@example.test","connected":true,"method":"claude.ai","plan":"max"})
        );
    }
    #[test]
    fn only_link_matching_oauth_accounts() {
        let dir = tempfile::tempdir().unwrap();
        let c = dir.path().join("codex");
        let o = dir.path().join("open");
        std::fs::write(&c, r#"{"tokens":{"account_id":"a"}}"#).unwrap();
        assert_eq!(same_openai_account(&c, &o), None);
        for (kind, id, expected) in [
            ("oauth", "a", true),
            ("oauth", "b", false),
            ("api", "a", false),
        ] {
            std::fs::write(
                &o,
                json!({"openai":{"type":kind,"accountId":id}}).to_string(),
            )
            .unwrap();
            assert_eq!(same_openai_account(&c, &o), Some(expected));
        }
    }
}
