//! Add and remove hook entries in a harness's settings file. RigRune owns
//! the entries it wrote, not the file, so a harness may keep editing the
//! rest of it. Edits keep the file's comments, order and indentation.
use anyhow::{Context, Result, ensure};
use jsonc_parser::{
    CollectOptions,
    cst::{CstInputValue, CstNode, CstObject, CstRootNode},
    tokens::Token,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A value RigRune wrote into a settings file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// Object keys from the root to the object holding `key`.
    pub parent: Vec<String>,
    pub key: String,
    pub value: Value,
    /// Add `value` to the list at `key` rather than set `key` to it.
    pub append: bool,
}

pub(crate) fn input(value: &Value) -> CstInputValue {
    match value {
        Value::Null => CstInputValue::Null,
        Value::Bool(b) => CstInputValue::Bool(*b),
        Value::Number(n) => CstInputValue::Number(n.to_string()),
        Value::String(s) => CstInputValue::String(s.clone()),
        Value::Array(list) => CstInputValue::Array(list.iter().map(input).collect()),
        Value::Object(map) => {
            CstInputValue::Object(map.iter().map(|(k, v)| (k.clone(), input(v))).collect())
        }
    }
}

fn parse(text: &str) -> Result<CstRootNode> {
    crate::mcp::unique_json(text)?;
    crate::jsonc::root(text)
        .ok()
        .context("Invalid JSON or JSONC")
}

fn value_of(node: &CstNode) -> Option<Value> {
    crate::jsonc::value(&node.to_string()).ok().flatten()
}

fn object_at(root: &CstRootNode, path: &[String]) -> Option<CstObject> {
    let mut object = root.object_value()?;
    for key in path {
        object = object.object_value(key)?;
    }
    Some(object)
}

/// Add entries to a JSON or JSONC document. A new list holds all its
/// entries at once, which keeps the file's layout tidy.
pub fn insert(text: &str, entries: &[Entry]) -> Result<String> {
    let blank = text.trim().is_empty();
    let root = parse(if blank { "{}" } else { text })?;
    let mut lists: Vec<(&Entry, Vec<&Value>)> = Vec::new();
    for entry in entries {
        match lists.iter_mut().find(|(first, _)| {
            entry.append && first.append && first.parent == entry.parent && first.key == entry.key
        }) {
            Some((_, values)) => values.push(&entry.value),
            None => lists.push((entry, vec![&entry.value])),
        }
    }
    for (entry, values) in lists {
        let mut object = root.object_value().context("Expected a JSON object")?;
        for key in &entry.parent {
            object = object
                .object_value_or_create(key)
                .with_context(|| format!("Expected {key} to be an object"))?;
        }
        if entry.append
            && let Some(prop) = object.get(&entry.key)
        {
            let list = prop
                .array_value()
                .with_context(|| format!("Expected {} to be a list", entry.key))?;
            for value in values {
                list.append(input(value));
            }
        } else if entry.append {
            let list = values.into_iter().map(input).collect();
            object.append(&entry.key, CstInputValue::Array(list));
        } else {
            ensure!(
                object.get(&entry.key).is_none(),
                "{} already exists in this file",
                entry.key
            );
            object.append(&entry.key, input(&entry.value));
        }
    }
    let result = root.to_string();
    crate::mcp::unique_json(&result)?;
    Ok(result)
}

/// How 0.1.0-beta.2 and earlier wrote a value. They left backslashes as they
/// were, so the file says something else.
fn garbled(value: &Value) -> Option<Value> {
    Some(match value {
        Value::String(s) => {
            let text = format!("\"{}\"", s.replace('"', "\\\""));
            crate::jsonc::value(&text).ok()??
        }
        Value::Array(list) => list.iter().map(garbled).collect::<Option<_>>()?,
        Value::Object(map) => map
            .iter()
            .map(|(key, value)| Some((key.clone(), garbled(value)?)))
            .collect::<Option<_>>()
            .map(Value::Object)?,
        other => other.clone(),
    })
}

/// Whether a string has a line break or tab in it as it is. Those versions
/// wrote them that way, and harnesses can't read such a file.
fn unescaped(text: &str) -> bool {
    let collect = CollectOptions {
        tokens: true,
        ..Default::default()
    };
    let tokens = crate::jsonc::ast(text, &collect)
        .ok()
        .and_then(|p| p.tokens);
    tokens.into_iter().flatten().any(|t| {
        matches!(t.token, Token::String(_))
            && text[t.range.start..t.range.end].contains(char::is_control)
    })
}

/// Remove entries where they still are. Lists and objects that RigRune's
/// entries leave empty go too.
pub fn remove(text: &str, entries: &[Entry]) -> Result<String> {
    let root = parse(text)?;
    for entry in entries {
        let Some(object) = object_at(&root, &entry.parent) else {
            continue;
        };
        let Some(prop) = object.get(&entry.key) else {
            continue;
        };
        let wrong = garbled(&entry.value).filter(|value| *value != entry.value);
        let wrote = std::iter::once(&entry.value).chain(&wrong);
        if entry.append {
            let Some(list) = prop.array_value() else {
                continue;
            };
            for value in wrote {
                let mut nodes = list.elements().into_iter();
                if let Some(node) = nodes.find(|node| value_of(node).as_ref() == Some(value)) {
                    node.remove();
                }
            }
            if list.elements().is_empty() {
                prop.remove();
            }
        } else if let Some(value) = prop.value().and_then(|node| value_of(&node))
            && wrote.into_iter().any(|v| *v == value)
        {
            prop.remove();
        }
        for depth in (1..=entry.parent.len()).rev() {
            let (Some(object), Some(parent)) = (
                object_at(&root, &entry.parent[..depth]),
                object_at(&root, &entry.parent[..depth - 1]),
            ) else {
                break;
            };
            if !object.properties().is_empty() {
                break;
            }
            if let Some(prop) = parent.get(&entry.parent[depth - 1]) {
                prop.remove()
            }
        }
    }
    Ok(root.to_string())
}

/// Whether every entry is still in the document.
pub fn contains(text: &str, entries: &[Entry]) -> bool {
    let Ok(Some(doc)) = crate::jsonc::value(text) else {
        return false;
    };
    if unescaped(text) {
        return false;
    }
    entries.iter().all(|entry| {
        let mut object = &doc;
        for key in &entry.parent {
            object = &object[key];
        }
        if entry.append {
            object[&entry.key]
                .as_array()
                .is_some_and(|list| list.contains(&entry.value))
        } else {
            object.get(&entry.key) == Some(&entry.value)
        }
    })
}

/// Whether a document holds nothing, as a file RigRune created and then
/// emptied does.
pub fn empty(text: &str) -> bool {
    matches!(
        crate::jsonc::value(text),
        Ok(Some(Value::Object(map))) if map.is_empty()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn entry(event: &str, command: &str) -> Entry {
        Entry {
            parent: vec!["hooks".into()],
            key: event.into(),
            value: json!({"hooks":[{"type":"command","command":command}]}),
            append: true,
        }
    }

    #[test]
    fn entries_come_out_as_they_went_in() -> Result<()> {
        let original = "{\n    // Model and hooks\n    \"model\": \"opus\",\n    \"hooks\": {\n        \"Stop\": [\n            {\"hooks\": [{\"type\": \"command\", \"command\": \"mine.sh\"}]}\n        ]\n    }\n}\n";
        let entries = [entry("Stop", "ours.sh"), entry("PreToolUse", "ours.sh")];
        let written = insert(original, &entries)?;
        assert!(written.contains("// Model and hooks"));
        assert!(written.contains("\n        \"PreToolUse\": ["), "{written}");
        assert!(contains(&written, &entries));
        // The harness rewrites another setting. Removal still works.
        let edited = written.replace("\"opus\"", "\"sonnet\"");
        let restored = remove(&edited, &entries)?;
        assert_eq!(restored, original.replace("\"opus\"", "\"sonnet\""));
        assert!(!contains(&restored, &entries[..1]));
        Ok(())
    }

    #[test]
    fn commands_keep_backslashes_and_line_breaks() -> Result<()> {
        let command =
            "case \"$1\" in *\\!*) printf '{}\\n' ;; esac\n\tgrep -E '\\d+\\.ts' C:\\temp";
        let mut entries = [entry("Stop", command), entry("PreToolUse", command)];
        entries[1].key = "Bash(a\\b)".into();
        let written = insert("{\"hooks\": {\"Stop\": []}}", &entries)?;
        // As any JSON parser reads it, not only this one.
        let doc: Value = serde_json::from_str(&written)?;
        assert_eq!(doc["hooks"]["Stop"][0], entries[0].value);
        assert_eq!(doc["hooks"]["Bash(a\\b)"][0], entries[1].value);
        assert!(contains(&written, &entries));
        assert!(!contains(&remove(&written, &entries)?, &entries[..1]));
        Ok(())
    }

    #[test]
    fn entries_that_earlier_versions_wrote_wrong_are_replaced() -> Result<()> {
        // Those versions escaped quotes and nothing else.
        for command in [
            "printf '{}\\n' \"$1\"",
            "if true; then\n\techo \"done\"\nfi",
        ] {
            let wrote = command.replace('"', "\\\"");
            let text = format!(
                "{{\"hooks\": {{\"Stop\": [{{\"hooks\": [{{\"type\": \"command\", \"command\": \"{wrote}\"}}]}}]}}}}"
            );
            let entries = [entry("Stop", command)];
            assert!(!contains(&text, &entries), "{text}");
            assert!(empty(&remove(&text, &entries)?), "{text}");
        }
        Ok(())
    }

    #[test]
    fn appended_entries_keep_the_layout() -> Result<()> {
        let original = "{\n  \"hooks\": {\n    \"Stop\": [\n      {\"hooks\": []}\n    ]\n  }\n}\n";
        let entries = [
            entry("Stop", "a.sh"),
            entry("Stop", "b.sh"),
            entry("PreToolUse", "a.sh"),
            entry("PreToolUse", "b.sh"),
        ];
        let written = insert(original, &entries)?;
        assert!(!written.contains("\n    ,"), "{written}");
        assert!(!written.contains("\n      ,"), "{written}");
        assert_eq!(remove(&written, &entries)?, original);
        Ok(())
    }

    #[test]
    fn a_created_file_empties_and_named_entries_stay_unique() -> Result<()> {
        let entries = [entry("Stop", "ours.sh")];
        let written = insert("{}", &entries)?;
        assert!(empty(&remove(&written, &entries)?));
        let named = Entry {
            parent: vec![],
            key: "guard".into(),
            value: json!({"Stop":[{"type":"command","command":"x"}]}),
            append: false,
        };
        assert!(insert("{\"guard\": {}}", std::slice::from_ref(&named)).is_err());
        let text = insert("{\"other\": {}}", std::slice::from_ref(&named))?;
        let rest = remove(&text, &[named])?;
        assert_eq!(crate::jsonc::value(&rest)?, Some(json!({"other": {}})));
        Ok(())
    }
}
