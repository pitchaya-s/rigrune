//! Gemini CLI's policy files. The matching rule with the highest priority
//! decides, across every file in the folder.
use super::{Decision, Effect, File, Format, HEADER, Rule, Scope, folder, own_file};
use crate::inventory::parse_text;
use anyhow::{Context, Result};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

const FOLDER: &str = ".gemini/policies";
const OWN: &str = "rigrune.toml";
/// The modes in which it may run commands at all.
const MODES: [&str; 3] = ["default", "autoEdit", "yolo"];
/// Priorities go from 0 to 999.
const BLOCK: i64 = 999;
const ASK: i64 = 900;

pub(super) struct Gemini;

fn render(rules: &BTreeMap<String, Decision>) -> String {
    let mut text = HEADER.to_owned();
    for (command, decision) in rules {
        // Nothing in a command needs an escape.
        text += &format!(
            "\n[[rule]]\ntoolName = \"run_shell_command\"\ncommandPrefix = \"{command}\"\n"
        );
        text += &match decision {
            Decision::Block => format!("decision = \"deny\"\npriority = {BLOCK}\n"),
            Decision::Ask => format!(
                "decision = \"ask_user\"\npriority = {ASK}\nmodes = [\"{}\"]\n",
                MODES.join("\", \"")
            ),
        };
    }
    text
}

fn strings(value: &Value) -> Vec<&str> {
    match value {
        Value::String(text) => vec![text],
        Value::Array(list) => list.iter().filter_map(Value::as_str).collect(),
        _ => vec![],
    }
}

fn read(rule: &Value, path: &Path) -> Vec<Rule> {
    let effect = match rule["decision"].as_str() {
        Some("deny") => Effect::Block,
        Some("ask_user") => Effect::Ask,
        Some("allow") => Effect::Allow,
        _ => return vec![],
    };
    let tools = strings(&rule["toolName"]);
    let shell = tools.is_empty() || tools.contains(&"run_shell_command");
    let maybe = tools.iter().any(|tool| tool.contains('*'));
    if !shell && !maybe || !rule["mcpName"].is_null() {
        return vec![];
    }
    let modes = strings(&rule["modes"]);
    let limited = !modes.is_empty() && MODES.iter().any(|mode| !modes.contains(mode))
        || !shell
        || ["subagent", "interactive", "argsPattern", "commandRegex"]
            .iter()
            .any(|key| !rule[key].is_null());
    let scope = if limited { Scope::Other } else { Scope::Starts };
    let prefixes = strings(&rule["commandPrefix"]);
    let prefixes = if prefixes.is_empty() {
        vec![""]
    } else {
        prefixes
    };
    let made = |words: &str| Rule {
        words: words.trim().into(),
        scope,
        effect,
        rank: rule["priority"].as_i64().unwrap_or_default(),
        text: match words {
            "" => "the rule for every command".into(),
            _ => format!("the rule for {words}"),
        },
        file: path.into(),
    };
    prefixes.into_iter().map(made).collect()
}

impl Format for Gemini {
    fn files(&self, home: &Path) -> Vec<PathBuf> {
        folder(home, FOLDER, OWN, "toml")
    }
    fn rules(&self, files: &[File]) -> Result<Vec<Rule>> {
        let mut rules = vec![];
        for file in files {
            let doc = parse_text(&file.path, file.body())
                .with_context(|| file.path.display().to_string())?;
            for rule in doc["rule"].as_array().into_iter().flatten() {
                rules.extend(read(rule, &file.path));
            }
        }
        Ok(rules)
    }
    fn set(&self, files: &mut [File], command: &str, decision: Option<Decision>) -> Result<()> {
        let rules = self.rules(files)?;
        let own = files.iter_mut().find(|file| file.path.ends_with(OWN));
        own_file(
            own.context("Missing file")?,
            rules,
            command,
            decision,
            render,
        )
    }
}
