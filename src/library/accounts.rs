mod extra;
mod providers;
mod terminal;
// Use the harnesses' own auth flows. Never store credentials or forward raw CLI output.
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
};

const TOOLS: [(&str, &str); 17] = [
    ("Codex", "codex"),
    ("Claude Code", "claude"),
    ("Gemini CLI", "gemini"),
    ("OpenCode", "opencode"),
    ("Kiro", "kiro-cli"),
    ("GitHub Copilot", "copilot"),
    ("Antigravity", "agy"),
    ("Kilo Code", "kilo"),
    ("Cursor", "cursor-agent"),
    ("Windsurf", "windsurf"),
    ("Cline", "cline"),
    ("Pi", "pi"),
    ("Amp", "amp"),
    ("Goose", "goose"),
    ("Hermes", "hermes"),
    ("OpenClaw", "openclaw"),
    ("Grok", "grok"),
];
fn binary(home: &Path, name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .filter(|p| p.is_absolute())
        .chain(
            [
                ".local/bin",
                ".npm-global/bin",
                ".opencode/bin",
                ".kilo/bin",
                ".amp/bin",
                ".claude/local",
                ".bun/bin",
                ".volta/bin",
            ]
            .map(|d| home.join(d)),
        )
        .map(|p| p.join(name))
        .find(|p| p.is_file())
}
fn command(bin: &Path, home: &Path) -> Command {
    let mut c = Command::new("/usr/bin/timeout");
    c.args(["-k", "1", "12"])
        .arg(bin)
        .current_dir(home)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .env("NO_COLOR", "1");
    c
}
fn codex(bin: &Path, home: &Path) -> Result<Value> {
    let mut child = command(bin, home)
        .arg("app-server")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut input = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut rpc = |id: u8, method: &str, params: Value| -> Result<Value> {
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
    let result = (|| -> Result<Value> {
        rpc(
            0,
            "initialize",
            json!({"clientInfo":{"name":"rigrune","version":env!("CARGO_PKG_VERSION")}}),
        )?;
        let a = rpc(1, "account/read", json!({"refreshToken":false}))?;
        let account = &a["account"];
        let mut info = json!({"connected":account.is_object(),"name":account["email"],"plan":account["planType"],"method":account["type"]});
        if account["type"] == "chatgpt"
            && let Ok(r) = rpc(2, "account/rateLimits/read", json!({}))
        {
            let limits = &r["rateLimits"];
            info["limits"]=json!(["primary","secondary"].iter().filter_map(|key|{
       let v=&limits[*key];Some(json!({"percent":v["usedPercent"].as_f64()?,"minutes":v["windowDurationMins"],"reset":v["resetsAt"]}))
     }).collect::<Vec<_>>());
        }
        Ok(info)
    })();
    drop(input);
    let _ = child.wait();
    result
}
fn status(bin: &Path, home: &Path, name: &str) -> Result<Value> {
    let args: &[&str] = match name {
        "codex" => return codex(bin, home),
        "claude" => &["auth", "status", "--json"],
        "kiro-cli" => &["whoami", "-f", "json"],
        "copilot" => return providers::copilot(bin, home),
        "agy" => return providers::agy(bin, home),
        "opencode" | "kilo" => return providers::opencode(bin, home),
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
    let d: Value = serde_json::from_slice(&output.stdout)?;
    let mut info = if name == "claude" {
        json!({"name":d["email"],"connected":d["loggedIn"],"method":d["authMethod"],"plan":d["subscriptionType"]})
    } else {
        json!({"name":d["email"],"connected":d["email"].is_string(),"method":d["provider"]})
    };
    if info["connected"] == true {
        terminal::add_limits(&mut info, bin, name);
    }
    Ok(info)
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
    let Some(config) = crate::inventory::read_text(settings)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
    else {
        return;
    };
    if config["security"]["auth"]["selectedType"] == "oauth-personal" {
        gemini["sharesAntigravityAccount"] = json!(true);
    }
}

pub(super) fn report(home: &Path, harnesses: Option<&[String]>) -> Result<Value> {
    let jobs = TOOLS
        .iter()
        .filter_map(|&(label, name)| {
            if harnesses.is_some_and(|list| !list.iter().any(|s| s == label)) {
                return None;
            }
            let bin = binary(home, name);
            let home = home.to_owned();
            Some(thread::spawn(move || {
                let mut info = match name {
                    "codex" | "claude" | "kiro-cli" | "agy" | "copilot" | "gemini" | "opencode"
                    | "kilo" => bin
                        .as_deref()
                        .context("CLI unavailable")
                        .and_then(|bin| status(bin, &home, name)),
                    _ => extra::status(bin.as_deref(), &home, name),
                }
                .unwrap_or_else(|_| json!({}));
                info["installed"] = json!(bin.is_some());
                info["actions"] = json!(
                    ["manage", "login", "logout"]
                        .into_iter()
                        .filter(|op| bin.is_some() && arguments(name, op).is_some())
                        .collect::<Vec<_>>()
                );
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
        && let Some(open) = accounts.iter_mut().find(|a| {
            a["tool"] == "OpenCode"
                && a["providers"]
                    .as_array()
                    .is_some_and(|p| p.iter().any(|v| v == "OpenAI"))
        })
    {
        let root = |key: &str, fallback: &str| {
            std::env::var_os(key)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .unwrap_or_else(|| home.join(fallback))
        };
        if same_openai_account(
            &root("CODEX_HOME", ".codex").join("auth.json"),
            &root("XDG_DATA_HOME", ".local/share").join("opencode/auth.json"),
        ) == Some(true)
        {
            open["sharesCodexAccount"] = json!(true);
        }
    }
    if std::env::var_os("GOOGLE_CLOUD_PROJECT").is_none()
        && std::env::var_os("GOOGLE_CLOUD_PROJECT_ID").is_none()
    {
        link_personal_gemini(&mut accounts, &home.join(".gemini/settings.json"));
    }
    Ok(json!({"accounts":accounts}))
}
fn arguments(name: &str, operation: &str) -> Option<&'static [&'static str]> {
    Some(match (name, operation) {
        ("codex" | "kiro-cli" | "agy" | "grok" | "amp" | "cursor-agent", "login") => &["login"],
        ("codex" | "kiro-cli" | "agy" | "grok" | "amp" | "cursor-agent", "logout") => &["logout"],
        ("claude" | "opencode" | "kilo", "login") => &["auth", "login"],
        ("claude" | "opencode" | "kilo", "logout") => &["auth", "logout"],
        ("gemini" | "copilot" | "pi", "manage") => &[],
        ("goose", "manage") => &["configure"],
        ("cline", "manage") => &["auth"],
        ("hermes", "manage") => &["model"],
        ("openclaw", "manage") => &["models", "auth", "add"],
        _ => return None,
    })
}
pub(super) fn manage(home: &Path, provider: &str, operation: &str) -> Result<Value> {
    let (_, name) = TOOLS
        .iter()
        .find(|(label, _)| *label == provider)
        .context("Unknown provider")?;
    let bin = binary(home, name).context("CLI not installed")?;
    let args = arguments(name, operation).context("Unsupported account action")?;
    let mut child = Command::new("/usr/bin/x-terminal-emulator")
        .arg("-e")
        .arg(bin)
        .args(args)
        .current_dir(home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("Could not launch the local terminal")?;
    thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(json!({}))
}

#[cfg(test)]
mod identity_tests {
    use super::*;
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
        assert!(arguments("windsurf", "login").is_none());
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
