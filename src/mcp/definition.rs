use crate::{deploy::portable, inventory::Resource};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Map, Value, json};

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
        "{} {} can't be copied to another tool. {}",
        map.keys()
            .map(|k| format!("`{k}`"))
            .collect::<Vec<_>>()
            .join(", "),
        if map.len() == 1 {
            "setting"
        } else {
            "settings"
        },
        if item.server.as_ref().is_some_and(|s| launch(s).is_ok()) {
            "Share this server under MCP servers to deploy it with its settings"
        } else {
            "Add this server to the other tool by hand, or make a version without them"
        }
    );
    deployable(&definition)?;
    if definition["args"].as_array().is_some_and(Vec::is_empty) {
        definition.as_object_mut().unwrap().remove("args");
    }
    Ok(definition)
}

/// A command on the PATH, or a full path. Harnesses start servers from
/// different folders, so a relative path leads somewhere else in each.
pub fn runnable(program: &str) -> bool {
    crate::deploy::valid_name(program)
        || program.starts_with('/') && !program.contains(char::is_control)
}

/// Whether other harnesses on this computer could run or reach the server.
/// Another computer may not have the same path, so packages are stricter.
pub fn deployable(definition: &Value) -> Result<()> {
    let mut checked = definition.clone();
    if let Some(program) = definition["command"].as_str() {
        ensure!(
            runnable(program),
            "`{program}` can't be found from every folder. Use its full path, or a command on your PATH"
        );
        checked["command"] = json!("program");
    }
    ensure!(
        portable(&checked),
        "Use a command name or an HTTPS URL without credentials or query parameters"
    );
    ensure!(
        !secret_args(definition),
        "Potential credentials in command arguments. Create a separate definition without secrets"
    );
    Ok(())
}

fn secret_args(definition: &Value) -> bool {
    let args = definition["args"].as_array().into_iter().flatten();
    let mut previous = "";
    args.filter_map(Value::as_str).any(|arg| {
        // `docker run -e TOKEN` names a variable without its value.
        let variable = matches!(previous, "-e" | "--env") && !arg.contains('=');
        previous = arg;
        let arg = arg.to_lowercase();
        !variable && names_secret(&arg)
            || ["bearer ", "headers", "sk-", "ghp_"]
                .iter()
                .any(|s| arg.contains(s))
    })
}

/// The command as someone would type it. Arguments that could hold a
/// credential are left out.
pub fn command_line(definition: &Value) -> String {
    let program = definition["command"].as_str().unwrap_or_default();
    let args = definition["args"].as_array().into_iter().flatten();
    let args: Vec<_> = args.filter_map(Value::as_str).collect();
    if secret_args(definition) {
        return format!("{} …", crate::hooks::quote(program));
    }
    [&[program], &args[..]]
        .concat()
        .into_iter()
        .map(crate::hooks::quote)
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn names_secret(name: &str) -> bool {
    let name = name.to_lowercase();
    [
        "token",
        "api-key",
        "api_key",
        "password",
        "secret",
        "authorization",
        "private-key",
    ]
    .iter()
    .any(|s| name.contains(s))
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
            let mut entry = json!({"type":"local","command":argv});
            if let Some(env) = server.get("env") {
                entry["environment"] = env.clone();
            }
            entry
        }
        ("GitHub Copilot", None) => {
            let mut v = server.clone();
            v["type"] = json!("local");
            v
        }
        ("Gemini CLI", Some(address)) => json!({"httpUrl":address}),
        ("Antigravity", Some(address)) => json!({"serverUrl":address}),
        ("Kiro" | "Codex" | "Grok" | "Cursor", Some(address)) => json!({"url":address}),
        _ => server.clone(),
    })
}

/// Keys that say how to start a local server. Everything else in an entry is
/// read by its harness alone, such as timeouts or the enabled switch.
const LAUNCH: [&str; 6] = ["type", "command", "args", "env", "environment", "cwd"];

fn text(value: &Value, what: &str) -> Result<String> {
    Ok(match value {
        Value::String(s) => s.clone(),
        Value::Number(_) | Value::Bool(_) => value.to_string(),
        _ => bail!("Expected text in {what}"),
    })
}

/// Split a local server entry into the config RigRune starts it with and the
/// settings that stay on the harness entry. Nothing is expanded or run.
pub fn launch(server: &Value) -> Result<(Value, Map<String, Value>)> {
    let map = server
        .as_object()
        .context("Re-enable the original server before sharing it")?;
    let kind = map.get("type").and_then(Value::as_str).unwrap_or_default();
    let command = map.get("command");
    ensure!(
        command.is_some() && matches!(kind, "" | "stdio" | "local"),
        "Only local servers that RigRune starts can be shared. Remote servers already run once for every client"
    );
    let mut argv = match command.unwrap() {
        Value::Array(items) => items
            .iter()
            .map(|v| text(v, "command"))
            .collect::<Result<Vec<_>>>()?,
        Value::String(program) => vec![program.clone()],
        _ => bail!("Invalid command"),
    };
    ensure!(
        argv.first().is_some_and(|p| !p.trim().is_empty()),
        "Empty command"
    );
    if let Some(args) = map.get("args") {
        for arg in args.as_array().context("Expected a list of arguments")? {
            argv.push(text(arg, "args")?);
        }
    }
    let program = argv.remove(0);
    ensure!(
        std::path::Path::new(&program).file_name() != Some("rigrune".as_ref()),
        "This entry already runs RigRune"
    );
    let mut config = Map::new();
    config.insert("command".into(), json!(program));
    if !argv.is_empty() {
        config.insert("args".into(), json!(argv));
    }
    let mut env = Map::new();
    for key in ["env", "environment"] {
        if let Some(vars) = map.get(key) {
            for (name, value) in vars.as_object().context("Expected environment variables")? {
                env.insert(name.clone(), json!(text(value, name)?));
            }
        }
    }
    if !env.is_empty() {
        config.insert("env".into(), Value::Object(env));
    }
    if let Some(cwd) = map.get("cwd") {
        config.insert("cwd".into(), json!(text(cwd, "cwd")?));
    }
    Ok((Value::Object(config), extras(server)))
}

/// The settings in an entry that only its harness reads.
pub fn extras(server: &Value) -> Map<String, Value> {
    server
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(k, _)| !LAUNCH.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

/// Check a shared config written by hand.
pub fn validate(config: &Value) -> Result<()> {
    let map = config
        .as_object()
        .context("Expected a JSON object with command, args, env and cwd")?;
    if let Some(key) = map
        .keys()
        .find(|k| !["command", "args", "env", "cwd"].contains(&k.as_str()))
    {
        bail!(
            "`{key}` isn't a shared setting. Use command, args, env and cwd. Settings such as timeouts stay on each harness entry"
        );
    }
    ensure!(
        map.get("command")
            .and_then(Value::as_str)
            .is_some_and(|c| !c.trim().is_empty()),
        "Set `command` to the program to start"
    );
    if let Some(args) = map.get("args") {
        ensure!(
            args.as_array()
                .is_some_and(|a| a.iter().all(Value::is_string)),
            "Set `args` to a list of text values"
        );
    }
    if let Some(env) = map.get("env") {
        ensure!(
            env.as_object()
                .is_some_and(|e| e.values().all(Value::is_string)),
            "Set `env` to names and text values"
        );
    }
    if let Some(cwd) = map.get("cwd") {
        ensure!(
            cwd.as_str().is_some_and(|c| !c.trim().is_empty()),
            "Set `cwd` to a folder. Relative folders start from where the server runs"
        );
    }
    Ok(())
}

/// Entries match when they start the same program with the same arguments.
pub fn identity(config: &Value) -> Value {
    json!([config["command"], config.get("args").unwrap_or(&json!([]))])
}
