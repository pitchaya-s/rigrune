//! Turn a server listed in the MCP Registry into a command to run, or an
//! address with the headers it needs.
use serde_json::{Map, Value, json};

/// How to run a registry server that has no address, and the variables it
/// asks for. Only package managers that need no install step are used.
pub(super) fn local(server: &Value) -> Option<Value> {
    let package = server["packages"].as_array()?.iter().find(|p| {
        p["transport"]["type"] == "stdio"
            && matches!(p["registryType"].as_str(), Some("npm" | "pypi" | "oci"))
    })?;
    // Anyone can publish here. Never let a name pass for an option.
    let id = package["identifier"].as_str().filter(|id| {
        !id.starts_with('-')
            && !id.is_empty()
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"@/._-:+[]".contains(&b))
    })?;
    let version = package["version"].as_str().filter(|v| !v.is_empty());
    let list = |key: &str| package[key].as_array().into_iter().flatten();
    let mut env = Map::new();
    let mut variables = vec![];
    let mut variable = |name: &str, input: &Value, secret: bool| {
        // A value with `{parts}` to fill in is up to the reader.
        let value = ["value", "default"]
            .iter()
            .find_map(|key| input[*key].as_str())
            .filter(|value| !value.contains('{'));
        env.insert(name.to_owned(), json!(value.unwrap_or_default()));
        variables.push(json!({
            "name": name,
            "description": input["description"],
            "required": input["isRequired"] == true,
            "secret": secret,
        }));
    };
    for input in list("environmentVariables") {
        if let Some(name) = input["name"].as_str() {
            variable(name, input, input["isSecret"] == true);
        }
    }
    let mut runtime = vec![];
    for input in list("runtimeArguments") {
        // Docker images often take their variables as `-e NAME={value}`.
        if matches!(input["name"].as_str(), Some("-e" | "--env"))
            && let Some((name, value)) = input["value"].as_str().and_then(|v| v.split_once('='))
        {
            let secret = input["variables"]
                .as_object()
                .is_some_and(|parts| parts.values().any(|part| part["isSecret"] == true));
            let mut input = input.clone();
            input["value"] = json!(value);
            variable(name, &input, secret);
        } else {
            runtime.extend(argument(input));
        }
    }
    let versioned = |separator: &str| match version {
        Some(version) if !id.trim_start_matches('@').contains(['@', ':']) => {
            format!("{id}{separator}{version}")
        }
        _ => id.to_owned(),
    };
    let (command, mut args) = match package["registryType"].as_str()? {
        "npm" => {
            runtime.retain(|arg| arg != "-y" && arg != "--yes");
            runtime.insert(0, "-y".into());
            runtime.push(versioned("@"));
            ("npx", runtime)
        }
        "pypi" => {
            if !runtime.iter().any(|arg| arg == "--from") {
                runtime.push(versioned("@"));
            }
            ("uvx", runtime)
        }
        _ => {
            runtime.retain(|arg| !matches!(arg.as_str(), "run" | "-i" | "--rm"));
            let mut args = vec!["run".to_owned(), "-i".into(), "--rm".into()];
            for name in env.keys() {
                args.extend(["-e".into(), name.clone()]);
            }
            args.extend(runtime);
            args.push(versioned(":"));
            ("docker", args)
        }
    };
    args.extend(list("packageArguments").flat_map(argument));
    let mut config = json!({"command": command, "args": args});
    if !env.is_empty() {
        config["env"] = Value::Object(env);
    }
    Some(json!({"config": config, "variables": variables}))
}

/// The headers a remote server can't do without. Each refers to an
/// environment variable, with a name to start from.
pub(super) fn remote(name: &str, url: &str, remote: &Value) -> Option<Value> {
    let inputs = remote["headers"].as_array()?;
    if !inputs.iter().any(|input| input["isRequired"] == true) {
        return None;
    }
    let mut parts = name.rsplit('/');
    let short = parts.next().filter(|part| *part != "mcp");
    let short = capitals(short.or_else(|| parts.next())?);
    let (mut headers, mut variables) = (Map::new(), vec![]);
    for input in inputs {
        let Some(header) = input["name"].as_str() else {
            continue;
        };
        let bearer = header.eq_ignore_ascii_case("authorization");
        // `Bearer {api_key}` names the part to fill in.
        let part = input["value"]
            .as_str()
            .and_then(|value| value.split_once('{')?.1.split_once('}'))
            .map(|(part, _)| capitals(part));
        let part = part.unwrap_or_else(|| if bearer { "TOKEN" } else { "API_KEY" }.into());
        let variable = match input["isRequired"] == true {
            true if part.starts_with(&short) => part,
            true => format!("{short}_{part}"),
            false => String::new(),
        };
        let scheme = if bearer { "Bearer " } else { "" };
        headers.insert(header.into(), json!(format!("{scheme}${{{variable}}}")));
        variables.push(json!({
            "name": header,
            "description": input["description"],
            "required": input["isRequired"] == true,
            "secret": input["isSecret"] == true,
        }));
    }
    Some(json!({
        "config": {"type": "http", "url": url, "headers": headers},
        "variables": variables,
    }))
}

/// A server from Docker's catalog. Servers in containers get the variables
/// they read, and the ones that need a folder from this machine are left out.
pub(super) fn docker(key: &str, item: &Value) -> Option<Value> {
    let owner = item["metadata"]["owner"].as_str().unwrap_or("docker");
    let name = format!("{owner}/{key}");
    let secrets = || item["secrets"].as_array().into_iter().flatten();
    if !crate::deploy::valid_name(owner) || !crate::deploy::valid_name(key) {
        return None;
    }
    if item["type"] == "remote" {
        let remote = &item["remote"];
        let url = remote["url"]
            .as_str()
            .filter(|url| url.starts_with("https://") && !url.contains(['{', '$']))?;
        if remote["transport_type"] != "streamable-http" {
            return None;
        }
        let mut entry = json!({"name": name, "url": url});
        if let Some(headers) = remote["headers"].as_object().filter(|h| !h.is_empty()) {
            let about = |value: &Value| {
                let value = value.as_str().unwrap_or_default();
                secrets().find(|secret| {
                    secret["env"]
                        .as_str()
                        .is_some_and(|env| value.contains(&format!("${{{env}}}")))
                })
            };
            let variables = headers.iter().map(|(header, value)| {
                json!({
                    "name": header,
                    "description": about(value).map(|secret| &secret["description"]),
                    "required": true,
                    "secret": true,
                })
            });
            entry["setup"] = json!({
                "variables": variables.collect::<Vec<_>>(),
                "config": {"type": "http", "url": url, "headers": headers},
            });
        }
        return Some(entry);
    }
    let image = item["image"]
        .as_str()
        .filter(|image| item["type"] == "server" && !image.starts_with('-'))?;
    let args = item["command"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    // Docker's own gateway fills these in from what someone chose there.
    let filled = |value: &Value| value.as_str().is_none_or(|text| text.contains(['{', '$']));
    let mounts = item["volumes"].as_array().is_some_and(|v| !v.is_empty());
    if mounts || args.iter().any(filled) || item.get("user").is_some() {
        return None;
    }
    let mut env = Map::new();
    let mut variables = vec![];
    let mut fixed = vec![];
    let only = secrets().count() == 1;
    for secret in secrets() {
        let variable = secret["env"].as_str()?;
        env.insert(variable.into(), json!(""));
        variables.push(json!({
            "name": variable,
            "description": secret["description"],
            "required": only,
            "secret": true,
        }));
    }
    for input in item["env"].as_array().into_iter().flatten() {
        let variable = input["name"].as_str()?;
        // `{{server.url}}` names a setting that `config` describes.
        let setting = input["value"]
            .as_str()
            .and_then(|value| value.split_once("{{")?.1.split_once("}}"))
            .map(|(setting, _)| setting.rsplit('.').next().unwrap_or(setting));
        let Some(setting) = setting else {
            let value = input["value"].as_str().map(str::to_owned);
            let value = value.unwrap_or_else(|| input["value"].to_string());
            fixed.push(format!("{variable}={value}"));
            continue;
        };
        let mut groups = item["config"].as_array().into_iter().flatten();
        let config = groups
            .find(|group| group["properties"].get(setting).is_some())
            .unwrap_or(&Value::Null);
        let required = config["required"].as_array().into_iter().flatten();
        env.insert(variable.into(), json!(""));
        variables.push(json!({
            "name": variable,
            "description": config["properties"][setting]["description"],
            "required": required.into_iter().any(|name| name == setting),
            "secret": false,
        }));
    }
    let mut command = vec!["run", "-i", "--rm"];
    if item["disableNetwork"] == true {
        command.extend(["--network", "none"]);
    }
    for name in env.keys().chain(&fixed) {
        command.extend(["-e", name]);
    }
    command.push(image);
    command.extend(args.iter().filter_map(Value::as_str));
    let mut config = json!({"command": "docker", "args": command});
    if !env.is_empty() {
        config["env"] = Value::Object(env);
    }
    Some(json!({"name": name, "setup": {"config": config, "variables": variables}}))
}

/// A server that a Claude Code plugin comes with. One that runs a file from
/// the plugin's folder is listed without a way to add it.
pub(super) fn bundled(name: &str, config: &Value) -> Value {
    let mut entry = json!({"name": name});
    let text = config.to_string();
    if text.contains("CLAUDE_PLUGIN") {
        entry["description"] = json!("Runs a file from the plugin, so it only works as a plugin");
        return entry;
    }
    if text.contains("${user_config") {
        entry["description"] = json!("Asks for settings when Claude Code installs the plugin");
        return entry;
    }
    let url = config["url"].as_str();
    let words = config["args"].as_array().into_iter().flatten();
    let words = std::iter::once(&config["command"]).chain(words);
    let line = words
        .filter_map(Value::as_str)
        .collect::<Vec<_>>()
        .join(" ");
    entry["description"] = json!(url.map(str::to_owned).unwrap_or(line));
    if url.is_some() && matches!(config["type"].as_str(), Some("sse" | "ws")) {
        return entry;
    }
    let headers = config["headers"].as_object().is_some_and(|h| !h.is_empty());
    if let Some(url) = url {
        entry["url"] = json!(url);
    }
    if headers || config["command"].is_string() {
        entry["setup"] = json!({"config": config, "variables": []});
    }
    entry
}

/// A name as environment variables write it.
fn capitals(name: &str) -> String {
    name.trim_start_matches(|c: char| !c.is_ascii_alphabetic())
        .chars()
        .map(|c| match c {
            c if c.is_ascii_alphanumeric() => c.to_ascii_uppercase(),
            _ => '_',
        })
        .collect()
}

/// The words one registry argument adds. A required one without a value
/// becomes `<name>`, to be filled in. An optional one is left out.
fn argument(input: &Value) -> Vec<String> {
    let name = input["name"].as_str().filter(|_| input["type"] == "named");
    let required = input["isRequired"] == true;
    let value = input["value"]
        .as_str()
        .or_else(|| input["default"].as_str().filter(|_| required))
        .map(|value| value.replace('{', "<").replace('}', ">"));
    let value = match value {
        Some(value) => Some(value),
        None if !required => return vec![],
        None if name.is_some() && input["format"] == "boolean" => None,
        None => {
            let hint = ["placeholder", "valueHint", "name"]
                .iter()
                .find_map(|key| input[*key].as_str())
                .unwrap_or("value");
            Some(format!("<{}>", hint.trim_start_matches('-')))
        }
    };
    name.map(str::to_owned).into_iter().chain(value).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(package: Value) -> Value {
        local(&json!({"packages": [package]})).unwrap()["config"].take()
    }

    #[test]
    fn required_headers_refer_to_variables() {
        let headers = |list: Value| {
            remote(
                "com.acme/notes-app",
                "https://acme.example/mcp",
                &json!({"headers": list}),
            )
            .map(|mut setup| setup["config"]["headers"].take())
        };
        assert_eq!(headers(json!([{"name": "X-Key"}])), None);
        assert_eq!(
            headers(json!([
                {"name": "Authorization", "isRequired": true},
                {"name": "X-Org", "isRequired": true, "value": "{org-id}"},
                {"name": "X-Region"},
            ])),
            Some(json!({
                "Authorization": "Bearer ${NOTES_APP_TOKEN}",
                "X-Org": "${NOTES_APP_ORG_ID}",
                "X-Region": "${}",
            }))
        );
    }

    #[test]
    fn docker_servers_take_only_what_they_ask_for() {
        let server = |extra: Value| {
            let mut item = json!({"type": "server", "image": "mcp/notes@sha256:ab",
                "metadata": {"owner": "acme"}});
            item.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            docker("notes", &item)
        };
        let entry = server(json!({
            "secrets": [{"name": "notes.key", "env": "NOTES_KEY"}],
            "env": [
                {"name": "NOTES_URL", "value": "https://{{notes.url}}/"},
                {"name": "MODE", "value": "stdio"},
            ],
            "config": [{"properties": {"url": {"type": "string"}}, "required": ["url"]}],
            "command": ["--stdio"],
        }))
        .unwrap();
        assert_eq!(entry["name"], "acme/notes");
        assert_eq!(
            entry["setup"]["config"],
            json!({
                "command": "docker",
                "args": ["run", "-i", "--rm", "-e", "NOTES_KEY", "-e", "NOTES_URL",
                    "-e", "MODE=stdio", "mcp/notes@sha256:ab", "--stdio"],
                "env": {"NOTES_KEY": "", "NOTES_URL": ""},
            })
        );
        assert_eq!(entry["setup"]["variables"][1]["required"], true);
        // These need Docker's own gateway, or a folder from this machine.
        assert_eq!(server(json!({"command": ["$NOTES_KEY"]})), None);
        assert_eq!(server(json!({"volumes": ["{{notes.path}}:/data"]})), None);
        assert_eq!(server(json!({"image": "--privileged"})), None);
    }

    #[test]
    fn registry_packages_become_commands() {
        let stdio = json!({"type": "stdio"});
        assert_eq!(
            config(json!({
                "registryType": "npm", "identifier": "@acme/notes", "version": "1.2.0",
                "transport": stdio,
                "runtimeArguments": [{"type": "positional", "value": "-y"}],
                "packageArguments": [
                    {"type": "positional", "value": "mcp"},
                    {"type": "named", "name": "--root", "isRequired": true, "placeholder": "folder"},
                    {"type": "named", "name": "--color"},
                ],
                "environmentVariables": [
                    {"name": "NOTES_KEY", "isRequired": true, "isSecret": true},
                    {"name": "NOTES_REGION", "default": "eu"},
                ],
            })),
            json!({
                "command": "npx",
                "args": ["-y", "@acme/notes@1.2.0", "mcp", "--root", "<folder>"],
                "env": {"NOTES_KEY": "", "NOTES_REGION": "eu"},
            })
        );
        assert_eq!(
            config(
                json!({"registryType": "pypi", "identifier": "notes-mcp", "version": "2.0", "transport": stdio})
            ),
            json!({"command": "uvx", "args": ["notes-mcp@2.0"]})
        );
        assert_eq!(
            config(json!({
                "registryType": "oci", "identifier": "ghcr.io/acme/notes:1.0", "transport": stdio,
                "runtimeArguments": [{
                    "type": "named", "name": "-e", "value": "NOTES_KEY={key}", "isRequired": true,
                    "variables": {"key": {"isSecret": true}},
                }],
            })),
            json!({
                "command": "docker",
                "args": ["run", "-i", "--rm", "-e", "NOTES_KEY", "ghcr.io/acme/notes:1.0"],
                "env": {"NOTES_KEY": ""},
            })
        );
        for id in ["--registry=https://evil.example", "", "a b", "é"] {
            let package = json!({"registryType": "npm", "identifier": id, "transport": stdio});
            assert!(local(&json!({"packages": [package]})).is_none(), "{id}");
        }
    }
}
