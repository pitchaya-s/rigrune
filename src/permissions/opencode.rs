//! OpenCode and Kilo Code. The last matching rule decides, in the order the
//! rules are written, and settings files are merged one over another.
//! OpenCode 2 keeps the same rules as a list.
use super::{Decision, Effect, File, Format, Rule, pattern};
use crate::permissions::Scope;
use anyhow::{Context, Result, ensure};
use jsonc_parser::{
    ast,
    cst::{CstInputValue, CstObject, CstRootNode},
};
use std::path::{Path, PathBuf};

pub(super) struct Settings {
    /// In the order they are read.
    files: &'static [&'static str],
    /// The one to create.
    new: &'static str,
    /// Only older versions read this one.
    old: Option<&'static str>,
}

pub(super) const OPENCODE: Settings = Settings {
    files: &[
        ".config/opencode/config.json",
        ".config/opencode/opencode.json",
        ".config/opencode/opencode.jsonc",
    ],
    new: ".config/opencode/opencode.json",
    old: Some(".config/opencode/config.json"),
};
pub(super) const KILO: Settings = Settings {
    files: &[
        ".config/kilo/config.json",
        ".config/kilo/kilo.json",
        ".config/kilo/kilo.jsonc",
        ".config/kilo/opencode.json",
        ".config/kilo/opencode.jsonc",
    ],
    new: ".config/kilo/kilo.jsonc",
    old: None,
};

/// The rules for one tool: a word for all of it, or patterns in order.
type Patterns = Vec<(String, Effect, usize)>;

fn object<'a>(value: &'a ast::Value<'a>) -> Option<&'a ast::Object<'a>> {
    value.as_object()
}

fn word<'a>(value: &'a ast::Value<'a>) -> Option<&'a str> {
    value.as_string_lit().map(|text| text.value.as_ref())
}

/// Put one file's rules over the ones read so far, the way the harness merges
/// its settings: a key keeps its place and takes the later value.
fn merge(tools: &mut Vec<(String, bool, Patterns)>, value: &ast::Value, file: usize) {
    let mut add = |tool: &str, value: &ast::Value| {
        let (whole, patterns) = match (word(value).and_then(Effect::of), object(value)) {
            (Some(effect), _) => (true, vec![("*".to_owned(), effect, file)]),
            (None, Some(map)) => {
                let patterns = map.properties.iter().filter_map(|prop| {
                    let effect = Effect::of(word(&prop.value)?)?;
                    Some((prop.name.as_str().to_owned(), effect, file))
                });
                (false, patterns.collect())
            }
            _ => return,
        };
        match tools.iter_mut().find(|(name, ..)| name == tool) {
            Some((_, was_whole, known)) if !whole && !*was_whole => {
                for new in patterns {
                    match known.iter_mut().find(|(pattern, ..)| *pattern == new.0) {
                        Some(old) => *old = new,
                        None => known.push(new),
                    }
                }
            }
            Some((_, was_whole, known)) => {
                *was_whole = whole;
                *known = patterns;
            }
            None => tools.push((tool.into(), whole, patterns)),
        }
    };
    if let Some(map) = object(value) {
        for prop in &map.properties {
            add(prop.name.as_str(), &prop.value);
        }
    } else {
        add("*", value);
    }
}

fn document(file: &File) -> Result<Option<ast::Value<'_>>> {
    let text = file.body();
    if crate::mcp::blank_json(text) {
        return Ok(None);
    }
    let doc = crate::mcp::unique_json(text).with_context(|| file.path.display().to_string())?;
    Ok(Some(doc))
}

fn ours(text: &str, command: &str) -> bool {
    let (words, scope) = pattern(text, Scope::Exact);
    words == command && scope != Scope::Other
}

fn name(decision: Decision) -> &'static str {
    match decision {
        Decision::Ask => "ask",
        Decision::Block => "deny",
    }
}

fn text(value: &str) -> CstInputValue {
    CstInputValue::String(value.into())
}

/// Where a new rule goes among `known`. The last one wins, so a rule that
/// asks has to come before the stricter ones about some of its commands.
fn place(known: &[(String, Option<Effect>)], command: &str, decision: Decision) -> usize {
    let stricter = |(text, effect): &(String, Option<Effect>)| {
        let (words, scope) = pattern(text, Scope::Exact);
        let narrower = match scope {
            Scope::Other => words.starts_with(command),
            _ => super::starts(&words, command) && words != command,
        };
        narrower && effect.is_some_and(|e| e > decision.into())
    };
    known.iter().position(stricter).unwrap_or(known.len())
}

impl Settings {
    /// The file to edit: the last one with rules, or else the last one there.
    fn target(&self, files: &[File]) -> Result<usize> {
        let mut there = None;
        for (at, file) in files.iter().enumerate().rev() {
            if file.text.is_none() {
                continue;
            }
            if let Some(doc) = document(file)?
                && let Some(map) = object(&doc)
                && (map.get("permission").is_some() || map.get("permissions").is_some())
            {
                return Ok(at);
            }
            if there.is_none() && self.old.is_none_or(|old| !file.path.ends_with(old)) {
                there = Some(at);
            }
        }
        let new = || files.iter().position(|file| file.path.ends_with(self.new));
        there.or_else(new).context("Missing settings file")
    }
}

fn known(map: &CstObject) -> Vec<(String, Option<Effect>)> {
    let read = |prop: jsonc_parser::cst::CstObjectProp| {
        let key = prop.name().and_then(|n| n.decoded_value().ok());
        let effect = prop
            .value()
            .and_then(|v| v.as_string_lit()?.decoded_value().ok())
            .and_then(|word| Effect::of(&word));
        (key.unwrap_or_default(), effect)
    };
    map.properties().into_iter().map(read).collect()
}

/// Take the rules for `command` out of one file. Rules that allow it stay,
/// unless a new one takes their place.
fn take(root: &CstRootNode, command: &str, all: bool) {
    let Some(doc) = root.object_value() else {
        return;
    };
    let gone = |effect: Option<Effect>| all || effect.is_some_and(|e| e > Effect::Allow);
    if let Some(permission) = doc.object_value("permission")
        && let Some(map) = permission.object_value("bash")
    {
        for (prop, (key, effect)) in map.properties().into_iter().zip(known(&map)) {
            if ours(&key, command) && gone(effect) {
                prop.remove();
            }
        }
        if map.properties().is_empty()
            && let Some(prop) = permission.get("bash")
        {
            prop.remove();
        }
        if permission.properties().is_empty()
            && let Some(prop) = doc.get("permission")
        {
            prop.remove();
        }
    }
    if let Some(list) = doc.array_value("permissions") {
        for node in list.elements() {
            let Some(rule) = node.as_object() else {
                continue;
            };
            if field(&rule, "action").is_some_and(|action| action == "shell")
                && field(&rule, "resource").is_some_and(|resource| ours(&resource, command))
                && gone(field(&rule, "effect").and_then(|e| Effect::of(&e)))
            {
                node.remove();
            }
        }
    }
}

fn field(rule: &CstObject, key: &str) -> Option<String> {
    let value = rule.get(key)?.value()?;
    value.as_string_lit()?.decoded_value().ok()
}

fn add(root: &CstRootNode, command: &str, decision: Decision) -> Result<()> {
    let doc = root.object_value().context("Expected an object")?;
    let resource = format!("{command} *");
    if doc.get("permissions").is_some() {
        let list = doc.array_value("permissions");
        let list = list.context("Expected permissions to be a list")?;
        let known = list
            .elements()
            .iter()
            .map(|node| {
                let rule = node.as_object();
                let read = |key| rule.as_ref().and_then(|rule| field(rule, key));
                let shell = read("action").is_some_and(|action| action == "shell");
                let resource = read("resource").filter(|_| shell);
                let effect = read("effect").and_then(|e| Effect::of(&e));
                (resource.unwrap_or_default(), effect)
            })
            .collect::<Vec<_>>();
        let rule = [
            ("action", "shell"),
            ("resource", &resource),
            ("effect", name(decision)),
        ];
        let rule = rule.map(|(key, value)| (key.to_owned(), text(value)));
        list.insert(
            place(&known, command, decision),
            CstInputValue::Object(rule.into()),
        );
        return Ok(());
    }
    let new = || vec![(resource.clone(), text(name(decision)))];
    // A single word is a rule for everything. Keep it as the first one.
    let widened = |prop: &jsonc_parser::cst::CstObjectProp, next: (String, CstInputValue)| {
        let word = prop.value()?.as_string_lit()?.decoded_value().ok()?;
        prop.clone()
            .set_value(CstInputValue::Object(vec![("*".into(), text(&word)), next]));
        Some(())
    };
    if let Some(prop) = doc.get("permission")
        && widened(&prop, ("bash".into(), CstInputValue::Object(new()))).is_some()
    {
        return Ok(());
    }
    let permission = doc
        .object_value_or_create("permission")
        .context("Expected permission to be an object")?;
    match permission.get("bash") {
        None => _ = permission.append("bash", CstInputValue::Object(new())),
        Some(prop) => {
            let [(_, value)] = &new()[..] else {
                unreachable!()
            };
            if widened(&prop, (resource.clone(), value.clone())).is_none() {
                let map = prop.object_value();
                let map = map.context("Expected permission.bash to be an object")?;
                let at = place(&known(&map), command, decision);
                map.insert(at, &resource, value.clone());
            }
        }
    }
    Ok(())
}

impl Format for Settings {
    fn files(&self, home: &Path) -> Vec<PathBuf> {
        self.files.iter().map(|file| home.join(file)).collect()
    }
    fn rules(&self, files: &[File]) -> Result<Vec<Rule>> {
        let mut tools = vec![];
        let mut found = vec![];
        for (at, file) in files.iter().enumerate() {
            let Some(doc) = document(file)? else { continue };
            let map = object(&doc).with_context(|| format!("{}", file.path.display()))?;
            if let Some(prop) = map.get("permission") {
                merge(&mut tools, &prop.value, at);
            }
            let list = map.get_array("permissions");
            for rule in list.into_iter().flat_map(|list| &list.elements) {
                let Some(rule) = object(rule) else { continue };
                let read = |key| rule.get(key).and_then(|prop| word(&prop.value));
                let shell = matches!(read("action"), Some("shell" | "*"));
                if let Some(effect) = read("effect").and_then(Effect::of).filter(|_| shell) {
                    found.push((read("resource").unwrap_or("*").to_owned(), effect, at));
                }
            }
        }
        let shell = tools
            .into_iter()
            .filter(|(tool, ..)| matches!(tool.as_str(), "bash" | "*"))
            .flat_map(|(_, _, patterns)| patterns)
            .collect::<Patterns>();
        let rules = shell.into_iter().chain(found).enumerate();
        Ok(rules
            .map(|(rank, (text, effect, at))| {
                let (words, scope) = pattern(&text, Scope::Exact);
                Rule {
                    words,
                    scope,
                    effect,
                    rank: rank as i64,
                    text: format!("the rule for {text}"),
                    file: files[at].path.clone(),
                }
            })
            .collect())
    }
    fn set(&self, files: &mut [File], command: &str, decision: Option<Decision>) -> Result<()> {
        let target = self.target(files)?;
        for (at, file) in files.iter_mut().enumerate() {
            let adds = decision.filter(|_| at == target);
            if file.text.is_none() && adds.is_none() {
                continue;
            }
            let blank = crate::mcp::blank_json(file.body());
            if blank && adds.is_none() {
                continue;
            }
            let root = CstRootNode::parse(
                if blank { "{}\n" } else { file.body() },
                &Default::default(),
            );
            let root = root.ok().context("Invalid JSON")?;
            take(&root, command, decision.is_some());
            if let Some(decision) = adds {
                add(&root, command, decision)?;
            }
            let next = root.to_string();
            crate::mcp::unique_json(&next)?;
            ensure!(!next.trim().is_empty(), "The edit would empty the file");
            if next != file.body() {
                file.text = Some(next);
            }
        }
        Ok(())
    }
}
