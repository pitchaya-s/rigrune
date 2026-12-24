//! Codex's rule files. They are Starlark, of which RigRune reads the calls to
//! `prefix_rule`. The strictest matching rule decides, across every file.
use super::{Decision, Effect, File, Format, HEADER, Rule, Scope, folder, own_file};
use anyhow::{Context, Result};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

const FOLDER: &str = ".codex/rules";
const OWN: &str = "rigrune.rules";

pub(super) struct Codex;

fn render(rules: &BTreeMap<String, Decision>) -> String {
    let mut text = HEADER.to_owned();
    for (command, decision) in rules {
        // Nothing in a command needs an escape.
        let words = command.split(' ').map(|word| format!("\"{word}\""));
        let words = words.collect::<Vec<_>>().join(", ");
        text += &match decision {
            Decision::Block => format!(
                "\nprefix_rule(\n    pattern = [{words}],\n    decision = \"forbidden\",\n    justification = \"The user blocked this command.\",\n)\n"
            ),
            Decision::Ask => {
                format!("\nprefix_rule(\n    pattern = [{words}],\n    decision = \"prompt\",\n)\n")
            }
        };
    }
    text
}

#[derive(Debug, PartialEq)]
enum Token {
    Name(String),
    Text(String),
    Mark(char),
}

/// Split a file into names, strings and punctuation. None when a string has
/// no end.
fn tokens(text: &str) -> Option<Vec<Token>> {
    let mut found = vec![];
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if c == '#' {
            rest = rest.find('\n').map_or("", |at| &rest[at..]);
        } else if c == '"' || c == '\'' {
            let long = [c; 3].iter().collect::<String>();
            let quote = if rest.starts_with(&long) {
                long
            } else {
                c.to_string()
            };
            let mut raw = false;
            if let Some(Token::Name(name)) = found.last()
                && name == "r"
            {
                raw = true;
                found.pop();
            }
            rest = &rest[quote.len()..];
            let mut value = String::new();
            while !rest.starts_with(&quote) {
                let mut chars = rest.chars();
                let c = chars.next()?;
                value.push(c);
                if c == '\\' {
                    let next = chars.next()?;
                    if !raw {
                        value.pop();
                        value.push(match next {
                            'n' => '\n',
                            't' => '\t',
                            next => next,
                        });
                    } else {
                        value.push(next);
                    }
                }
                rest = chars.as_str();
            }
            rest = &rest[quote.len()..];
            found.push(Token::Text(value));
        } else if c.is_alphanumeric() || c == '_' {
            let end = rest.find(|c: char| !c.is_alphanumeric() && c != '_');
            let (name, after) = rest.split_at(end.unwrap_or(rest.len()));
            found.push(Token::Name(name.into()));
            rest = after;
        } else {
            if !c.is_whitespace() {
                found.push(Token::Mark(c));
            }
            rest = &rest[c.len_utf8()..];
        }
    }
    Some(found)
}

/// The arguments of a call as (name, tokens), given what follows its bracket.
fn arguments(tokens: &[Token]) -> Vec<(&str, &[Token])> {
    let (mut depth, mut start) = (0, 0);
    let mut found = vec![];
    for (at, token) in tokens.iter().enumerate() {
        let ends = depth == 0 && matches!(token, Token::Mark(',' | ')'));
        if ends {
            if let [Token::Name(name), Token::Mark('='), value @ ..] = &tokens[start..at] {
                found.push((name.as_str(), value));
            }
            start = at + 1;
            if *token == Token::Mark(')') {
                break;
            }
        }
        match token {
            Token::Mark('(' | '[' | '{') => depth += 1,
            Token::Mark(')' | ']' | '}') => depth -= 1,
            _ => (),
        }
    }
    found
}

/// Every command a pattern names. A list inside it holds alternatives for one
/// word. None when it isn't written out as plain strings.
fn commands(pattern: &[Token]) -> Option<Vec<String>> {
    let [Token::Mark('['), inner @ .., Token::Mark(']')] = pattern else {
        return None;
    };
    let mut made = vec![String::new()];
    let mut choices: Option<Vec<&str>> = None;
    for token in inner {
        let words = match (token, &mut choices) {
            (Token::Text(word), Some(list)) => {
                list.push(word);
                continue;
            }
            (Token::Text(word), None) => vec![word.as_str()],
            (Token::Mark('['), None) => {
                choices = Some(vec![]);
                continue;
            }
            (Token::Mark(']'), Some(_)) => choices.take()?,
            (Token::Mark(','), _) => continue,
            _ => return None,
        };
        if words.iter().any(|w| w.contains(char::is_whitespace)) || made.len() * words.len() > 64 {
            return None;
        }
        made = made
            .iter()
            .flat_map(|start| words.iter().map(move |w| format!("{start} {w}")))
            .collect();
    }
    Some(made.iter().map(|s| s.trim_start().into()).collect())
}

fn read(file: &File) -> Option<Vec<Rule>> {
    let tokens = tokens(file.body())?;
    let mut rules = vec![];
    for (at, pair) in tokens.windows(2).enumerate() {
        if pair != [Token::Name("prefix_rule".into()), Token::Mark('(')] {
            continue;
        }
        let arguments = arguments(&tokens[at + 2..]);
        let value = |name: &str| arguments.iter().find(|(n, _)| *n == name).map(|(_, v)| *v);
        let effect = match value("decision") {
            Some([Token::Text(word)]) if word == "forbidden" => Effect::Block,
            Some([Token::Text(word)]) if word == "prompt" => Effect::Ask,
            _ => Effect::Allow,
        };
        let commands = value("pattern").and_then(commands);
        let scope = if commands.is_some() {
            Scope::Starts
        } else {
            Scope::Other
        };
        for words in commands.unwrap_or_else(|| vec![String::new()]) {
            rules.push(Rule {
                text: format!("the rule for {words}"),
                words,
                scope,
                effect,
                rank: effect as i64,
                file: file.path.clone(),
            });
        }
    }
    Some(rules)
}

impl Format for Codex {
    fn files(&self, home: &Path) -> Vec<PathBuf> {
        folder(home, FOLDER, OWN, "rules")
    }
    fn rules(&self, files: &[File]) -> Result<Vec<Rule>> {
        let mut rules = vec![];
        for file in files {
            let found = read(file);
            let found = found.with_context(|| format!("Can't read {}", file.path.display()));
            rules.extend(found?);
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

#[test]
fn calls_are_read_however_they_are_written() {
    let text = r#"
# prefix_rule(pattern=["commented"], decision="forbidden")
prefix_rule(pattern=["git", ["push", 'fetch']], decision="prompt", match=["git push (x)"])
prefix_rule(
    pattern = [r"rm", "-rf"],  # why, though
    justification = """say "no" """,
    decision = "forbidden",
)
prefix_rule(pattern=["ls"])
prefix_rule(pattern=[NAME], decision="forbidden")
"#;
    let file = File {
        path: "a.rules".into(),
        text: Some(text.into()),
    };
    let rules = read(&file).unwrap();
    let found = rules
        .iter()
        .map(|r| (r.words.as_str(), r.scope, r.effect))
        .collect::<Vec<_>>();
    assert_eq!(
        found,
        [
            ("git push", Scope::Starts, Effect::Ask),
            ("git fetch", Scope::Starts, Effect::Ask),
            ("rm -rf", Scope::Starts, Effect::Block),
            ("ls", Scope::Starts, Effect::Allow),
            ("", Scope::Other, Effect::Block),
        ]
    );
    assert!(tokens("x = \"open").is_none());
}
