//! Read MCP servers from what a server's setup page tells people to paste: a
//! config file, an `mcp add` command, a command to run or a URL. Nothing here
//! runs a command or connects to anything.
use super::{
    definition::{LABELS, URLS, address},
    variables,
};
use crate::deploy::valid_name;
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::path::Path;

/// A server ready to add. `config` holds `command`, `args`, `env` and `cwd`,
/// or the `url` and `headers` of a remote one. A value still to fill in is
/// empty, or `${}` in a header.
#[derive(Serialize, Deserialize)]
pub struct Draft {
    pub name: String,
    pub config: Value,
    /// What the pasted text also said that isn't kept.
    #[serde(default)]
    pub notes: Vec<String>,
    /// The package it starts, when no version is fixed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub newest: Option<String>,
}

/// Where the tools that people copy from keep their servers.
const LISTS: [&str; 5] = [
    "mcpServers",
    "mcp_servers",
    "context_servers",
    "servers",
    "mcp",
];

pub fn read(text: &str, home: &Path) -> Result<Vec<Draft>> {
    ensure!(text.len() <= 256 * 1024, "Paste less than 256 KB");
    let text = unfenced(text);
    ensure!(!text.is_empty(), "Paste a command, URL or config");
    let found = if text.starts_with(['{', '"']) {
        let wrapped = format!("{{{}}}", text.trim_end_matches(','));
        let source = if text.starts_with('"') {
            &wrapped
        } else {
            &text
        };
        let value = crate::jsonc::value(source)
            .map_err(|e| anyhow::anyhow!("This JSON isn't complete. {e}"))?
            .unwrap_or_default();
        servers(&value)?
    } else if text.lines().any(|line| line.trim().starts_with("[mcp")) {
        let value: Value = toml::from_str(&text)
            .map_err(|e| anyhow::anyhow!("This TOML isn't complete. {}", e.message()))?;
        servers(&value)?
    } else {
        vec![command(&text, home)?]
    };
    ensure!(!found.is_empty(), "This config has no MCP servers in it");
    ensure!(found.len() <= 50, "Add up to 50 servers at a time");
    found
        .into_iter()
        .map(|(name, server)| {
            draft(name.clone(), &server, home).map_err(|e| anyhow::anyhow!("Can't add {name}. {e}"))
        })
        .collect()
}

/// Take off a Markdown code fence and shell prompts.
fn unfenced(text: &str) -> String {
    text.trim()
        .lines()
        .filter(|line| !line.trim_start().starts_with("```"))
        .map(|line| line.strip_prefix("$ ").unwrap_or(line))
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

fn defines(value: &Value) -> bool {
    value.get("command").is_some() || URLS.iter().any(|key| value.get(key).is_some())
}

fn servers(value: &Value) -> Result<Vec<(String, Value)>> {
    let map = value.as_object().context("Expected a JSON object")?;
    if defines(value) {
        let name = match map.get("name").and_then(Value::as_str) {
            Some(name) => name.to_owned(),
            None => guess(value),
        };
        return Ok(vec![(name, value.clone())]);
    }
    if let Some(list) = LISTS.iter().find_map(|key| map.get(*key)) {
        return servers(list);
    }
    ensure!(
        map.values().all(defines),
        "This config has no MCP servers in it. Each one needs a command or a URL"
    );
    Ok(map
        .iter()
        .map(|(name, server)| (name.clone(), server.clone()))
        .collect())
}

/// Split a line the way a shell does, without expanding anything.
fn split(text: &str) -> Result<Vec<String>> {
    let mut words = vec![];
    let mut word: Option<String> = None;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            // A line continued on the next one is still one command.
            '\\' => match chars.next() {
                Some('\n') => (),
                Some(next) => word.get_or_insert_default().push(next),
                None => bail!("The command ends in a backslash"),
            },
            '\'' | '"' => {
                let word = word.get_or_insert_default();
                loop {
                    match chars.next().context("The command has an open quote")? {
                        end if end == c => break,
                        '\\' if c == '"' => match chars.next() {
                            Some(next @ ('"' | '\\' | '$' | '`')) => word.push(next),
                            Some('\n') => (),
                            Some(next) => word.extend(['\\', next]),
                            None => bail!("The command has an open quote"),
                        },
                        other => word.push(other),
                    }
                }
            }
            c if c.is_whitespace() => words.extend(word.take()),
            c => word.get_or_insert_default().push(c),
        }
    }
    words.extend(word);
    Ok(words)
}

/// Shells read `~` as the home folder. Harnesses don't.
fn expanded(word: &str, home: &Path) -> String {
    match word.strip_prefix("~/") {
        Some(rest) => home.join(rest).display().to_string(),
        None => word.to_owned(),
    }
}

fn assignment(word: &str) -> Option<(String, Value)> {
    let (name, value) = word.split_once('=')?;
    let valid = !name.starts_with(|c: char| c.is_ascii_digit())
        && !name.is_empty()
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    valid.then(|| (name.to_owned(), json!(value)))
}

fn command(text: &str, home: &Path) -> Result<(String, Value)> {
    let mut words = split(text)?
        .into_iter()
        .map(|word| expanded(&word, home))
        .peekable();
    let mut env = Map::new();
    if words.peek().is_some_and(|word| word == "env") {
        words.next();
    }
    while let Some(pair) = words.peek().and_then(|word| assignment(word)) {
        env.extend([pair]);
        words.next();
    }
    let words = words.collect::<Vec<_>>();
    let is = |i: usize, name: &str| words.get(i).is_some_and(|word| word == name);
    if is(1, "mcp") && is(2, "add-json") {
        let mut rest = words[3..].iter().filter(|word| !word.starts_with('-'));
        let name = rest.next().context("The command names no server")?;
        let server = rest.find(|word| word.starts_with('{'));
        let server = server.context("The command has no JSON in it")?;
        let value = serde_json::from_str(server).context("The command's JSON isn't complete")?;
        return Ok((name.clone(), value));
    }
    if is(1, "mcp") && is(2, "add") {
        return added(&words[3..]);
    }
    if let Some(i) = words.iter().position(|word| word == "--add-mcp") {
        let server = words.get(i + 1).context("The command has no JSON in it")?;
        let value = serde_json::from_str(server).context("The command's JSON isn't complete")?;
        let mut found = servers(&value)?;
        return found.pop().context("The command has no server in it");
    }
    let (program, args) = words.split_first().context("Paste a command to run")?;
    if args.is_empty() && env.is_empty() && program.contains("://") {
        let server = json!({"url":program});
        return Ok((guess(&server), server));
    }
    ensure!(
        !program.contains(char::is_whitespace) && !(args.is_empty() && !program.contains('/')),
        "This isn't a command, URL or config. Paste one from the server's setup page"
    );
    let mut server = json!({"command":program,"args":args});
    if !env.is_empty() {
        server["env"] = Value::Object(env);
    }
    Ok((guess(&server), server))
}

/// `mcp add` as Claude Code, Codex, Gemini CLI and tools like them take it.
fn added(words: &[String]) -> Result<(String, Value)> {
    let (mut env, mut headers) = (Map::new(), Map::new());
    let mut server = Map::new();
    let mut positional: Vec<String> = vec![];
    let mut words = words.iter().peekable();
    while let Some(word) = words.next() {
        let remote = positional.get(1).is_some_and(|word| word.contains("://"));
        if word == "--" {
            positional.extend(words.by_ref().cloned());
            break;
        }
        // Options after a program belong to it.
        if !word.starts_with('-') || positional.len() > 1 && !remote {
            positional.push(word.clone());
            continue;
        }
        let (option, inline) = match word.split_once('=') {
            Some((option, value)) if word.starts_with("--") => (option, Some(value.to_owned())),
            _ => (word.as_str(), None),
        };
        let mut value = || {
            inline
                .clone()
                .or_else(|| words.next().cloned())
                .with_context(|| format!("`{option}` has no value"))
        };
        match option {
            "-e" | "--env" => {
                let first = value()?;
                env.extend([assignment(&first)
                    .with_context(|| format!("Write `{option}` as NAME=value"))?]);
                // One option can set several variables.
                while let Some(pair) = words.peek().and_then(|word| assignment(word)) {
                    env.extend([pair]);
                    words.next();
                }
            }
            "-H" | "--header" => {
                let header = value()?;
                let (name, value) = header.split_once(':').unwrap_or((&header, ""));
                headers.insert(name.trim().into(), json!(value.trim()));
            }
            "-t" | "--transport" | "--type" => {
                server.insert("type".into(), json!(value()?));
            }
            "--url" => {
                server.insert("url".into(), json!(value()?));
            }
            "--bearer-token-env-var" => {
                server.insert("bearer_token_env_var".into(), json!(value()?));
            }
            // These say where or how one tool keeps the server.
            "--client-secret" | "--trust" | "--web" | "-d" | "--debug" => (),
            _ => {
                value()?;
            }
        }
    }
    let mut positional = positional.into_iter();
    let name = positional.next().context("The command names no server")?;
    if let Some(target) = positional.next() {
        if target.contains("://") {
            server.insert("url".into(), json!(target));
        } else {
            server.remove("type");
            server.insert("command".into(), json!(target));
            server.insert("args".into(), positional.collect());
        }
    }
    for (key, values) in [("env", env), ("headers", headers)] {
        if !values.is_empty() {
            server.insert(key.into(), Value::Object(values));
        }
    }
    ensure!(
        defines(&json!(server)),
        "The command has no program or URL after the name"
    );
    Ok((name, Value::Object(server)))
}

/// A name from the package, file or site a server comes from.
fn guess(server: &Value) -> String {
    if let Some(url) = URLS.iter().find_map(|key| server.get(key)?.as_str()) {
        let host = url.split("://").nth(1).unwrap_or(url);
        let host = host.split(['/', ':', '?']).next().unwrap_or(host);
        let labels = host.split('.').collect::<Vec<_>>();
        let site = labels[..labels.len().max(2) - 1]
            .iter()
            .rfind(|label| !matches!(**label, "mcp" | "api" | "www"));
        return clean(site.unwrap_or(&host));
    }
    let program = server["command"]
        .as_str()
        .or_else(|| server["command"][0].as_str())
        .unwrap_or_default();
    let args = server["args"]
        .as_array()
        .or_else(|| server["command"].as_array())
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>();
    let plain = |arg: &&&str| {
        !arg.starts_with('-') && !matches!(**arg, "run" | "dlx" | "exec" | "x") && **arg != program
    };
    let source = match program.rsplit('/').next() {
        // An image comes after its options, which can take values.
        Some("docker" | "podman") => args.iter().rfind(plain),
        Some(
            "npx" | "npm" | "pnpm" | "yarn" | "bunx" | "bun" | "deno" | "node" | "uvx" | "uv"
            | "pipx" | "python" | "python3" | "tsx",
        ) => args.iter().find(plain),
        _ => None,
    };
    let source = source.copied().unwrap_or(program);
    // `@scope/name@1.2` is a package, `dir/build/index.js` a file.
    let source = match source.rfind('@') {
        Some(at) if at > 0 => &source[..at],
        _ => source,
    };
    let source = source.split(':').next().unwrap_or(source);
    source
        .rsplit(['/', '@'])
        .map(clean)
        .find(|part| {
            !matches!(
                part.as_str(),
                "" | "mcp" | "server" | "index" | "main" | "cli" | "build" | "dist" | "src" | "bin"
            )
        })
        .unwrap_or_else(|| "server".into())
}

fn clean(name: &str) -> String {
    let name = [".js", ".mjs", ".ts", ".py"]
        .iter()
        .find_map(|end| name.strip_suffix(end))
        .unwrap_or(name);
    let mut name = name;
    for start in ["mcp-server-", "server-", "mcp-"] {
        name = name.strip_prefix(start).unwrap_or(name);
    }
    for end in ["-mcp-server", "-server-mcp", "-mcp", "-server"] {
        name = name.strip_suffix(end).unwrap_or(name);
    }
    named(name)
}

/// Every harness accepts letters, digits, hyphens and underscores.
fn named(name: &str) -> String {
    name.trim()
        .chars()
        .map(|c| match c {
            c if c.is_ascii_alphanumeric() || "-_.".contains(c) => c,
            _ => '-',
        })
        .collect::<String>()
        .trim_matches(['-', '.'])
        .to_owned()
}

/// Setup pages write `<your key>`, `YOUR_API_KEY` or `${API_KEY}` where a
/// value goes. Shared servers expand none of them.
fn placeholder(value: &str) -> bool {
    let lower = value.trim().to_lowercase();
    lower.is_empty()
        || lower.contains("${")
        || lower.contains("{env:")
        || lower.starts_with('$')
        || lower.starts_with('<') && lower.ends_with('>')
        || lower.starts_with('[') && lower.ends_with(']')
        || lower.chars().all(|c| "x*.-_".contains(c))
        || ["your", "insert", "replace", "changeme", "paste"]
            .iter()
            .any(|word| lower.split(['-', '_', ' ']).any(|part| part == *word))
}

/// Arguments the setup page leaves to the reader, such as `<folder>` or
/// `/path/to/repo`. Programs may expand `${NAME}` themselves.
fn unfilled(config: &Value) -> Vec<&str> {
    let args = config["args"].as_array().into_iter().flatten();
    args.filter_map(Value::as_str)
        .filter(|arg| {
            arg.starts_with("/path/to")
                || arg
                    .split_once('<')
                    .is_some_and(|(_, rest)| rest.contains('>'))
        })
        .collect()
}

fn quoted(names: impl IntoIterator<Item = impl std::fmt::Display>) -> String {
    let mut names = names
        .into_iter()
        .map(|name| format!("`{name}`"))
        .collect::<Vec<_>>();
    match names.pop() {
        Some(last) if !names.is_empty() => format!("{} and {last}", names.join(", ")),
        last => last.unwrap_or_default(),
    }
}

fn draft(name: String, server: &Value, home: &Path) -> Result<Draft> {
    let mut notes = vec![];
    // Only a harness reads the rest, such as a timeout or a list of tools.
    let ignored = |map: &Map<String, Value>| {
        let names = map
            .keys()
            .filter(|key| {
                !matches!(key.as_str(), "type" | "enabled" | "disabled")
                    && !LABELS.contains(&key.as_str())
            })
            .cloned()
            .collect::<Vec<_>>();
        (!names.is_empty()).then(|| {
            format!(
                "{} {} left out. Set {} in the harnesses that use {}.",
                quoted(&names),
                if names.len() == 1 { "is" } else { "are" },
                if names.len() == 1 { "it" } else { "them" },
                if names.len() == 1 { "it" } else { "them" },
            )
        })
    };
    let mut map = server
        .as_object()
        .context("Expected a server definition")?
        .clone();
    let url = URLS.iter().find_map(|key| map.remove(*key));
    let config = if let Some(url) = url {
        let url = url.as_str().context("Expected the URL as text")?.trim();
        ensure!(
            !matches!(map.get("type").and_then(Value::as_str), Some("sse")),
            "It uses SSE, which some harnesses no longer support. Use the server's HTTP address, often the same URL ending in /mcp"
        );
        address(url)?;
        let mut config = json!({"type":"http","url":url});
        let headers = variables::pasted_headers(&mut map);
        if !headers.is_empty() {
            config["headers"] = Value::Object(headers);
        }
        notes.extend(ignored(&map));
        config
    } else {
        // Older Zed settings put the whole command in an object.
        if let Some(Value::Object(command)) = map.get("command").cloned() {
            map.remove("command");
            for (key, value) in command {
                map.insert(if key == "path" { "command".into() } else { key }, value);
            }
        }
        let (mut config, extras) = super::launch(&Value::Object(map))?;
        for key in ["command", "cwd"] {
            if let Some(path) = config[key].as_str() {
                config[key] = json!(expanded(path, home));
            }
        }
        notes.extend(ignored(&extras));
        // `docker run -e TOKEN` passes on a variable that still needs a value.
        if matches!(config["command"].as_str(), Some("docker" | "podman")) {
            let args = config["args"].as_array().cloned().unwrap_or_default();
            for pair in args.windows(2) {
                if let [Value::String(flag), Value::String(name)] = pair
                    && matches!(flag.as_str(), "-e" | "--env")
                    && !name.contains('=')
                    && config["env"].get(name).is_none()
                {
                    config["env"][name] = json!("");
                }
            }
        }
        if let Some(env) = config.get_mut("env").and_then(Value::as_object_mut) {
            for value in env.values_mut() {
                if value.as_str().is_some_and(placeholder) {
                    *value = json!("");
                }
            }
        }
        // Servers already start in the project they are used in.
        if config["cwd"].as_str().is_some_and(placeholder) {
            config.as_object_mut().unwrap().remove("cwd");
        }
        config
    };
    check(&config)?;
    let unfilled = unfilled(&config);
    if !unfilled.is_empty() {
        notes.push(format!(
            "Replace {} with your own {}.",
            quoted(&unfilled),
            if unfilled.len() == 1 {
                "value"
            } else {
                "values"
            }
        ));
    }
    let args = config["args"].as_array().into_iter().flatten();
    let args = args.filter_map(Value::as_str).collect::<Vec<_>>();
    let newest = config["command"]
        .as_str()
        .and_then(|command| crate::package::abilities::newest(command, &args));
    Ok(Draft {
        name: named(&name),
        config,
        notes,
        newest,
    })
}

/// A server from a harness's settings with the values of its variables, which
/// only a private file can hold. None when it has others to fill in.
pub fn whole(name: &str, server: &Value, home: &Path) -> Option<Draft> {
    let draft = draft(name.into(), server, home).ok()?;
    let env = draft.config["env"].as_object()?;
    let open = env.values().any(|value| value == "")
        || !filled_headers(&mut draft.config.clone()).is_empty();
    (!open && draft.name == name).then_some(draft)
}

/// Leave out headers without a variable, and return their names.
fn filled_headers(config: &mut Value) -> Vec<String> {
    let mut blank = vec![];
    let Some(map) = config.as_object_mut() else {
        return blank;
    };
    if let Some(headers) = map.get_mut("headers").and_then(Value::as_object_mut) {
        headers.retain(|name, value| {
            let keep = !value
                .as_str()
                .is_some_and(|v| v.ends_with(variables::BLANK));
            if !keep {
                blank.push(name.clone());
            }
            keep
        });
        if headers.is_empty() {
            map.remove("headers");
        }
    }
    blank
}

/// What can be kept in the library and deployed from it.
fn check(config: &Value) -> Result<()> {
    if config.get("url").is_some() {
        let mut config = config.clone();
        filled_headers(&mut config);
        return super::deployable(&config);
    }
    super::definition::validate(config)?;
    let program = config["command"].as_str().unwrap_or_default();
    ensure!(
        super::definition::runnable(program),
        "`{program}` can't be found from every folder. Use its full path, or a command on your PATH"
    );
    let args = config["args"].as_array().into_iter().flatten();
    let mut previous = "";
    for arg in args.filter_map(Value::as_str) {
        // `--api-key abc`, `--api-key=abc` and `Authorization: abc` put a
        // secret where every process on the machine can see it.
        let (name, value) = match arg.split_once(['=', ':']) {
            Some((name, value)) => (name, value),
            None => (previous, arg),
        };
        ensure!(
            !super::definition::names_secret(name)
                || value.starts_with('-')
                || value.contains("${"),
            "`{name}` passes a secret as an argument, where other programs can read it. Most servers also take it as an environment variable. Write it as NAME=value before the command"
        );
        previous = if arg.starts_with('-') && !arg.contains('=') {
            arg
        } else {
            ""
        };
    }
    Ok(())
}

impl Draft {
    /// Whether it has values that belong in a private file.
    pub fn private(&self) -> bool {
        self.config.get("env").is_some() || self.config.get("cwd").is_some()
    }

    /// Leave out headers without a variable, and say so. The command line has
    /// no form to name one in.
    pub fn skip_headers(&mut self) {
        let blank = filled_headers(&mut self.config);
        if !blank.is_empty() {
            let one = blank.len() == 1;
            self.notes.push(format!(
                "{} {} left out, because {} could hold a key. To keep {}, put the key in an environment variable and write `${{NAME}}` in its place. Many servers also let you sign in from the harness instead.",
                quoted(&blank),
                if one { "is" } else { "are" },
                if one { "it" } else { "they" },
                if one { "it" } else { "them" },
            ));
        }
    }

    /// Leave out what was never filled in, and check the rest.
    pub fn finish(mut self) -> Result<Self> {
        ensure!(
            valid_name(&self.name),
            "Use letters, digits, hyphens and underscores in the name"
        );
        let map = self
            .config
            .as_object_mut()
            .context("Expected a server definition")?;
        if let Some(env) = map.get_mut("env").and_then(Value::as_object_mut) {
            env.retain(|_, value| value != "");
            if env.is_empty() {
                map.remove("env");
            }
        }
        filled_headers(&mut self.config);
        let unfilled = unfilled(&self.config);
        ensure!(
            unfilled.is_empty(),
            "Can't add {}. Replace {} with your own {}",
            self.name,
            quoted(&unfilled),
            if unfilled.len() == 1 {
                "value"
            } else {
                "values"
            }
        );
        check(&self.config)
            .and_then(|()| match self.private() {
                // Its harness entries only connect to the shared config.
                true => Ok(()),
                false => super::definition::deployable(&self.config),
            })
            .map_err(|e| anyhow::anyhow!("Can't add {}. {e}", self.name))?;
        Ok(self)
    }

    /// The part every harness and collection can see.
    pub fn definition(&self) -> Value {
        let mut config = self.config.clone();
        if let Some(map) = config.as_object_mut() {
            map.remove("env");
            map.remove("cwd");
        }
        config
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(text: &str) -> Draft {
        let mut found = read(text, Path::new("/home/me")).unwrap();
        assert_eq!(found.len(), 1, "{text}");
        found.pop().unwrap()
    }
    fn fails(text: &str) -> String {
        match read(text, Path::new("/home/me")) {
            Ok(found) => panic!("{text} gave {} servers", found.len()),
            Err(e) => format!("{e:#}"),
        }
    }

    #[test]
    fn reads_what_setup_pages_tell_people_to_paste() {
        let context7 = json!({"command":"npx","args":["-y","@upstash/context7-mcp@latest"]});
        for text in [
            r#"{"mcpServers":{"context7":{"command":"npx","args":["-y","@upstash/context7-mcp@latest"]}}}"#,
            // Half of a file, with a comment and a trailing comma.
            "\"context7\": {\n  // docs\n  \"command\": \"npx\",\n  \"args\": [\"-y\", \"@upstash/context7-mcp@latest\"],\n},",
            r#"{"servers":{"context7":{"type":"stdio","command":"npx","args":["-y","@upstash/context7-mcp@latest"]}},"inputs":[]}"#,
            r#"{"mcp":{"context7":{"type":"local","command":["npx","-y","@upstash/context7-mcp@latest"],"enabled":true}}}"#,
            r#"{"context_servers":{"context7":{"command":{"path":"npx","args":["-y","@upstash/context7-mcp@latest"]}}}}"#,
            "```toml\n[mcp_servers.context7]\ncommand = \"npx\"\nargs = [\"-y\", \"@upstash/context7-mcp@latest\"]\n```",
            "npx -y @upstash/context7-mcp@latest",
            "$ claude mcp add context7 --scope user -- npx -y @upstash/context7-mcp@latest",
            "claude mcp add context7 -- \\\n  npx -y @upstash/context7-mcp@latest",
            "codex mcp add context7 -- npx -y @upstash/context7-mcp@latest",
            "gemini mcp add -s user context7 npx -y @upstash/context7-mcp@latest",
            r#"claude mcp add-json context7 '{"command":"npx","args":["-y","@upstash/context7-mcp@latest"]}'"#,
            r#"code --add-mcp "{\"name\":\"context7\",\"command\":\"npx\",\"args\":[\"-y\",\"@upstash/context7-mcp@latest\"]}""#,
        ] {
            let draft = one(text);
            assert_eq!(
                (draft.name.as_str(), &draft.config),
                ("context7", &context7),
                "{text}"
            );
            assert!(draft.notes.is_empty(), "{text}: {:?}", draft.notes);
        }
        let sentry = json!({"type":"http","url":"https://mcp.sentry.dev/mcp"});
        for text in [
            "https://mcp.sentry.dev/mcp",
            "claude mcp add --transport http sentry https://mcp.sentry.dev/mcp",
            "codex mcp add sentry --url https://mcp.sentry.dev/mcp",
            r#"{"mcpServers":{"sentry":{"serverUrl":"https://mcp.sentry.dev/mcp"}}}"#,
        ] {
            let draft = one(text);
            assert_eq!(
                (draft.name.as_str(), &draft.config),
                ("sentry", &sentry),
                "{text}"
            );
        }
        assert_eq!(one("node ~/dev/weather/build/index.js").name, "weather");
        assert_eq!(
            one("node ~/dev/weather/build/index.js").config["args"][0],
            "/home/me/dev/weather/build/index.js"
        );
        assert_eq!(one("uvx mcp-server-fetch").name, "fetch");
        assert_eq!(
            one("docker run -i --rm -e TOKEN ghcr.io/github/github-mcp-server").name,
            "github"
        );
        let docker = one("docker run -i --rm -e TOKEN ghcr.io/github/github-mcp-server");
        assert_eq!(docker.config["env"], json!({"TOKEN": ""}));
        assert!(docker.finish().is_ok());
        assert_eq!(one("npx @playwright/mcp@latest").name, "playwright");
        assert_eq!(
            one("http://127.0.0.1:3845/mcp").config["url"],
            "http://127.0.0.1:3845/mcp"
        );
    }

    #[test]
    fn values_to_fill_in_are_empty_and_lost_settings_are_named() {
        for text in [
            r#"{"github":{"command":"gh-mcp","env":{"TOKEN":"<your token>","OTHER":"${input:other}","MODE":"read"}}}"#,
            "TOKEN=YOUR_TOKEN OTHER='$OTHER' MODE=read gh-mcp stdio",
            "claude mcp add -e TOKEN=xxx OTHER={env:OTHER} --env MODE=read github -- gh-mcp",
        ] {
            let draft = one(text);
            let env = json!({"TOKEN":"","OTHER":"","MODE":"read"});
            assert_eq!(draft.config["env"], env, "{text}");
            assert_eq!(
                draft.finish().unwrap().config["env"],
                json!({"MODE":"read"})
            );
        }
        let draft = one(
            r#"claude mcp add --transport http corridor https://app.corridor.dev/api/mcp --header "Authorization: Bearer abc""#,
        );
        let url = "https://app.corridor.dev/api/mcp";
        assert_eq!(
            draft.config,
            json!({"type":"http","url":url,"headers":{"Authorization":"Bearer ${}"}})
        );
        assert_eq!(
            draft.finish().unwrap().config,
            json!({"type":"http","url":url})
        );
        let kept = json!({"Authorization":"Bearer ${KEY}"});
        for text in [
            r#"{"a":{"url":"https://example.com/mcp","headers":{"Authorization":"Bearer ${KEY}"}}}"#,
            r#"{"a":{"url":"https://example.com/mcp","headers":{"Authorization":"Bearer ${env:KEY}"}}}"#,
            r#"{"a":{"url":"https://example.com/mcp","headers":{"Authorization":"Bearer {env:KEY}"}}}"#,
            "[mcp_servers.a]\nurl = 'https://example.com/mcp'\nbearer_token_env_var = 'KEY'",
            "claude mcp add --transport http a https://example.com/mcp --header 'Authorization: Bearer $KEY'",
        ] {
            let draft = one(text);
            assert!(draft.notes.is_empty(), "{text}: {:?}", draft.notes);
            assert_eq!(draft.finish().unwrap().config["headers"], kept, "{text}");
        }
        for value in [
            "Bearer <key>",
            "$ecret",
            "Bearer ${input:key}",
            "Bearer ${KEY:-abc}",
        ] {
            let draft = one(
                &json!({"url":"https://example.com/mcp","headers":{"X-Key":value}}).to_string(),
            );
            let blank = draft.config["headers"]["X-Key"].as_str().unwrap();
            assert!(matches!(blank, "${}" | "Bearer ${}"), "{value}");
        }
        let draft = one("npx -y @modelcontextprotocol/server-filesystem /path/to/files <other>");
        assert_eq!(
            draft.notes,
            ["Replace `/path/to/files` and `<other>` with your own values."]
        );
        assert!(draft.finish().is_err());
        let draft = one(r#"{"command":"docs","timeout":5,"alwaysAllow":["x"]}"#);
        assert!(draft.notes[0].starts_with("`alwaysAllow` and `timeout` are left out"));
    }

    #[test]
    fn refuses_what_cannot_be_kept_or_deployed() {
        for (text, reason) in [
            ("", "Paste a command"),
            ("hello", "isn't a command"),
            (r#"{"mcpServers":{"a":{"command":"npx""#, "isn't complete"),
            (r#"{"theme":"dark"}"#, "no MCP servers"),
            ("docs --api-key abc123", "`--api-key` passes a secret"),
            ("docs --token=abc123", "`--token` passes a secret"),
            ("docs --api-key YOUR_KEY", "`--api-key` passes a secret"),
            ("./server.py --port 1", "can't be found from every folder"),
            ("https://example.com/mcp?key=abc", "could hold a secret"),
            ("https://example.com/{team}/mcp", "part to fill in"),
            ("http://example.com/mcp", "HTTPS address"),
            ("http://localhost.example.com/mcp", "HTTPS address"),
            (
                "claude mcp add --transport sse old https://example.com/sse",
                "SSE",
            ),
            ("claude mcp add only-a-name", "no program or URL"),
            ("npx 'open", "open quote"),
        ] {
            let error = fails(text);
            assert!(error.contains(reason), "{text}: {error}");
        }
    }
}
