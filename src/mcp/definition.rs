use crate::{deploy::portable, inventory::Resource};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};

/// Translate only definitions that can be represented without dropping fields.
/// No template expansion, environment lookup or command execution occurs here.
pub fn canonical(item: &Resource) -> Result<Value> {
    let value = item.server.as_ref().context("No MCP definition")?;
    let mut map = value
        .as_object()
        .context("Re-enable the original server before copying it")?
        .clone();
    let transport = map.remove("type");
    let kind = match &transport {
        None => "",
        Some(Value::String(t)) => t.as_str(),
        _ => bail!("Invalid server type"),
    };
    for (key, default) in [("enabled", true), ("disabled", false)] {
        if let Some(value) = map.remove(key) {
            ensure!(
                value == default,
                "The source server is disabled or has a conditional activation rule"
            );
        }
    }
    let mut definition = if let Some(command) = map.remove("command") {
        ensure!(
            matches!(kind, "" | "stdio" | "local"),
            "Unsupported command transport"
        );
        if let Some(argv) = command.as_array() {
            let (program, args) = argv.split_first().context("Empty command")?;
            json!({"command":program,"args":args})
        } else {
            let mut server = json!({"command":command});
            if let Some(args) = map.remove("args") {
                server["args"] = args;
            }
            server
        }
    } else {
        ensure!(
            matches!(kind, "" | "http" | "remote" | "streamable-http"),
            "Unsupported remote transport"
        );
        let url = ["httpUrl", "serverUrl", "url"]
            .iter()
            .find_map(|key| map.remove(*key))
            .context("No portable endpoint")?;
        json!({"type":"http","url":url})
    };
    ensure!(
        map.is_empty(),
        "Extra settings such as credentials, environment or permissions require a separate reviewed definition"
    );
    ensure!(
        portable(&definition),
        "Use a portable command name or an HTTPS URL without credentials or query parameters"
    );
    if let Some(args) = definition.get("args").and_then(Value::as_array) {
        ensure!(
            !args.iter().filter_map(Value::as_str).any(|arg| {
                let arg = arg.to_lowercase();
                [
                    "token",
                    "api-key",
                    "api_key",
                    "password",
                    "secret",
                    "authorization",
                    "bearer ",
                    "private-key",
                    "headers",
                    "sk-",
                    "ghp_",
                ]
                .iter()
                .any(|s| arg.contains(s))
            }),
            "Potential credentials in command arguments. Create a separate definition without secrets"
        );
        if args.is_empty() {
            definition.as_object_mut().unwrap().remove("args");
        }
    }
    Ok(definition)
}

pub(super) fn convert(h: &str, server: &Value) -> Result<Value> {
    let url = server.get("url");
    Ok(match (h, url) {
        ("OpenCode" | "Kilo Code", Some(address)) => json!({"type":"remote","url":address}),
        ("OpenCode" | "Kilo Code", None) => {
            let mut argv = vec![server["command"].clone()];
            if let Some(args) = server["args"].as_array() {
                argv.extend(args.iter().cloned())
            }
            json!({"type":"local","command":argv})
        }
        ("GitHub Copilot", None) => {
            let mut v = server.clone();
            v["type"] = json!("local");
            v
        }
        ("Gemini CLI", Some(address)) => json!({"httpUrl":address}),
        ("Antigravity", Some(address)) => json!({"serverUrl":address}),
        ("Kiro", Some(address)) => json!({"url":address}),
        ("Codex", Some(address)) => json!({"url":address}),
        ("Cursor", Some(address)) => json!({"url":address}),
        _ => server.clone(),
    })
}
