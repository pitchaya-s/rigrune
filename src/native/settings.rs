//! Small, lossless edits for known native string settings. Complex values
//! stay in the text editor. The result is a draft, never a write.
use crate::mcp::unique_json;
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

struct Field(&'static str, &'static str, &'static [&'static str]);

fn schema(path: &Path) -> &'static [Field] {
    if path.ends_with(".codex/config.toml") {
        &[
            Field("model", "Model", &[]),
            Field("model_provider", "Provider ID", &[]),
            Field(
                "approval_policy",
                "Approval policy",
                &["on-request", "never"],
            ),
            Field(
                "sandbox_mode",
                "Sandbox",
                &["read-only", "workspace-write", "danger-full-access"],
            ),
        ]
    } else if path.ends_with(".claude/settings.json")
        || path.ends_with(".claude/settings.local.json")
    {
        &[
            Field("model", "Model", &[]),
            Field(
                "permissions.defaultMode",
                "Default permission mode",
                &["default", "plan"],
            ),
        ]
    } else if path.ends_with("opencode.json") || path.ends_with("opencode.jsonc") {
        &[
            Field("model", "Provider / model", &[]),
            Field("default_agent", "Default agent", &[]),
        ]
    } else {
        &[]
    }
}

fn current(text: &str, key: &str, toml: bool) -> Result<Option<String>> {
    if toml {
        let table = toml::from_str::<toml::Table>(text)
            .ok()
            .context("Invalid TOML")?;
        return table
            .get(key)
            .map(|v| v.as_str().map(str::to_owned).context("Expected a string"))
            .transpose();
    }
    let root = unique_json(text)?;
    let mut value = &root;
    for part in key.split('.') {
        let Some(prop) = value.as_object().context("Expected object")?.get(part) else {
            return Ok(None);
        };
        value = &prop.value;
    }
    Ok(Some(
        value
            .as_string_lit()
            .context("Expected a string")?
            .value
            .to_string(),
    ))
}

pub fn fields(path: &Path, text: &str) -> Vec<Value> {
    schema(path)
        .iter()
        .filter_map(|Field(key, label, choices)| {
            let value = current(text, key, path.ends_with("config.toml")).ok()?;
            Some(json!({"key": key, "label":label, "choices":choices,"value":value}))
        })
        .collect()
}

fn patch_json(text: &str, key: &str, value: &str) -> Result<String> {
    let tree = unique_json(text)?;
    let mut obj = tree.as_object().context("Expected an object")?;
    let mut parts = key.split('.').peekable();
    let mut output = text.to_owned();
    while let Some(part) = parts.next() {
        if let Some(prop) = obj.get(part) {
            if parts.peek().is_some() {
                obj = prop.value.as_object().context("Expected an object")?;
                continue;
            }
            let span = prop
                .value
                .as_string_lit()
                .context("Expected a string")?
                .range;
            output.replace_range(span.start..span.end, &serde_json::to_string(value)?);
        } else {
            let mut addition = json!(value);
            for segment in parts.rev() {
                addition = json!({(segment):addition});
            }
            let separator = if obj.properties.is_empty() { "" } else { ", " };
            output.insert_str(
                obj.range.start + 1,
                &format!(r#""{part}": {addition}{separator}"#),
            );
        }
        break;
    }
    Ok(output)
}

pub fn draft(path: &Path, text: &str, changes: BTreeMap<String, String>) -> Result<String> {
    let is_toml = path.ends_with("config.toml");
    let mut result = text.to_owned();
    for (key, value) in changes {
        let Field(_, _, choices) = schema(path)
            .iter()
            .find(|field| field.0 == key)
            .context("Unsupported setting")?;
        ensure!(
            !value.is_empty()
                && value.len() <= 512
                && !value.contains(char::is_control)
                && value.trim() == value,
            "Invalid setting value"
        );
        ensure!(
            choices.is_empty() || choices.contains(&value.as_str()),
            "Unsupported option"
        );
        if is_toml {
            let mut doc = result
                .parse::<toml_edit::DocumentMut>()
                .ok()
                .context("Invalid TOML")?;
            let mut replacement = toml_edit::Value::from(value.as_str());
            if let Some(old) = doc.get(&key) {
                ensure!(old.is_str(), "Use the text editor for complex settings");
                *replacement.decor_mut() = old.as_value().unwrap().decor().clone();
            }
            doc[&key] = toml_edit::Item::Value(replacement);
            result = doc.to_string();
            if text.contains("\r\n") {
                result = result.replace("\r\n", "\n").replace('\n', "\r\n");
            }
        } else {
            result = patch_json(&result, &key, &value)?;
        }
        ensure!(
            current(&result, &key, is_toml)?.as_ref() == Some(&value),
            "Setting failed validation"
        );
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn change(path: &str, text: &str, key: &str, value: &str) -> Result<String> {
        draft(
            Path::new(path),
            text,
            BTreeMap::from([(key.into(), value.into())]),
        )
    }
    #[test]
    fn preserves_toml_comments_and_rejects_structured_replacement() -> Result<()> {
        let path = ".codex/config.toml";
        let text = "# model\nmodel = \"old\" # user\n[approval_policy.granular]\nrules = true\n";
        assert_eq!(
            change(path, text, "model", "new")?,
            text.replace("old", "new")
        );
        assert!(change(path, text, "approval_policy", "never").is_err());
        assert!(change(path, text, "sandbox_mode", "other").is_err());
        assert!(change(path, text, "api_key", "example").is_err());
        Ok(())
    }
    #[test]
    fn nested_settings_preserve_native_entries_and_comments() -> Result<()> {
        let path = ".claude/settings.json";
        let text = r#"{"permissions":{"deny":["Read(.env)"],"defaultMode":"plan"},"hooks":{}}"#;
        assert_eq!(
            change(path, text, "permissions.defaultMode", "default")?,
            text.replace("plan", "default")
        );
        let out = change(path, "{}", "permissions.defaultMode", "plan")?;
        assert_eq!(
            serde_json::from_str::<Value>(&out)?,
            json!({"permissions":{"defaultMode":"plan"}})
        );
        let text = "{\n // comment\n \"model\": \"old\",\n}";
        assert_eq!(
            change("opencode.jsonc", text, "model", "new")?,
            text.replace("old", "new")
        );
        assert!(
            change(
                "opencode.jsonc",
                r#"{"model":"a","model":"b"}"#,
                "model",
                "new"
            )
            .is_err()
        );
        Ok(())
    }
}
