//! Harnesses that list what they may not do as strings, such as
//! `Bash(git push *)`. A denied command stays denied whatever else is listed.
use super::{At, Decision, Effect, File, Format, Rule, Scope, pattern};
use crate::{
    hooks::{self, Entry},
    inventory::parse_text,
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const LISTS: [(&str, Effect); 2] = [("deny", Effect::Block), ("ask", Effect::Ask)];

pub(super) struct Json {
    file: &'static str,
    tool: &'static str,
    /// What an entry without a star covers.
    bare: Scope,
    /// Its settings file has to keep an empty list.
    keeps_deny: bool,
}

pub(super) const CLAUDE: Json = Json {
    file: ".claude/settings.json",
    tool: "Bash",
    bare: Scope::Exact,
    keeps_deny: false,
};
pub(super) const ANTIGRAVITY: Json = Json {
    file: ".gemini/antigravity-cli/settings.json",
    tool: "command",
    bare: Scope::Starts,
    keeps_deny: false,
};
pub(super) const CURSOR: Json = Json {
    file: ".cursor/cli-config.json",
    tool: "Shell",
    bare: Scope::Starts,
    keeps_deny: true,
};

/// Read `Tool(pattern)`. None when it's about another tool.
fn entry(text: &str, tool: &str, bare: Scope) -> Option<(String, Scope)> {
    let rest = text.trim().strip_prefix(tool)?;
    if rest.is_empty() {
        return Some((String::new(), Scope::Starts));
    }
    let inner = rest.strip_prefix('(')?.strip_suffix(')')?;
    if inner.starts_with("regex:") {
        return Some((String::new(), Scope::Other));
    }
    Some(pattern(inner, bare))
}

fn listed(doc: &Value, path: &Path, tool: &str, bare: Scope) -> Vec<Rule> {
    let mut rules = vec![];
    for (key, effect) in LISTS {
        for text in doc[key].as_array().into_iter().flatten() {
            let Some(text) = text.as_str() else { continue };
            if let Some((words, scope)) = entry(text, tool, bare) {
                rules.push(Rule {
                    words,
                    scope,
                    effect,
                    rank: effect as i64,
                    text: text.into(),
                    file: path.into(),
                });
            }
        }
    }
    rules
}

impl Json {
    fn written(&self, command: &str) -> String {
        match self.bare {
            Scope::Starts => format!("{}({command})", self.tool),
            _ => format!("{}({command} *)", self.tool),
        }
    }
}

fn item(key: &str, text: String) -> Entry {
    Entry {
        parent: vec!["permissions".into()],
        key: key.into(),
        value: json!(text),
        append: true,
    }
}

impl Format for Json {
    fn files(&self, at: At) -> Vec<PathBuf> {
        vec![at(self.file)]
    }
    fn rules(&self, files: &[File]) -> Result<Vec<Rule>> {
        let file = &files[0];
        let doc =
            parse_text(&file.path, file.body()).with_context(|| file.path.display().to_string())?;
        Ok(listed(
            &doc["permissions"],
            &file.path,
            self.tool,
            self.bare,
        ))
    }
    fn set(&self, files: &mut [File], command: &str, decision: Option<Decision>) -> Result<()> {
        let old = self
            .rules(files)?
            .into_iter()
            .filter(|rule| rule.is_for(command))
            .map(|rule| {
                let key = LISTS.iter().find(|(_, effect)| *effect == rule.effect);
                item(key.map_or("deny", |(key, _)| key), rule.text)
            })
            .collect::<Vec<_>>();
        let file = &mut files[0];
        let blank = crate::mcp::blank_json(file.body());
        let mut text = if blank { "{}\n" } else { file.body() }.to_owned();
        if !old.is_empty() {
            text = hooks::remove(&text, &old)?;
        }
        if let Some(decision) = decision {
            let key = LISTS.iter().find(|(_, e)| *e == decision.into());
            let key = key.context("Missing list")?.0;
            text = hooks::insert(&text, &[item(key, self.written(command))])?;
        }
        let doc = parse_text(&file.path, &text)?;
        if self.keeps_deny && doc["permissions"]["deny"].is_null() {
            let empty = Entry {
                value: json!([]),
                append: false,
                ..item("deny", String::new())
            };
            text = hooks::insert(&text, &[empty])?;
        }
        file.text = Some(text);
        Ok(())
    }
}

/// Add to a TOML list in the layout it has, which can be one entry on a line.
fn append(list: &mut toml_edit::Array, text: String) {
    let mut value = toml_edit::Value::from(text);
    if let Some(last) = list.iter_mut().last() {
        let part = |raw: Option<&toml_edit::RawString>| {
            let text = raw.and_then(|raw| raw.as_str()).unwrap_or_default();
            text.to_owned()
        };
        let before = part(last.decor().prefix());
        let after = part(last.decor().suffix());
        // A comment there is about the entry it's next to.
        let line = before.rfind('\n').map_or(" ", |at| &before[at..]);
        value.decor_mut().set_prefix(line);
        if !after.contains('#') {
            last.decor_mut().set_suffix("");
            value.decor_mut().set_suffix(after);
        }
    }
    list.push_formatted(value);
}

/// Grok also follows the rules in Claude Code's settings, whatever its own
/// settings say about importing from Claude Code.
pub(super) struct Grok;

impl Grok {
    fn doc(file: &File) -> Result<Value> {
        parse_text(&file.path, file.body()).with_context(|| file.path.display().to_string())
    }
    fn own(file: &File) -> Result<Vec<Rule>> {
        let permission = &Self::doc(file)?["permission"];
        // It ignores `rules` when there are lists.
        if LISTS.iter().any(|(key, _)| !permission[key].is_null()) || permission["allow"].is_array()
        {
            return Ok(listed(permission, &file.path, "Bash", Scope::Starts));
        }
        let rules = permission["rules"].as_array().into_iter().flatten();
        let shell = rules.filter(|rule| {
            let tool = rule["tool"].as_str().unwrap_or_default();
            tool.eq_ignore_ascii_case("bash") || tool == "*"
        });
        Ok(shell
            .filter_map(|rule| {
                let effect = Effect::of(rule["action"].as_str()?)?;
                let text = rule["pattern"].as_str().unwrap_or("*");
                let (words, scope) = pattern(text, Scope::Starts);
                Some(Rule {
                    words,
                    scope,
                    effect,
                    rank: effect as i64,
                    text: format!("the rule for {text}"),
                    file: file.path.clone(),
                })
            })
            .collect())
    }
}

impl Format for Grok {
    fn files(&self, at: At) -> Vec<PathBuf> {
        vec![at(".grok/config.toml"), at(CLAUDE.file)]
    }
    fn kept<'a>(&self, files: &'a [File]) -> &'a [File] {
        &files[..1]
    }
    fn rules(&self, files: &[File]) -> Result<Vec<Rule>> {
        let mut rules = Self::own(&files[0])?;
        // Claude Code reports what is wrong with its file.
        if files.len() > 1 {
            rules.extend(CLAUDE.rules(&files[1..]).unwrap_or_default());
        }
        Ok(rules)
    }
    fn set(&self, files: &mut [File], command: &str, decision: Option<Decision>) -> Result<()> {
        let file = &mut files[0];
        let doc = Self::doc(file)?;
        let permission = &doc["permission"];
        let lists = ["deny", "ask", "allow"]
            .iter()
            .any(|key| permission[key].is_array());
        ensure!(
            lists || permission["rules"].is_null(),
            "{} keeps its rules in permission.rules, so change this one there",
            file.path.display()
        );
        let mut doc: toml_edit::DocumentMut = file.body().parse().context("Invalid TOML")?;
        let table = doc
            .entry("permission")
            .or_insert(toml_edit::table())
            .as_table_like_mut()
            .context("Expected permission to be a table")?;
        for (key, effect) in LISTS {
            if let Some(item) = table.get_mut(key) {
                let list = item
                    .as_array_mut()
                    .with_context(|| format!("Expected permission.{key} to be a list"))?;
                let count = list.len();
                list.retain(|value| {
                    let found = value.as_str().and_then(|s| entry(s, "Bash", Scope::Starts));
                    !found.is_some_and(|(words, scope)| words == command && scope != Scope::Other)
                });
                if list.is_empty() && count > 0 {
                    table.remove(key);
                }
            }
            if decision.map(Effect::from) == Some(effect) {
                let list = table
                    .entry(key)
                    .or_insert(toml_edit::value(toml_edit::Array::new()))
                    .as_array_mut()
                    .context("Expected a list")?;
                append(list, format!("Bash({command})"));
            }
        }
        if table.is_empty() {
            doc.remove("permission");
        }
        file.text = Some(doc.to_string());
        Ok(())
    }
}

#[test]
fn a_toml_list_keeps_its_layout() {
    let add = |text: &str| {
        let mut doc: toml_edit::DocumentMut = text.parse().unwrap();
        append(doc["deny"].as_array_mut().unwrap(), "b".into());
        doc.to_string()
    };
    assert_eq!(add("deny = []\n"), "deny = [\"b\"]\n");
    assert_eq!(add("deny = [\"a\"]\n"), "deny = [\"a\", \"b\"]\n");
    assert_eq!(
        add("deny = [\n  # Why\n  \"a\",\n]\n"),
        "deny = [\n  # Why\n  \"a\",\n  \"b\",\n]\n"
    );
    assert_eq!(
        add("deny = [\n  \"a\"\n]\n"),
        "deny = [\n  \"a\",\n  \"b\"\n]\n"
    );
}
