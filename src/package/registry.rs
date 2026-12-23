//! Turn a package listed in the MCP Registry into a command to run.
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
