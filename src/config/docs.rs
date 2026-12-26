//! The files a harness keeps its settings in, read as one set of values and
//! edited in place. Comments, layout and every other key stay as they are.
use super::table::{Key, Put};
use crate::{inventory::read_settings, permissions::kiro};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Clone, PartialEq)]
pub(super) struct File {
    pub path: PathBuf,
    /// None while there is no file.
    pub text: Option<String>,
    values: Value,
}

/// Files with the same settings. A later one goes over the ones before it.
#[derive(Clone)]
pub(super) struct Doc {
    pub files: Vec<File>,
    /// The one to make when there is none.
    new: usize,
}

#[derive(Clone)]
pub(super) struct Docs(pub Vec<Doc>);

/// What Kiro's rules take away as a whole. Its file has no such name.
pub(super) const DENIED: &str = "denied";

fn parse(path: &std::path::Path, text: &str) -> Result<Value> {
    let read = || match path.extension().and_then(|e| e.to_str()) {
        Some("toml") => Ok(serde_json::to_value(crate::mcp::toml_table(text)?)?),
        Some("yaml") if text.trim().is_empty() => Ok(json!({})),
        Some("yaml") => {
            let doc = serde_saphyr::from_str::<Value>(text).ok();
            let mut doc = doc.context("Invalid YAML")?;
            if doc.is_null() {
                doc = json!({});
            }
            // Rules are a list of objects. As a list of words they can be
            // told apart and edited like the policies.
            let denied = kiro::denied(&doc);
            if !denied.is_empty() {
                doc[DENIED] = json!(denied);
            }
            Ok(doc)
        }
        _ if crate::mcp::blank_json(text) => Ok(json!({})),
        _ => {
            crate::mcp::unique_json(text)?;
            crate::jsonc::value(text)
                .ok()
                .flatten()
                .context("Invalid JSON")
        }
    };
    let values = read().with_context(|| path.display().to_string())?;
    ensure!(
        values.is_object(),
        "{}: Expected settings by name",
        path.display()
    );
    Ok(values)
}

impl File {
    pub(super) fn read(path: PathBuf) -> Result<Self> {
        let text = match path.try_exists() {
            Ok(false) if !path.is_symlink() => None,
            _ => Some(read_settings(&path).with_context(|| path.display().to_string())?),
        };
        let values = parse(&path, text.as_deref().unwrap_or_default())?;
        Ok(Self { path, text, values })
    }
    fn replace(&mut self, text: String) -> Result<()> {
        self.values = parse(&self.path, &text)?;
        self.text = Some(text);
        Ok(())
    }
    fn body(&self) -> &str {
        self.text.as_deref().unwrap_or_default()
    }
    fn is(&self, extension: &str) -> bool {
        self.path.extension().is_some_and(|e| e == extension)
    }
    fn set(&mut self, path: &[String], value: &Value) -> Result<()> {
        let text = if self.is("toml") {
            set_toml(self.body(), path, value)?
        } else if self.is("yaml") {
            self.listed(path, entries(Some(value)))?
        } else {
            set_json(self.body(), path, value)?
        };
        self.replace(text)?;
        ensure!(
            at(&self.values, path) == Some(value),
            "{} has a layout RigRune can't edit",
            self.path.display()
        );
        Ok(())
    }
    fn remove(&mut self, path: &[String]) -> Result<()> {
        if at(&self.values, path).is_none() {
            return Ok(());
        }
        let text = if self.is("toml") {
            remove_toml(self.body(), path)?
        } else if self.is("yaml") {
            self.listed(path, vec![])?
        } else {
            remove_json(self.body(), path)?
        };
        self.replace(text)?;
        if self.is("yaml") && self.body().trim() == NO_RULES {
            self.text = None;
        }
        Ok(())
    }
    /// The text of Kiro's file with these words in one of its lists.
    fn listed(&self, path: &[String], words: Vec<Value>) -> Result<String> {
        let words = words.iter().filter_map(Value::as_str);
        let words = words.collect::<Vec<_>>();
        if path != [DENIED] {
            return set_list(self.body(), path, &words);
        }
        let now = kiro::denied(&self.values);
        let mut text = self.body().to_owned();
        for word in now.iter().filter(|word| !words.contains(&word.as_str())) {
            text = kiro::deny(&text, word, false)?;
        }
        for word in words {
            if !now.iter().any(|other| other == word) {
                text = kiro::deny(&text, word, true)?;
            }
        }
        Ok(text)
    }
}

fn at<'a>(mut value: &'a Value, path: &[String]) -> Option<&'a Value> {
    for key in path {
        value = value.as_object()?.get(key)?;
    }
    Some(value)
}

impl Doc {
    pub(super) fn read(paths: Vec<PathBuf>, new: usize) -> Result<Self> {
        let files = paths.into_iter().map(File::read).collect::<Result<_>>()?;
        Ok(Self { files, new })
    }
    pub(super) fn get(&self, path: &[String]) -> Option<&Value> {
        let mut files = self.files.iter().rev();
        files.find_map(|file| at(&file.values, path))
    }
    /// Where a value goes: the last file that has it, or else the last one
    /// there is.
    fn target(&mut self, path: &[String]) -> &mut File {
        let has = |file: &File| at(&file.values, path).is_some();
        let found = self.files.iter().rposition(has);
        let there = || self.files.iter().rposition(|file| file.text.is_some());
        let index = found.or_else(there).unwrap_or(self.new);
        &mut self.files[index]
    }
    fn set(&mut self, path: &[String], value: &Value) -> Result<()> {
        self.target(path).set(path, value)
    }
    fn remove(&mut self, path: &[String]) -> Result<()> {
        self.files.iter_mut().try_for_each(|file| file.remove(path))
    }
}

fn entries(value: Option<&Value>) -> Vec<Value> {
    value.and_then(Value::as_array).cloned().unwrap_or_default()
}

/// The two places of a tool's permission in OpenCode and Kilo Code: a word
/// for the whole tool, or its `*` pattern.
fn star(path: &[String]) -> Vec<String> {
    let mut path = path.to_vec();
    path.push("*".into());
    path
}

impl Docs {
    pub(super) fn get(&self, slot: usize, path: &str) -> Option<&Value> {
        self.0.get(slot)?.get(&split(path))
    }

    /// What a tool may do: its own word, its `*` pattern, or the one for
    /// every tool.
    fn effect(&self, key: &Key) -> Option<&str> {
        let doc = &self.0[key.slot];
        let whole = &key.path[..key.path.len() - 1];
        let mut places = [
            key.path.clone(),
            star(&key.path),
            star(whole),
            whole.to_vec(),
        ]
        .into_iter();
        places.find_map(|path| doc.get(&path)?.as_str())
    }

    /// Whether the harness has it this way.
    pub(super) fn meets(&self, key: &Key) -> bool {
        let now = self.0[key.slot].get(&key.path);
        match &key.put {
            Put::Any(values) => values.contains(now.unwrap_or(&Value::Null)),
            Put::But(not, _) => now.is_some_and(|now| now != not),
            Put::Not(value) => now != Some(value),
            Put::Gone => now.is_none(),
            Put::Has(entry) => entries(now).contains(&json!(entry)),
            Put::Lacks(entry) => !entries(now).contains(&json!(entry)),
            Put::Tool(effect) => self.effect(key) == Some(effect),
            Put::Untool => self.0[key.slot]
                .get(&key.path)
                .is_none_or(|now| now.is_object() && now.get("*").is_none()),
        }
    }

    pub(super) fn apply(&mut self, key: &Key) -> Result<()> {
        if self.meets(key) {
            return Ok(());
        }
        let doc = &mut self.0[key.slot];
        let now = doc.get(&key.path);
        match &key.put {
            Put::Any(values) => {
                let first = values.first().context("No value")?.clone();
                doc.set(&key.path, &first)
            }
            Put::But(_, value) => doc.set(&key.path, &value.clone()),
            Put::Not(_) | Put::Gone => doc.remove(&key.path),
            Put::Has(entry) => {
                let mut list = entries(now);
                ensure!(
                    now.is_none_or(Value::is_array),
                    "Expected {} to be a list",
                    key.path.join(".")
                );
                list.push(json!(entry));
                doc.set(&key.path, &json!(list))
            }
            Put::Lacks(entry) => {
                let mut list = entries(now);
                list.retain(|other| other != entry);
                match list.is_empty() {
                    true => doc.remove(&key.path),
                    false => doc.set(&key.path, &json!(list)),
                }
            }
            Put::Tool(effect) => {
                let whole = &key.path[..key.path.len() - 1];
                // One word for every tool becomes the first of its rules.
                if let Some(word) = doc.get(whole).filter(|now| now.is_string()).cloned() {
                    doc.set(whole, &json!({"*": word}))?;
                }
                match doc.get(&key.path).is_some_and(Value::is_object) {
                    true => doc.set(&star(&key.path), &json!(effect)),
                    false => doc.set(&key.path, &json!(effect)),
                }
            }
            Put::Untool => match now.is_some_and(Value::is_object) {
                true => doc.remove(&star(&key.path)),
                false => doc.remove(&key.path),
            },
        }
    }
}

pub(super) fn split(path: &str) -> Vec<String> {
    path.split('/').map(str::to_owned).collect()
}

fn set_json(text: &str, path: &[String], value: &Value) -> Result<String> {
    let blank = crate::mcp::blank_json(text);
    let root = crate::jsonc::root(if blank { "{}\n" } else { text });
    let root = root.ok().context("Invalid JSON")?;
    let mut object = root.object_value().context("Expected an object")?;
    let (last, parents) = path.split_last().context("Missing name")?;
    for key in parents {
        let next = object.object_value_or_create(key);
        object = next.with_context(|| format!("Expected {key} to be an object"))?;
    }
    let value = crate::hooks::input(value);
    match object.get(last) {
        Some(prop) => prop.set_value(value),
        // The last matching pattern decides, so the widest one comes first.
        None if last == "*" => _ = object.insert(0, last, value),
        None => _ = object.append(last, value),
    }
    Ok(root.to_string())
}

fn remove_json(text: &str, path: &[String]) -> Result<String> {
    let root = crate::jsonc::root(text).ok().context("Invalid JSON")?;
    // An object that held nothing else goes too.
    for depth in (1..=path.len()).rev() {
        let mut object = root.object_value().context("Expected an object")?;
        let mut found = true;
        for key in &path[..depth - 1] {
            match object.object_value(key) {
                Some(next) => object = next,
                None => found = false,
            }
        }
        let Some(prop) = object.get(&path[depth - 1]).filter(|_| found) else {
            break;
        };
        let empty = |prop: &jsonc_parser::cst::CstObjectProp| {
            let object = prop.object_value();
            object.is_some_and(|object| object.properties().is_empty())
        };
        if depth < path.len() && !empty(&prop) {
            break;
        }
        prop.remove();
    }
    Ok(root.to_string())
}

fn toml_value(value: &Value) -> Result<toml_edit::Value> {
    Ok(match value {
        Value::Bool(b) => (*b).into(),
        Value::Number(n) => n.as_i64().context("Expected a whole number")?.into(),
        Value::String(s) => s.as_str().into(),
        _ => anyhow::bail!("Expected a single value"),
    })
}

/// Write a document back with the line ends it had.
fn ends(doc: &toml_edit::DocumentMut, text: &str) -> String {
    let next = doc.to_string();
    match text.contains("\r\n") {
        true => next.replace("\r\n", "\n").replace('\n', "\r\n"),
        false => next,
    }
}

pub(super) fn set_toml(text: &str, path: &[String], value: &Value) -> Result<String> {
    let doc = text.parse::<toml_edit::DocumentMut>();
    let mut doc = doc.ok().context("Invalid TOML")?;
    let (last, parents) = path.split_last().context("Missing name")?;
    let mut table: &mut dyn toml_edit::TableLike = doc.as_table_mut();
    for (depth, key) in parents.iter().enumerate() {
        let new = || {
            let mut table = toml_edit::Table::new();
            // Only the innermost one needs a heading.
            table.set_implicit(depth + 1 < parents.len());
            toml_edit::Item::Table(table)
        };
        let next = table.entry(key).or_insert_with(new).as_table_like_mut();
        table = next.with_context(|| format!("Expected {key} to be a table"))?;
    }
    let mut value = toml_value(value)?;
    match table.get_mut(last) {
        Some(old) => {
            if let Some(old) = old.as_value() {
                *value.decor_mut() = old.decor().clone();
            }
            *old = toml_edit::Item::Value(value);
        }
        None => _ = table.insert(last, toml_edit::Item::Value(value)),
    }
    Ok(ends(&doc, text))
}

pub(super) fn remove_toml(text: &str, path: &[String]) -> Result<String> {
    let doc = text.parse::<toml_edit::DocumentMut>();
    let mut doc = doc.ok().context("Invalid TOML")?;
    for depth in (1..=path.len()).rev() {
        let mut table: &mut dyn toml_edit::TableLike = doc.as_table_mut();
        for key in &path[..depth - 1] {
            let next = table.get_mut(key).and_then(|item| item.as_table_like_mut());
            table = next.context("Expected a table")?;
        }
        let key = &path[depth - 1];
        let inner = table.get(key).and_then(|item| item.as_table_like());
        if depth < path.len() && inner.is_none_or(|inner| !inner.is_empty()) {
            break;
        }
        table.remove(key);
    }
    Ok(ends(&doc, text))
}

/// Kiro denies every tool call while its file has no list of rules.
const NO_RULES: &str = "rules: []";

/// Write a list of words at the top level of Kiro's file, one on each line.
fn set_list(text: &str, path: &[String], words: &[&str]) -> Result<String> {
    let [name] = path else {
        anyhow::bail!("Expected one name")
    };
    let lines = text.split_inclusive('\n').collect::<Vec<_>>();
    let head = lines
        .iter()
        .position(|line| line.starts_with(&format!("{name}:")));
    let before = &lines[..head.unwrap_or(lines.len())];
    // Its items are indented or start with a dash.
    let inside = |line: &&&str| line.starts_with([' ', '-', '\t']);
    let rest = head.map_or(&[][..], |head| &lines[head + 1..]);
    let rest = &rest[rest.iter().take_while(inside).count()..];
    let mut next = before.concat();
    if !words.is_empty() {
        if !next.is_empty() && !next.ends_with('\n') {
            next.push('\n');
        }
        next += &format!("{name}:\n");
        for word in words {
            next += &format!("  - {word}\n");
        }
    }
    next.extend(rest.iter().copied());
    if !next.lines().any(|line| line.starts_with("rules:")) {
        if !next.is_empty() && !next.ends_with('\n') {
            next.push('\n');
        }
        next += &format!("{NO_RULES}\n");
    }
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_keep_everything_else() -> Result<()> {
        let path = |text: &str| split(text);
        let toml = "# Mine\nmodel = \"a\" # why\n\n[tui]\n# Quiet\nnotifications = false\n\n[projects.\"/x\"]\ntrust_level = \"trusted\"\n";
        let next = set_toml(toml, &path("model"), &json!("b"))?;
        let next = set_toml(&next, &path("tui/animations"), &json!(false))?;
        let next = set_toml(&next, &path("sandbox_mode"), &json!("read-only"))?;
        let next = set_toml(&next, &path("features/memories"), &json!(true))?;
        assert_eq!(
            next,
            "# Mine\nmodel = \"b\" # why\nsandbox_mode = \"read-only\"\n\n[tui]\n# Quiet\nnotifications = false\nanimations = false\n\n[projects.\"/x\"]\ntrust_level = \"trusted\"\n\n[features]\nmemories = true\n"
        );
        let back = ["sandbox_mode", "tui/animations", "features/memories"];
        let back = back
            .iter()
            .try_fold(next, |text, key| remove_toml(&text, &path(key)))?;
        assert_eq!(back.trim_end(), toml.replace("\"a\"", "\"b\"").trim_end());

        let text =
            "{\n  // Mine\n  \"model\": \"a\", // why\n  \"env\": {\n    \"A\": \"1\"\n  }\n}\n";
        let next = set_json(text, &path("env/B"), &json!("1"))?;
        let next = set_json(&next, &path("sandbox/enabled"), &json!(true))?;
        assert!(next.contains("// Mine") && next.contains("\"A\": \"1\",\n    \"B\": \"1\""));
        let back = remove_json(&next, &path("sandbox/enabled"))?;
        assert_eq!(remove_json(&back, &path("env/B"))?, text);
        assert_eq!(
            set_json("", &path("a"), &json!(1))?.trim(),
            "{\n  \"a\": 1\n}"
        );

        let yaml = "# Mine\nrules:\n  - capability: shell\n    effect: ask\n";
        let next = set_list(yaml, &path("policies"), &["edit-workspace"])?;
        assert_eq!(next, format!("{yaml}policies:\n  - edit-workspace\n"));
        assert_eq!(set_list(&next, &path("policies"), &[])?, yaml);
        let new = set_list("", &path("policies"), &["allow-all"])?;
        assert_eq!(new, "policies:\n  - allow-all\nrules: []\n");
        let next = kiro::deny(&new, "web_search", true)?;
        assert_eq!(
            next,
            "policies:\n  - allow-all\nrules:\n  - capability: web_search\n    effect: deny\n"
        );
        assert_eq!(kiro::deny(&next, "web_search", false)?, new);
        Ok(())
    }

    #[test]
    fn a_tool_with_rules_of_its_own_keeps_them() -> Result<()> {
        let file = |text: &str| -> Result<Docs> {
            let path = PathBuf::from("opencode.json");
            let values = parse(&path, text)?;
            Ok(Docs(vec![Doc {
                files: vec![File {
                    path,
                    text: Some(text.into()),
                    values,
                }],
                new: 0,
            }]))
        };
        let key = Key {
            slot: 0,
            path: split("permission/bash"),
            put: Put::Tool("ask"),
        };
        let edited = |text: &str| -> Result<String> {
            let mut docs = file(text)?;
            docs.apply(&key)?;
            assert!(docs.meets(&key), "{text}");
            let text = docs.0[0].files[0].body();
            Ok(text.split_whitespace().collect())
        };
        // The last match decides, so the rule has to come after `*`.
        assert_eq!(
            edited("{\"permission\": {\"bash\": {\"git push\": \"deny\"}}}")?,
            "{\"permission\":{\"bash\":{\"*\":\"ask\",\"gitpush\":\"deny\"}}}"
        );
        assert_eq!(
            edited("{\"permission\": \"allow\"}")?,
            "{\"permission\":{\"*\":\"allow\",\"bash\":\"ask\"}}"
        );
        assert_eq!(edited("{}")?, "{\"permission\":{\"bash\":\"ask\"}}");
        assert!(file("{\"permission\": \"ask\"}")?.meets(&key));
        Ok(())
    }
}
