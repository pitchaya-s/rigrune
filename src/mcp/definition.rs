use crate::inventory::Resource;
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Map, Value, json};
use std::{collections::BTreeSet, path::Path};

use super::variables;

/// Where harnesses keep the address of a remote server.
pub(super) const URLS: [&str; 3] = ["httpUrl", "serverUrl", "url"];

/// Its harness has something else there, or the backup of a server that is
/// turned off is gone.
const UNREADABLE: &str = "RigRune can't read how this server starts. Deploy its collection to the harness it came from, or add it again";

/// Notes for people. No harness acts on them.
pub(super) const LABELS: [&str; 10] = [
    "$comment",
    "//",
    "_comment",
    "comment",
    "description",
    "gallery",
    "name",
    "note",
    "notes",
    "source",
];

/// How long a harness waits. Each one has its own names and units for this, and
/// a server does the same without it.
fn timeout(key: &str) -> bool {
    key.to_lowercase().contains("timeout")
}

/// Timeouts in an entry, which only its own harness keeps.
pub fn timeouts(item: &Resource) -> Vec<&str> {
    let server = item.server.as_ref().and_then(Value::as_object);
    let keys = server.into_iter().flat_map(Map::keys).map(String::as_str);
    keys.filter(|key| timeout(key)).collect()
}

/// Translate only definitions that can be represented without dropping fields
/// that change what a server does or may do.
/// References to environment variables get one form for every harness.
/// No environment lookup or command execution occurs here.
pub fn canonical(item: &Resource) -> Result<Value> {
    let value = item.server.as_ref().context("No MCP definition")?;
    library(crate::native::owner(item), value)
}

/// The library's form of a server from the settings of `h`.
pub(super) fn library(h: &str, value: &Value) -> Result<Value> {
    let mut map = value.as_object().context(UNREADABLE)?.clone();
    // Harnesses write these out even when nothing is set.
    map.retain(|key, value| match key.as_str() {
        "tools" => *value != json!(["*"]),
        "env" | "environment" | "headers" | "autoApprove" | "alwaysAllow" | "disabledTools" => {
            !(value.as_object().is_some_and(Map::is_empty)
                || value.as_array().is_some_and(Vec::is_empty))
        }
        key => !LABELS.contains(&key) && !timeout(key),
    });
    let env = variables::take_env(h, &mut map)?;
    let headers = variables::take_headers(h, &mut map)?;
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
        let url = URLS
            .iter()
            .find_map(|key| map.remove(*key))
            .context("No portable endpoint")?;
        json!({"type":"http","url":url})
    };
    ensure!(
        map.is_empty(),
        "{} {} can't be copied. {}",
        map.keys()
            .map(|k| format!("`{k}`"))
            .collect::<Vec<_>>()
            .join(", "),
        if map.len() == 1 {
            "setting"
        } else {
            "settings"
        },
        if launch(value).is_ok() {
            "Share this server under MCP servers to deploy it with its settings"
        } else {
            "Add this server to the other tool by hand, or make a version without them"
        }
    );
    let args = definition.get_mut("args").and_then(Value::as_array_mut);
    for arg in args.into_iter().flatten() {
        if let Some(text) = arg.as_str() {
            *arg = json!(variables::read(h, text)?);
        }
    }
    if definition["args"].as_array().is_some_and(Vec::is_empty) {
        definition.as_object_mut().unwrap().remove("args");
    }
    for (key, values) in [("env", env), ("headers", headers)] {
        if !values.is_empty() {
            definition[key] = Value::Object(values);
        }
    }
    deployable(&definition)?;
    Ok(definition)
}

/// A definition without its environment and headers. Those only refer to
/// variables or hold something plainly harmless. Anything else is an error.
fn plain(definition: &Value) -> Result<Value> {
    let mut rest = definition.clone();
    let map = rest.as_object_mut().context("Expected a server")?;
    let remote = map.contains_key("url");
    for (key, used) in [("env", !remote), ("headers", remote)] {
        let Some(values) = map.remove(key) else {
            continue;
        };
        ensure!(used, "`{key}` does nothing for this kind of server");
        for (name, value) in values.as_object().context("Expected names and values")? {
            ensure!(
                variables::named(name, remote),
                "`{key}` has a name that can't be used"
            );
            ensure!(
                value.as_str().is_some_and(|v| variables::safe(name, v)),
                "{name} in `{key}` could hold a secret, so RigRune doesn't copy it. {}",
                if remote {
                    "Use an environment variable instead, such as ${API_KEY}".into()
                } else {
                    format!("Write it as ${{{name}}}, or share this server under MCP servers")
                }
            );
        }
    }
    Ok(rest)
}

/// Check that a definition works on any computer and holds no secret.
pub fn portable(definition: &Value) -> Result<()> {
    transport(&plain(definition)?)
}

/// Accept only a program with arguments, or the address of a remote server.
fn transport(server: &Value) -> Result<()> {
    let map = server.as_object().context("Expected a server")?;
    if server["type"] == "http" && map.len() == 2 {
        return address(server["url"].as_str().context("Expected the URL as text")?);
    }
    let args = map.get("args").map(Value::as_array);
    ensure!(
        map.keys().all(|key| key == "command" || key == "args")
            && server["command"]
                .as_str()
                .is_some_and(crate::deploy::valid_name)
            && args.is_none_or(|args| args.is_some_and(|a| a.iter().all(Value::is_string))),
        "Use a command name or an HTTPS address"
    );
    Ok(())
}

/// Check the address of a remote server. Its query can hold a key, so only
/// options such as `read_only=true` can stay there.
pub fn address(url: &str) -> Result<()> {
    // Plain HTTP stays on this computer.
    let local = ["localhost", "127.0.0.1", "[::1]"].iter().any(|host| {
        url.strip_prefix("http://")
            .and_then(|url| url.strip_prefix(host))
            .is_some_and(|rest| rest.is_empty() || rest.starts_with([':', '/']))
    });
    ensure!(
        local || url.starts_with("https://"),
        "Use an HTTPS address, such as https://example.com/mcp. Only this computer can use plain HTTP"
    );
    ensure!(
        !url.contains(['{', '}']),
        "Its address has a variable or a part to fill in. Some harnesses can't do that, so write the full address"
    );
    let (page, query) = url.split_once('?').unwrap_or((url, ""));
    let host = page.split('/').nth(2).unwrap_or_default();
    ensure!(
        !host.is_empty()
            && !host.contains('@')
            && !url.contains(['#', '\\'])
            && !url.contains(|c: char| c.is_whitespace() || c.is_control()),
        "Its address can't have a user name, a password, a space or `#`"
    );
    for option in query.split('&') {
        ensure!(
            variables::option(option),
            "The part after `?` in its address could hold a secret. Send it in a header that refers to an environment variable instead"
        );
    }
    Ok(())
}

/// Why such an address stays here.
pub const PERSONAL: &str =
    "Its address looks like one made for you, and anyone who has it could use the server as you";

/// Whether an address has a long random part. Some services give each person
/// their own address and need no other sign-in.
pub fn personal(server: &Value) -> bool {
    let Some(url) = server["url"].as_str() else {
        return false;
    };
    let mixed = |s: &str| {
        s.bytes().any(|b| b.is_ascii_digit()) && s.bytes().any(|b| b.is_ascii_alphabetic())
    };
    url.split(['/', '?', '&', '=']).skip(3).any(|part| {
        let hex = |s: &str| s.bytes().all(|b| b.is_ascii_hexdigit());
        let id: Vec<_> = part.split('-').collect();
        let uuid = id.iter().map(|s| s.len()).eq([8, 4, 4, 4, 12]) && id.iter().all(|s| hex(s));
        uuid || part
            .split(['-', '_', '.', '~', '%'])
            .any(|word| word.len() >= 16 && mixed(word))
    })
}

/// The settings a harness needs for a server from another one.
pub fn translate(h: &str, item: &Resource) -> Result<Value> {
    let server = item.server.as_ref().context("No MCP definition")?;
    let literal = variables::literal_args(crate::native::owner(item), server);
    variables::translate(h, canonical(item)?, literal)
}

/// The variables a server gets from the environment of its harness.
pub fn reads(item: &Resource) -> BTreeSet<String> {
    item.server.as_ref().map_or_else(BTreeSet::new, |server| {
        variables::used(crate::native::owner(item), server)
    })
}

/// Fill in those variables from RigRune's own environment, to test a server.
pub fn fill(item: &Resource, config: &mut Value) -> Result<()> {
    let server = item.server.as_ref().context("No MCP definition")?;
    let value = |name: &str| std::env::var(name).ok();
    variables::fill(crate::native::owner(item), server, config, value)
}

/// Which variables a server gets from the environment, for a review.
pub fn environment(h: &str, item: &Resource) -> Option<String> {
    let server = item.server.as_ref()?;
    let names = reads(item);
    if names.is_empty() {
        return None;
    }
    let allow = match (h, names.len()) {
        ("Kiro", 1) => ", after you allow it in Kiro",
        ("Kiro", _) => ", after you allow them in Kiro",
        _ => "",
    };
    let list = names.into_iter().collect::<Vec<_>>().join(", ");
    let url = URLS.iter().find_map(|key| server[key].as_str());
    let site = url.and_then(|url| url.split(['/', '?']).nth(2));
    Some(match site {
        Some(site) => format!("Sends {list} to {site}{allow}"),
        None => format!("Reads {list} from the environment{allow}"),
    })
}

/// A command on the PATH, or a full path. Harnesses start servers from
/// different folders, so a relative path leads somewhere else in each.
pub fn runnable(program: &str) -> bool {
    crate::deploy::valid_name(program)
        || program.starts_with('/') && !program.contains(char::is_control)
}

/// Start a program by its name instead of its full path, where this computer's
/// PATH finds the same one. Other computers can have it somewhere else.
pub fn by_name(definition: &mut Value) {
    let Some(program) = definition["command"].as_str().map(Path::new) else {
        return;
    };
    let name = program.file_name().and_then(|name| name.to_str());
    // An app that starts from a menu can lack the folders that a shell adds.
    let home = std::env::var("HOME").unwrap_or_default();
    let path = std::env::var("PATH").unwrap_or_default();
    let path = format!("{path}:{home}/.local/bin:{home}/.cargo/bin");
    if let Some(name) = name.filter(|name| program.is_absolute() && crate::deploy::valid_name(name))
        && let Some(found) = super::shared::which(name, &path)
        && let (Ok(found), Ok(program)) = (found.canonicalize(), program.canonicalize())
        && found == program
    {
        definition["command"] = json!(name);
    }
}

/// How a repository writes a home folder, so that each computer fills in its
/// own. Claude Code reads the same variable in a project's `.mcp.json`.
pub const HOME: &str = "${HOME}";

/// Change what a path in the program or its arguments starts with, also behind
/// an option as in `--root=/home/me/notes` or `/home/me/notes:/data`.
fn rebase(definition: &mut Value, from: &str, to: &str) {
    let change = |text: &str| {
        let (mut out, mut rest) = (String::new(), text);
        while let Some((before, after)) = rest.split_once(from) {
            out.push_str(before);
            let starts = out.is_empty() || out.ends_with(['=', ':', ',']);
            let ends = after.is_empty() || after.starts_with(['/', ':', ',']);
            out.push_str(if starts && ends { to } else { from });
            rest = after;
        }
        out + rest
    };
    let map = definition.as_object_mut().into_iter().flatten();
    for (_, value) in map.filter(|(key, _)| matches!(key.as_str(), "command" | "args")) {
        let texts = match value {
            Value::Array(values) => &mut values[..],
            value => std::slice::from_mut(value),
        };
        for value in texts {
            if let Some(text) = value.as_str() {
                *value = json!(change(text));
            }
        }
    }
}

/// Write this computer's home folder as `${HOME}`.
pub fn leave_home(definition: &mut Value, home: &Path) {
    if let Some(home) = home.to_str().filter(|home| home.len() > 1) {
        rebase(definition, home, HOME);
    }
}

/// Write `${HOME}` as this computer's home folder. Not every harness fills in
/// variables there.
pub fn at_home(definition: &mut Value, home: &Path) {
    if let Some(home) = home.to_str() {
        rebase(definition, HOME, home);
    }
}

/// The full path a server starts from, if that program isn't on this computer.
pub fn missing(definition: &Value) -> Option<&str> {
    let program = match &definition["command"] {
        Value::Array(words) => words.first()?,
        program => program,
    };
    let program = program.as_str()?;
    (program.starts_with('/') && !Path::new(program).exists()).then_some(program)
}

/// Whether `ours` is `other`, only started from a full path where the other
/// has the program's name. Whether a name is enough depends on the computer,
/// and on whether RigRune runs in a terminal.
pub fn same_program(other: &Value, ours: &Value) -> bool {
    let [name, path] = [other, ours].map(|server| server["command"].as_str().map(Path::new));
    let named = path
        .is_some_and(|path| path.is_absolute() && path.file_name() == name.map(Path::as_os_str));
    let mut ours = ours.clone();
    ours["command"] = other["command"].clone();
    named && *other == ours
}

/// Whether other harnesses on this computer could run or reach the server.
/// Another computer may not have the same path, so packages are stricter.
pub fn deployable(definition: &Value) -> Result<()> {
    let mut checked = plain(definition)?;
    if let Some(program) = definition["command"].as_str() {
        ensure!(
            runnable(program),
            "`{program}` can't be found from every folder. Use its full path, or a command on your PATH"
        );
        checked["command"] = json!("program");
    }
    transport(&checked)?;
    ensure!(
        !secret_args(definition),
        "Potential credentials in command arguments. Create a separate definition without secrets"
    );
    Ok(())
}

fn secret_args(definition: &Value) -> bool {
    let args = definition["args"].as_array().into_iter().flatten();
    let mut args = args.filter_map(Value::as_str).peekable();
    let mut previous = "";
    while let Some(arg) = args.next() {
        // `docker run -e TOKEN` names a variable without its value, and
        // `--token ${TOKEN}` has none either.
        let named = !arg.contains('=')
            && (matches!(previous, "-e" | "--env")
                || arg.starts_with('-')
                    && args
                        .peek()
                        .is_some_and(|next| variables::only_reference(next)));
        previous = arg;
        if variables::only_reference(arg) {
            continue;
        }
        let arg = arg.to_lowercase();
        if !named && names_secret(&arg)
            || ["bearer ", "headers", "sk-", "ghp_"]
                .iter()
                .any(|s| arg.contains(s))
        {
            return true;
        }
    }
    false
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
        ("Copilot · VS Code", None) => {
            let mut v = server.clone();
            v["type"] = json!("stdio");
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

pub(super) fn text(value: &Value, what: &str) -> Result<String> {
    Ok(match value {
        Value::String(s) => s.clone(),
        Value::Number(_) | Value::Bool(_) => value.to_string(),
        _ => bail!("Expected text in {what}"),
    })
}

/// Split a local server entry into the config RigRune starts it with and the
/// settings that stay on the harness entry. Nothing is expanded or run.
pub fn launch(server: &Value) -> Result<(Value, Map<String, Value>)> {
    let map = server.as_object().context(UNREADABLE)?;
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
        Path::new(&program).file_name() != Some("rigrune".as_ref()),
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
