//! Kiro's permissions.yaml. A denied command stays denied whatever else the
//! file says. Edits add and remove whole items of its list and leave every
//! other line as it is.
use super::{At, Decision, Effect, File, Format, Rule, Scope, pattern};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub(super) struct Kiro;

fn parse(text: &str) -> Result<Value> {
    if text.trim().is_empty() {
        return Ok(json!({}));
    }
    let doc = serde_saphyr::from_str::<Value>(text).ok();
    let doc = doc.context("Invalid YAML")?;
    // A file with only comments.
    Ok(if doc.is_null() { json!({}) } else { doc })
}

fn strings(value: &Value) -> Vec<&str> {
    match value {
        Value::String(text) => vec![text],
        Value::Array(list) => list.iter().filter_map(Value::as_str).collect(),
        _ => vec![],
    }
}

fn read(item: &Value, path: &Path) -> Vec<Rule> {
    let shell = strings(&item["capability"])
        .iter()
        .any(|name| ["shell", "all", "builtin"].contains(name));
    let Some(effect) = item["effect"].as_str().and_then(Effect::of) else {
        return vec![];
    };
    if !shell {
        return vec![];
    }
    let patterns = match strings(&item["match"]) {
        none if none.is_empty() => vec!["*"],
        some => some,
    };
    let made = |text: &str| {
        let (words, mut scope) = pattern(text, Scope::Exact);
        if !item["exclude"].is_null() {
            scope = Scope::Other;
        }
        Rule {
            words,
            scope,
            effect,
            rank: effect as i64,
            text: format!("the rule for {text}"),
            file: path.into(),
        }
    };
    patterns.into_iter().map(made).collect()
}

fn items(doc: &Value) -> Vec<Value> {
    doc["rules"].as_array().cloned().unwrap_or_default()
}

/// The lines of a list written with one item under another.
struct Block {
    /// The line that says `rules:`.
    head: usize,
    indent: String,
    /// Where each item starts and ends. Comments between two items belong to
    /// the one after them.
    items: Vec<(usize, usize)>,
}

fn block(lines: &[&str]) -> Option<Block> {
    let head = lines.iter().position(|line| {
        let rest = line.strip_prefix("rules:").map(str::trim);
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('#'))
    })?;
    let blank = |line: &str| line.trim().is_empty() || line.trim_start().starts_with('#');
    let depth = |line: &str| line.len() - line.trim_start().len();
    let first = lines[head + 1..].iter().find(|line| !blank(line))?;
    let indent = first[..depth(first)].to_owned();
    let dash = |line: &str| {
        line.strip_prefix(&indent)
            .is_some_and(|rest| rest == "-" || rest.starts_with("- "))
    };
    let mut items: Vec<(usize, usize)> = vec![];
    let mut end = head + 1;
    for (at, line) in lines.iter().enumerate().skip(head + 1) {
        if blank(line) {
            continue;
        }
        if dash(line) {
            items.push((end, at + 1));
        } else if depth(line) > indent.len() {
            items.last_mut()?.1 = at + 1;
        } else {
            break;
        }
        end = at + 1;
    }
    Some(Block {
        head,
        indent,
        items,
    })
}

/// Take items out of the list and put one with these lines at its end.
fn rewrite(text: &str, gone: &[usize], added: Option<(Value, Vec<String>)>) -> Result<String> {
    let doc = parse(text)?;
    let old = items(&doc);
    let written = |indent: &str| {
        let (_, lines) = added.as_ref()?;
        let lines = lines.iter().enumerate().map(|(at, line)| {
            let mark = if at == 0 { "- " } else { "  " };
            format!("{indent}{mark}{line}\n")
        });
        Some(lines.collect::<String>())
    };
    let lines = text.split_inclusive('\n').collect::<Vec<_>>();
    let next = if old.is_empty() {
        let mut kept = lines
            .iter()
            .filter(|line| !matches!(line.trim(), "rules: []" | "rules:"))
            .copied()
            .collect::<String>();
        if !kept.is_empty() && !kept.ends_with('\n') {
            kept.push('\n');
        }
        match written("  ") {
            Some(rule) => format!("{kept}rules:\n{rule}"),
            None => format!("{kept}rules: []\n"),
        }
    } else {
        let trimmed = lines
            .iter()
            .map(|line| line.trim_end_matches(['\n', '\r']))
            .collect::<Vec<_>>();
        let block = block(&trimmed).context("Unknown layout")?;
        ensure!(block.items.len() == old.len(), "Unknown layout");
        let end = block.items.last().map_or(block.head + 1, |(_, end)| *end);
        let mut next = String::new();
        let keeps = gone.len() < old.len() || added.is_some();
        for (at, line) in lines.iter().enumerate() {
            let item = block.items.iter().position(|(a, b)| (*a..*b).contains(&at));
            if at == block.head && !keeps {
                next += "rules: []\n";
            } else if item.is_none_or(|item| !gone.contains(&item)) {
                next += line;
            }
            if at + 1 == end {
                if !next.ends_with('\n') {
                    next.push('\n');
                }
                next += &written(&block.indent).unwrap_or_default();
            }
        }
        next
    };
    // Read it back before trusting an edit made line by line.
    let mut expected = doc;
    let kept = old.into_iter().enumerate();
    let kept = kept.filter(|(at, _)| !gone.contains(at));
    let mut kept = kept.map(|(_, item)| item).collect::<Vec<_>>();
    kept.extend(added.map(|(rule, _)| rule));
    expected["rules"] = json!(kept);
    ensure!(parse(&next).ok() == Some(expected), "Unknown layout");
    Ok(next)
}

/// Whether a rule takes this capability away as a whole.
fn denies(item: &Value, capability: &str) -> bool {
    item["effect"] == "deny"
        && item["capability"] == capability
        && item["match"].is_null()
        && item["exclude"].is_null()
}

/// The capabilities that a file takes away as a whole.
pub(crate) fn denied(doc: &Value) -> Vec<String> {
    let names = items(doc).into_iter().filter_map(|item| {
        let name = item["capability"].as_str()?;
        denies(&item, name).then(|| name.to_owned())
    });
    names.collect()
}

/// Take a capability away, or give it back.
pub(crate) fn deny(text: &str, capability: &str, on: bool) -> Result<String> {
    let old = items(&parse(text)?);
    let gone = old.iter().enumerate();
    let gone = gone.filter(|(_, item)| denies(item, capability));
    let gone = gone.map(|(at, _)| at).collect::<Vec<_>>();
    let lines = vec![format!("capability: {capability}"), "effect: deny".into()];
    let rule = json!({"capability": capability, "effect": "deny"});
    rewrite(text, &gone, on.then_some((rule, lines)))
}

impl Format for Kiro {
    fn files(&self, at: At) -> Vec<PathBuf> {
        vec![at(".kiro/settings/permissions.yaml")]
    }
    fn rules(&self, files: &[File]) -> Result<Vec<Rule>> {
        let file = &files[0];
        let doc = parse(file.body()).with_context(|| file.path.display().to_string())?;
        Ok(items(&doc)
            .iter()
            .flat_map(|item| read(item, &file.path))
            .collect())
    }
    fn set(&self, files: &mut [File], command: &str, decision: Option<Decision>) -> Result<()> {
        let file = &mut files[0];
        let path = file.path.display().to_string();
        let doc = parse(file.body())?;
        let old = items(&doc);
        let mut gone = vec![];
        for (at, item) in old.iter().enumerate() {
            let rules = read(item, &file.path);
            if !rules.iter().any(|rule| rule.is_for(command)) {
                continue;
            }
            if rules[0].effect == Effect::Allow {
                continue;
            }
            ensure!(
                rules.iter().all(|rule| rule.is_for(command)),
                "Its rule in {path} is also about other commands, so change it there"
            );
            gone.push(at);
        }
        let added = decision.map(|decision| {
            let effect = if decision == Decision::Block {
                "deny"
            } else {
                "ask"
            };
            let words = [command.to_owned(), format!("{command} *")];
            let lines = [
                "capability: shell".to_owned(),
                format!("match: [\"{command}\", \"{command} *\"]"),
                format!("effect: {effect}"),
            ];
            let rule = json!({"capability": "shell", "match": words, "effect": effect});
            (rule, lines.to_vec())
        });
        let next = rewrite(file.body(), &gone, added)
            .with_context(|| format!("{path} has a layout RigRune can't edit"))
            .map_err(|error| anyhow::anyhow!("{error}. Change the rule there"))?;
        let only = next.trim() == "rules: []";
        file.text = (!only).then_some(next);
        Ok(())
    }
}

#[test]
fn items_come_and_go_and_other_lines_stay() -> Result<()> {
    let path = PathBuf::from("permissions.yaml");
    let set = |text: Option<&str>, command: &str, decision: Option<Decision>| {
        let mut files = [File {
            path: path.clone(),
            text: text.map(Into::into),
        }];
        Kiro.set(&mut files, command, decision)?;
        let [file] = files;
        anyhow::Ok(file.text)
    };
    let mine = "# Mine\nrules:\n  # Reads are fine\n  - capability: fs_read\n    effect: allow\n\n  - capability: shell   # builds\n    match:\n      - \"npm *\"\n    effect: allow\n\n# The end\nother: 1\n";
    let blocked = set(Some(mine), "git push", Some(Decision::Block))?.unwrap();
    assert!(
        blocked.contains(
            "    effect: allow\n  - capability: shell\n    match: [\"git push\", \"git push *\"]\n    effect: deny\n\n# The end\n"
        ),
        "{blocked}"
    );
    let asks = set(Some(&blocked), "git push", Some(Decision::Ask))?.unwrap();
    assert_eq!(asks, blocked.replace("deny", "ask"));
    assert_eq!(set(Some(&asks), "git push", None)?.as_deref(), Some(mine));
    // A new file goes away with its last rule.
    let new = set(None, "rm -rf", Some(Decision::Block))?.unwrap();
    assert!(new.starts_with("rules:\n  - capability: shell\n"), "{new}");
    assert_eq!(set(Some(&new), "rm -rf", None)?, None);
    // A list on one line, and a rule for two commands, are left to the user.
    let flow = "rules: [{capability: shell, match: \"a *\", effect: deny}]\n";
    assert!(set(Some(flow), "git push", Some(Decision::Block)).is_err());
    let both = "rules:\n- capability: shell\n  match: [\"git push *\", \"rm *\"]\n  effect: deny\n";
    assert!(set(Some(both), "git push", None).is_err());
    assert!(set(Some(both), "ls", Some(Decision::Block)).is_ok());
    Ok(())
}
