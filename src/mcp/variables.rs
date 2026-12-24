//! References to environment variables in server definitions. Each harness
//! writes them its own way and some can't read them at all. Between two
//! harnesses, a reference looks as it does in Claude Code: `${NAME}` or
//! `${NAME:-default}`. RigRune only looks up a value to test a server.
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

/// Set by Claude Code itself, for its own project or plugin.
const CLAUDE_ONLY: [&str; 3] = [
    "CLAUDE_PROJECT_DIR",
    "CLAUDE_PLUGIN_ROOT",
    "CLAUDE_PLUGIN_DATA",
];

#[derive(Debug, PartialEq)]
enum Part<'a> {
    Text(&'a str),
    Variable(&'a str, Option<&'a str>),
}

fn valid(name: &str) -> bool {
    !name.starts_with(|c: char| c.is_ascii_digit())
        && !name.is_empty()
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Whether an environment variable or a header can have this name.
pub(super) fn named(name: &str, header: bool) -> bool {
    valid(name)
        || header
            && !name.is_empty()
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

/// Split text at its references. Other `${…}` forms belong to one harness.
fn parts(mut text: &str) -> Result<Vec<Part<'_>>> {
    let mut found = vec![];
    while let Some((before, rest)) = text.split_once("${") {
        let (inner, after) = rest
            .split_once('}')
            .context("It has a `${` without a closing `}`")?;
        let (name, default) = match inner.split_once(":-") {
            Some((name, default)) => (name, Some(default)),
            None => (inner, None),
        };
        // The text could be part of a password, so don't repeat it.
        ensure!(
            valid(name),
            "It has a `${{…}}` value that other harnesses don't read"
        );
        found.push(Part::Text(before));
        found.push(Part::Variable(name, default));
        text = after;
    }
    found.push(Part::Text(text));
    found.retain(|part| *part != Part::Text(""));
    Ok(found)
}

/// Whether text in a harness's settings reaches the server as it is.
fn literal(h: &str) -> bool {
    matches!(h, "Codex" | "Antigravity")
}

/// Whether a harness looks for references in this text.
fn expands(h: &str, text: &str) -> bool {
    match h {
        "OpenCode" | "Kilo Code" => text.contains("{env:"),
        _ => !literal(h),
    }
}

/// A value from a harness's settings, with its references in the common form.
pub(super) fn read(h: &str, text: &str) -> Result<String> {
    ensure!(
        !matches!(h, "OpenCode" | "Kilo Code") || !text.contains("{file:"),
        "Only {h} can take a value from a file"
    );
    if !expands(h, text) {
        return Ok(text.into());
    }
    let mut text = match h {
        "OpenCode" | "Kilo Code" => text.replace("{env:", "${"),
        "Cursor" | "Kiro" => {
            for own in ["${userHome}", "${workspaceFolder", "${pathSeparator}"] {
                ensure!(!text.contains(own), "`{own}` is something only {h} knows");
            }
            text.replace("${env:", "${")
        }
        _ => text.to_owned(),
    };
    if h == "Gemini CLI" {
        // Gemini CLI also reads $NAME.
        let mut out = String::new();
        let mut rest = text.as_str();
        while let Some((before, after)) = rest.split_once('$') {
            let end = after
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap_or(after.len());
            out.push_str(before);
            if valid(&after[..end]) {
                out.push_str(&format!("${{{}}}", &after[..end]));
                rest = &after[end..];
            } else {
                out.push('$');
                rest = after;
            }
        }
        text = out + rest;
    }
    parts(&text)?;
    Ok(text)
}

/// Whether `value` is one reference, with at most a word such as `Bearer`
/// before it, or something plainly harmless. Anything else could be a secret.
pub(super) fn safe(name: &str, value: &str) -> bool {
    let Ok(found) = parts(value) else {
        return false;
    };
    let word = |text: &str| {
        !text.is_empty() && text.len() <= 10 && text.bytes().all(|b| b.is_ascii_alphabetic())
    };
    let default = |default: &Option<&str>| default.is_none_or(|d| harmless(name, d));
    match &found[..] {
        [Part::Variable(_, d)] => default(d),
        [Part::Text(scheme), Part::Variable(_, d)] => {
            scheme.strip_suffix(' ').is_some_and(word) && default(d)
        }
        [Part::Text(text)] => harmless(name, text),
        [] => true,
        _ => false,
    }
}

/// Whether an argument is a reference, alone or after its name, as in
/// `--token=${TOKEN}` and `Authorization: Bearer ${TOKEN}`.
pub(super) fn only_reference(arg: &str) -> bool {
    match &parts(arg).unwrap_or_default()[..] {
        [Part::Variable(_, None)] => true,
        [Part::Text(name), Part::Variable(_, None)] => {
            name.len() <= 60
                && name.ends_with(['=', ':', ' '])
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphabetic() || b"-_=: ".contains(&b))
        }
        _ => false,
    }
}

/// A switch, a small number, a word or two, or the address of an API, under a
/// name that doesn't suggest a secret.
pub(crate) fn harmless(name: &str, value: &str) -> bool {
    let lower = name.to_lowercase();
    let private = [
        "key",
        "pass",
        "pwd",
        "cred",
        "auth",
        "cookie",
        "session",
        "dsn",
        "pin",
        "signature",
        "private",
    ];
    if super::definition::names_secret(name) || private.iter().any(|word| lower.contains(word)) {
        return false;
    }
    let digits = value.len() <= 6 && value.bytes().all(|b| b.is_ascii_digit());
    let one_case = |s: &str| {
        s.bytes().all(|b| b.is_ascii_lowercase()) || s.bytes().all(|b| b.is_ascii_uppercase())
    };
    let words = value.len() <= 60
        && value
            .split([',', '-', '_', '.', ' '])
            .all(|word| word.len() <= 20 && one_case(word));
    // Webhook addresses keep their secret in the path, so only parts such as
    // `api` and `v4` pass.
    let site = value.strip_prefix("https://").is_some_and(|address| {
        let mut parts = address.trim_end_matches('/').split('/');
        parts.next().is_some_and(|host| {
            host.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-:".contains(&b))
        }) && parts.all(|part| {
            part.len() <= 6
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
    });
    digits || words || site
}

/// Whether part of an address's query is a plain option, such as
/// `features=docs,database`.
pub(super) fn option(part: &str) -> bool {
    part.is_empty()
        || part.split_once('=').is_some_and(|(name, value)| {
            let value = value.replace("%2C", ",").replace("%2F", ",");
            let word = |b: u8| b.is_ascii_alphabetic() || b"-_".contains(&b);
            name.len() <= 30 && name.bytes().all(word) && harmless(name, &value.replace('/', ","))
        })
}

/// The variables a harness fills in for one of its servers.
pub fn used(h: &str, server: &Value) -> BTreeSet<String> {
    let mut map = server.as_object().cloned().unwrap_or_default();
    let env = take_env(h, &mut map).unwrap_or_default();
    let headers = take_headers(h, &mut map).unwrap_or_default();
    let args = ["command", "args"]
        .iter()
        .filter_map(|key| server[key].as_array())
        .flatten()
        .filter_map(|arg| filled(h, arg.as_str()?));
    env.values()
        .chain(headers.values())
        .filter_map(|value| value.as_str().map(str::to_owned))
        .chain(args)
        .flat_map(|text| {
            parts(&text)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|part| match part {
                    Part::Variable(name, _) => Some(name.to_owned()),
                    Part::Text(_) => None,
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// A value in the common form, when `h` fills in references there.
fn filled(h: &str, text: &str) -> Option<String> {
    expands(h, text).then(|| read(h, text).ok())?
}

/// Fill in a server's references the way its harness does, to test it.
/// `config` is what [`super::launch`] gives for it.
pub(super) fn fill(
    h: &str,
    server: &Value,
    config: &mut Value,
    value: impl Fn(&str) -> Option<String>,
) -> Result<()> {
    let mut missing = BTreeSet::new();
    if let Some(passed) = server.get("env_vars") {
        let mut only = Map::from_iter([("env_vars".to_owned(), passed.clone())]);
        for (name, _) in take_env(h, &mut only)? {
            match value(&name) {
                Some(found) => config["env"][name] = json!(found),
                None => _ = missing.insert(name),
            }
        }
    }
    let map = config.as_object_mut().context("Expected a server")?;
    let (mut args, mut env) = (map.remove("args"), map.remove("env"));
    let values = args.iter_mut().filter_map(Value::as_array_mut).flatten();
    let values = values.chain(
        env.iter_mut()
            .filter_map(Value::as_object_mut)
            .flat_map(Map::values_mut),
    );
    for entry in values {
        let Some(text) = entry.as_str().and_then(|text| filled(h, text)) else {
            continue;
        };
        let mut out = String::new();
        for part in parts(&text)? {
            match part {
                Part::Text(text) => out.push_str(text),
                Part::Variable(name, default) => {
                    match value(name).or_else(|| default.map(str::to_owned)) {
                        Some(found) => out.push_str(&found),
                        None => {
                            missing.insert(name.to_owned());
                        }
                    }
                }
            }
        }
        *entry = json!(out);
    }
    for (key, values) in [("args", args), ("env", env)] {
        if let Some(values) = values {
            map.insert(key.into(), values);
        }
    }
    let list = missing.into_iter().collect::<Vec<_>>().join(", ");
    ensure!(
        list.is_empty(),
        "{list} isn't set where RigRune started, so this server can't be tested here. Your harness may still have it."
    );
    Ok(())
}

/// Write a value in the way `h` reads it. `place` is the setting it is in.
fn write(h: &str, place: &str, text: &str) -> Result<String> {
    let mut out = String::new();
    for part in parts(text)? {
        let (name, default) = match part {
            Part::Text(text) => {
                out.push_str(text);
                continue;
            }
            Part::Variable(name, default) => (name, default),
        };
        ensure!(
            h == "Claude Code" || !CLAUDE_ONLY.contains(&name),
            "Only Claude Code sets {name}"
        );
        ensure!(
            !literal(h) && (h != "Kiro" || place != "args"),
            "{h} doesn't fill in variables in `{place}`, and this server reads {name} there"
        );
        out.push_str(&match (h, default) {
            ("Claude Code" | "Gemini CLI" | "GitHub Copilot" | "Grok", Some(value)) => {
                format!("${{{name}:-{value}}}")
            }
            (_, Some(_)) => bail!("{h} can't read {name} with a default value"),
            ("OpenCode" | "Kilo Code", None) => format!("{{env:{name}}}"),
            ("Cursor", None) => format!("${{env:{name}}}"),
            _ => format!("${{{name}}}"),
        });
    }
    Ok(out)
}

/// `docker run -e NAME=${NAME}` does the same as `-e NAME` when Docker itself
/// gets the variable, which harnesses that can't fill in arguments can do.
fn pass_to_container(map: &mut Map<String, Value>, env: &mut Option<Value>) {
    let program = map.get("command").and_then(Value::as_str);
    if !program.is_some_and(|p| matches!(p.rsplit('/').next(), Some("docker" | "podman"))) {
        return;
    }
    let args = map.get_mut("args").and_then(Value::as_array_mut);
    let env = env.get_or_insert_with(|| json!({}));
    let mut previous = String::new();
    for arg in args.into_iter().flatten() {
        let text = arg.as_str().unwrap_or_default().to_owned();
        if matches!(previous.as_str(), "-e" | "--env")
            && let Some((name, value)) = text.split_once('=')
            && value == format!("${{{name}}}")
            // Its own settings can give Docker another value.
            && env.get(name).is_none_or(|own| own == value)
        {
            env[name] = json!(value);
            *arg = json!(name);
        }
        previous = text;
    }
}

/// Turn a definition in the common form into the settings of `h`. Codex and
/// Antigravity name variables in other ways, or only pass them on.
pub(super) fn translate(h: &str, mut definition: Value, literal_args: bool) -> Result<Value> {
    let map = definition.as_object_mut().context("Expected a server")?;
    let mut env = map.remove("env");
    let headers = map.remove("headers");
    if !literal_args && (literal(h) || h == "Kiro") {
        pass_to_container(map, &mut env);
    }
    if !literal_args && let Some(args) = map.get_mut("args").and_then(Value::as_array_mut) {
        for arg in args {
            *arg = json!(write(h, "args", arg.as_str().unwrap_or_default())?);
        }
    }
    let mut entry = super::definition::convert(h, &definition)?;
    let mut plain = Map::new();
    let mut forwarded = vec![];
    for (name, value) in env.iter().filter_map(Value::as_object).flatten() {
        let text = value.as_str().unwrap_or_default();
        match &parts(text)?[..] {
            [Part::Variable(from, None)] if literal(h) => {
                ensure!(
                    from == name,
                    "{h} only passes on variables under their own name, and this server gets {name} from {from}"
                );
                forwarded.push(name);
            }
            _ => {
                plain.insert(name.clone(), json!(write(h, "env", text)?));
            }
        }
    }
    // Antigravity's servers get its whole environment.
    if h == "Codex" && !forwarded.is_empty() {
        entry["env_vars"] = json!(forwarded);
    }
    if !plain.is_empty() {
        let key = match h {
            "OpenCode" | "Kilo Code" => "environment",
            _ => "env",
        };
        entry[key] = Value::Object(plain);
    }
    let (mut plain, mut named) = (Map::new(), Map::new());
    for (name, value) in headers.iter().filter_map(Value::as_object).flatten() {
        let text = value.as_str().unwrap_or_default();
        match &parts(text)?[..] {
            [Part::Variable(from, None)] if h == "Codex" => {
                named.insert(name.clone(), json!(from));
            }
            [Part::Text("Bearer "), Part::Variable(from, None)]
                if h == "Codex" && name.eq_ignore_ascii_case("authorization") =>
            {
                entry["bearer_token_env_var"] = json!(from);
            }
            _ => {
                plain.insert(name.clone(), json!(write(h, "headers", text)?));
            }
        }
    }
    for (key, map) in [
        (
            if h == "Codex" {
                "http_headers"
            } else {
                "headers"
            },
            plain,
        ),
        ("env_http_headers", named),
    ] {
        if !map.is_empty() {
            entry[key] = Value::Object(map);
        }
    }
    Ok(entry)
}

/// Take the settings that hold environment variables out of an entry, in the
/// common form.
pub(super) fn take_env(h: &str, map: &mut Map<String, Value>) -> Result<Map<String, Value>> {
    let mut env = Map::new();
    for key in ["env", "environment"] {
        for (name, value) in map
            .remove(key)
            .iter()
            .filter_map(Value::as_object)
            .flatten()
        {
            let value = super::definition::text(value, name)?;
            env.insert(name.clone(), json!(read(h, &value)?));
        }
    }
    for entry in map
        .remove("env_vars")
        .iter()
        .filter_map(Value::as_array)
        .flatten()
    {
        let name = match entry {
            Value::Object(entry) if entry.get("source").is_none_or(|s| s == "local") => {
                entry.get("name").and_then(Value::as_str)
            }
            entry => entry.as_str(),
        };
        let name = name
            .filter(|name| valid(name))
            .context("`env_vars` has an entry that can't be copied")?;
        env.insert(name.into(), json!(format!("${{{name}}}")));
    }
    Ok(env)
}

/// Take the request headers out of an entry, in the common form.
pub(super) fn take_headers(h: &str, map: &mut Map<String, Value>) -> Result<Map<String, Value>> {
    let mut headers = Map::new();
    for key in ["headers", "http_headers"] {
        for (name, value) in map
            .remove(key)
            .iter()
            .filter_map(Value::as_object)
            .flatten()
        {
            let value = super::definition::text(value, name)?;
            headers.insert(name.clone(), json!(read(h, &value)?));
        }
    }
    let named = map.remove("env_http_headers");
    for (name, from) in named.iter().filter_map(Value::as_object).flatten() {
        let from = from.as_str().filter(|from| valid(from));
        let from = from.context("`env_http_headers` has an entry that can't be copied")?;
        headers.insert(name.clone(), json!(format!("${{{from}}}")));
    }
    if let Some(from) = map.remove("bearer_token_env_var") {
        let from = from.as_str().filter(|from| valid(from));
        let from = from.context("`bearer_token_env_var` can't be copied")?;
        headers.insert("Authorization".into(), json!(format!("Bearer ${{{from}}}")));
    }
    Ok(headers)
}

/// Whether a harness passes `${NAME}` in arguments to the server as it is.
pub(super) fn literal_args(h: &str, server: &Value) -> bool {
    !expands(h, &server["command"].to_string())
}

/// A header whose variable someone still has to name, as in `Bearer ${}`.
pub(super) const BLANK: &str = "${}";

/// Take the request headers out of a config someone pasted. One that could
/// hold a secret loses its value and becomes a blank. A setup page doesn't
/// say which harness it is for, so every way to refer to a variable counts.
pub(super) fn pasted_headers(map: &mut Map<String, Value>) -> Map<String, Value> {
    // Codex names variables beside the headers instead of in them.
    let mut found = Map::new();
    if let Some(from) = map.remove("bearer_token_env_var") {
        let from = from.as_str().unwrap_or_default();
        found.insert("Authorization".into(), json!(format!("Bearer ${{{from}}}")));
    }
    if let Some(Value::Object(named)) = map.remove("env_http_headers") {
        found.extend(named.into_iter().map(|(name, from)| {
            let from = from.as_str().unwrap_or_default();
            (name, json!(format!("${{{from}}}")))
        }));
    }
    for key in ["headers", "http_headers"] {
        if let Some(Value::Object(values)) = map.remove(key) {
            found.extend(values);
        }
    }
    found.retain(|name, _| named(name, true));
    for (name, value) in &mut found {
        let mut text = value.as_str().unwrap_or_default().to_owned();
        text = text.replace("${env:", "${").replace("{env:", "${");
        // Shells read $NAME. Only capitals, so part of a password isn't a name.
        if let Some((before, from)) = text.split_once('$')
            && valid(from)
            && !from.bytes().any(|b| b.is_ascii_lowercase())
        {
            text = format!("{before}${{{from}}}");
        }
        if text.is_empty() || !safe(name, &text) {
            let schemes = ["Bearer ", "Basic ", "Token "];
            let scheme = schemes.iter().find(|scheme| text.starts_with(**scheme));
            text = format!("{}{BLANK}", scheme.unwrap_or(&""));
        }
        *value = json!(text);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_test_fills_in_what_the_harness_would() {
        let value = |name: &str| (name == "TOKEN").then(|| "abc".to_owned());
        let start = |h: &str, server: Value| {
            let (mut config, _) = super::super::launch(&server).unwrap();
            fill(h, &server, &mut config, value).map(|()| config)
        };
        let filled = json!({"command":"docs","args":["--port","1","abc"],"env":{"A":"abc"}});
        for (h, args, env) in [
            ("Claude Code", ["${PORT:-1}", "${TOKEN}"], "${TOKEN}"),
            ("Gemini CLI", ["${PORT:-1}", "$TOKEN"], "$TOKEN"),
            ("Cursor", ["1", "${env:TOKEN}"], "${env:TOKEN}"),
            ("OpenCode", ["1", "{env:TOKEN}"], "{env:TOKEN}"),
        ] {
            let server =
                json!({"command":"docs","args":["--port",args[0],args[1]],"env":{"A":env}});
            assert_eq!(start(h, server).unwrap(), filled, "{h}");
        }
        // Codex passes text on as it is and names variables beside it.
        assert_eq!(
            start(
                "Codex",
                json!({"command":"docs","args":["${TOKEN}"],"env_vars":["TOKEN"]})
            )
            .unwrap(),
            json!({"command":"docs","args":["${TOKEN}"],"env":{"TOKEN":"abc"}})
        );
        let missing = start("Grok", json!({"command":"docs","args":["${OTHER}"]}));
        assert!(missing.unwrap_err().to_string().contains("OTHER isn't set"));
    }
}
