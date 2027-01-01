//! One configuration for every harness. Its file is in the library, and
//! RigRune writes each setting into the harness's own files under the name
//! and with the value it has there. Those files stay the ones that count:
//! what they say now is read again every time.
mod docs;
mod file;
mod table;

use crate::{
    Catalog, State,
    deploy::{Plan, hash},
};
use anyhow::{Context, Result, ensure};
use docs::{Doc, Docs, File};
use file::Shared;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    borrow::Cow,
    collections::BTreeMap,
    path::{Path, PathBuf},
};
use table::{DEFAULT, FOREVER, GROUPS, HOSTS, Host, Key, Kind, NONE, Put, Setting, settings, way};

#[derive(Clone, Deserialize, Serialize)]
#[serde(tag = "operation", rename_all = "lowercase")]
pub enum Request {
    List,
    /// Change the shared file and bring the harnesses in line with it.
    Set {
        #[serde(default)]
        changes: Vec<Change>,
        /// The ones to write to.
        harnesses: Vec<String>,
        /// Every setting, and not only what these changes are about.
        #[serde(default)]
        all: bool,
        #[serde(default)]
        review: Option<String>,
    },
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Change {
    pub setting: String,
    /// None is for every harness without a value of its own.
    #[serde(default)]
    pub harness: Option<String>,
    /// None takes it out of the shared file. Harnesses keep what they have.
    pub value: Option<String>,
}

pub fn path(root: &Path) -> PathBuf {
    root.join("config.toml")
}

/// A new shared file, with every setting that is the same everywhere as a
/// comment.
pub fn template() -> String {
    file::template()
}

/// Whether RigRune can read this shared file.
pub fn check(text: &str) -> Result<()> {
    Shared::parse(text).map(|_| ())
}

/// Bring two versions of a shared file together. None if both changed the same
/// setting.
pub fn merge(base: &str, ours: &str, theirs: &str) -> Option<String> {
    file::merge(base, ours, theirs)
}

/// The names and values that a shell can offer.
pub fn words() -> (Vec<(&'static str, &'static str)>, Vec<&'static str>) {
    let names = settings().map(|setting| (setting.id, setting.about));
    let mut values = vec![DEFAULT, FOREVER];
    values.extend(settings().flat_map(|setting| setting.known()));
    values.sort_unstable();
    values.dedup();
    (names.collect(), values)
}

fn load(host: &Host, home: &Path, catalog: &Catalog) -> Result<Docs> {
    let read = |(files, new): &(&[&str], usize)| {
        let paths = files.iter().map(|file| catalog.at_home(home, file));
        Doc::read(paths.collect(), *new)
    };
    Ok(Docs(host.docs.iter().map(read).collect::<Result<_>>()?))
}

/// What a harness has now.
#[derive(Default, Serialize)]
struct Now {
    /// Its value, if it's one that RigRune knows.
    value: Option<String>,
    /// The same in words. None if nothing is set.
    label: Option<String>,
}

fn current(host: &Host, setting: &Setting, docs: &Docs) -> Now {
    let keys = |value: &str| way(host.harness, setting, value, docs).map(|way| way.keys);
    let at = |key: &Key| docs.0[key.slot].get(&key.path);
    let known = |value: String| Now {
        label: Some(setting.label(&value)),
        value: Some(value),
    };
    // A key that has to be missing says nothing about what someone chose.
    let says = |key: &Key| {
        matches!(key.put, Put::Tool(_) | Put::Has(_))
            || matches!(key.put, Put::Any(_) | Put::But(..)) && at(key).is_some()
    };
    let chosen = setting.known().into_iter().find(|value| {
        keys(value)
            .is_ok_and(|keys| keys.iter().all(|key| docs.meets(key)) && keys.iter().any(says))
    });
    if let Some(value) = chosen {
        return known(value.into());
    }
    let tried = match setting.kind {
        Kind::Text => vec!["a/b"],
        Kind::Days => vec!["1"],
        _ => setting.known(),
    };
    let found = tried.into_iter().filter_map(|value| keys(value).ok());
    // A list can hold much that this setting isn't about.
    let own = |key: &Key| !matches!(key.put, Put::Has(_) | Put::Lacks(_));
    let found = found.flatten().filter(own).collect::<Vec<_>>();
    if let Kind::Days = setting.kind
        && let Some(days) = found.iter().find_map(|key| table::days(at(key)?))
    {
        return known(days);
    }
    // Some values say the same as nothing at all.
    let empty = |key: &Key, value: &Value| {
        found.iter().any(|other| {
            let same = other.slot == key.slot && other.path == key.path;
            let nothing = |put: &Put| matches!(put, Put::Any(values) if values.contains(&Value::Null) && values.contains(value));
            same && nothing(&other.put)
        })
    };
    let raw = |key: &Key| at(key).filter(|value| !empty(key, value));
    let Some(raw) = found.iter().find_map(raw) else {
        return Now::default();
    };
    let text = match raw {
        Value::String(text) => text.clone(),
        raw => raw.to_string(),
    };
    if let Kind::Text = setting.kind {
        return known(text);
    }
    let text = setting.label(&text);
    let mut label = text.chars().take(40).collect::<String>();
    if label.len() < text.len() {
        label.push('…');
    }
    Now {
        value: None,
        label: Some(label),
    }
}

/// Whether Cursor's command line is Grok's now, with Grok's settings.
pub(crate) fn cursor_is_grok(home: &Path, catalog: &Catalog) -> bool {
    let file = catalog.at_home(home, ".cursor/grok-switch.json");
    let text = std::fs::read_to_string(file).unwrap_or_default();
    serde_json::from_str::<Value>(&text).is_ok_and(|switch| switch["state"] == "active")
}

/// What a harness has in its settings, such as its `model`.
pub(crate) fn usual(home: &Path, catalog: &Catalog, harness: &str, id: &str) -> Option<String> {
    let grok = harness == "Cursor" && cursor_is_grok(home, catalog);
    let harness = if grok { "Grok" } else { harness };
    let host = HOSTS.iter().find(|host| host.harness == harness)?;
    let setting = settings().find(|setting| setting.id == id)?;
    current(host, setting, &load(host, home, catalog).ok()?).value
}

pub(crate) const CURSOR: &str =
    "Its command line is part of Grok now and follows the settings of Grok.";

/// The shared file, and what every harness has for each setting.
pub fn list(root: &Path, home: &Path, catalog: &Catalog) -> Value {
    let file = path(root);
    let read = File::read(file.clone());
    let exists = read.as_ref().is_ok_and(|file| file.text.is_some());
    let shared = read.and_then(|file| Shared::parse(file.text.as_deref().unwrap_or_default()));
    let (shared, problem) = match shared {
        Ok(shared) => (shared, None),
        Err(error) => (Shared::default(), Some(format!("{error:#}"))),
    };
    let mut hosts = vec![];
    let mut cells = BTreeMap::<&str, BTreeMap<&str, Value>>::new();
    for host in &HOSTS {
        let harness = host.harness;
        let grok = harness == "Cursor" && cursor_is_grok(home, catalog);
        let ready = grok || crate::permissions::ready(home, catalog, harness);
        let docs = (ready && !grok).then(|| load(host, home, catalog));
        let problem = docs.as_ref().and_then(|docs| docs.as_ref().err());
        hosts.push(json!({
            "harness": harness,
            "id": host.id,
            "ready": ready,
            "note": grok.then_some(CURSOR),
            "problem": problem.map(|error| format!("{error:#}")),
        }));
        let Some(Ok(docs)) = docs else { continue };
        let work = Work::new(host, docs.clone(), &shared, |_| true);
        for setting in settings() {
            let values = match setting.kind {
                Kind::Text => vec!["a/b"],
                Kind::Days => vec!["30", FOREVER],
                _ => setting.known(),
            };
            let refused = values.iter().filter_map(|value| {
                let why = way(harness, setting, value, &docs).err()?;
                Some((*value, why))
            });
            let refused = refused.collect::<BTreeMap<_, _>>();
            // It can be missing something, or not go together with another one.
            let why = work
                .left_out
                .iter()
                .find(|(left, ..)| left.id == setting.id);
            let why = why.map(|(.., why)| why);
            let wanted = shared.wanted(harness, setting.id).filter(|_| why.is_none());
            let met = wanted.map(|value| {
                let way = way(harness, setting, value, &docs);
                way.is_ok_and(|way| way.keys.iter().all(|key| docs.meets(key)))
            });
            let mut cell = json!({
                "now": current(host, setting, &docs),
                // Whether it is as the shared file says.
                "met": met,
                "why": why,
            });
            if refused.len() == values.len() {
                cell["none"] = json!(refused.values().next());
            } else if !refused.is_empty() {
                cell["refused"] = json!(refused);
            }
            cells.entry(setting.id).or_default().insert(harness, cell);
        }
    }
    let groups = GROUPS.iter().map(|(name, settings)| {
        let settings = settings.iter().map(|setting| {
            let choices = setting.choices().iter();
            json!({
                "id": setting.id,
                "name": setting.name,
                "about": setting.about,
                "kind": match setting.kind {
                    Kind::Choice(_) => "choice",
                    Kind::Switch => "switch",
                    Kind::Days => "days",
                    Kind::Text => "text",
                },
                "choices": choices.map(|(id, label)| json!({"id": id, "label": label})).collect::<Vec<_>>(),
            })
        });
        json!({"name": name, "settings": settings.collect::<Vec<_>>()})
    });
    json!({
        "file": file,
        "exists": exists,
        "problem": problem,
        "groups": groups.collect::<Vec<_>>(),
        "harnesses": hosts,
        "shared": shared.all,
        "own": shared.own,
        "cells": cells,
    })
}

/// One key can serve two settings. What is left of `new` next to `claimed`,
/// or None when they can't both be.
fn narrow(new: &Put, claimed: &Put) -> Option<Put> {
    let fits = |value: &Value, put: &Put| match put {
        Put::Any(values) => values.contains(value),
        Put::But(not, _) | Put::Not(not) => value != not,
        _ => true,
    };
    match new {
        Put::Any(values) => {
            let left = values.iter().filter(|value| fits(value, claimed));
            let left = left.cloned().collect::<Vec<_>>();
            (!left.is_empty()).then_some(Put::Any(left))
        }
        Put::But(_, value) if !fits(value, claimed) => None,
        Put::Tool(effect) if matches!(claimed, Put::Tool(other) if other != effect) => None,
        _ => Some(new.clone()),
    }
}

/// The settings of one harness while they are brought in line.
struct Work<'a> {
    host: &'static Host,
    start: Docs,
    docs: Docs,
    /// What the settings so far need, so that a later one can't undo it.
    claims: Vec<(Key, &'a Setting, &'a str)>,
    lines: Vec<String>,
    /// What can't be, with the reason.
    left_out: Vec<(&'a Setting, &'a str, Cow<'static, str>)>,
}

impl<'a> Work<'a> {
    /// Bring everything that is `asked` for in line with the shared file.
    fn new(
        host: &'static Host,
        docs: Docs,
        shared: &'a Shared,
        asked: impl Fn(&Setting) -> bool,
    ) -> Self {
        let mut wanted = settings()
            .filter_map(|setting| Some((setting, shared.wanted(host.harness, setting.id)?)))
            .collect::<Vec<_>>();
        // Taking something out comes first. Then what is already in line, so
        // that nothing new can undo it, and approvals before the sandbox: when
        // both can't be, the harness keeps asking.
        wanted.sort_by_key(|(setting, value)| {
            (*value != DEFAULT, asked(setting), setting.id != "approvals")
        });
        let mut work = Self {
            host,
            start: docs.clone(),
            docs,
            claims: vec![],
            lines: vec![],
            left_out: vec![],
        };
        for (setting, value) in wanted {
            let asked = asked(setting);
            if !asked {
                // Keep what is in line that way, and leave the rest alone.
                let held = way(host.harness, setting, value, &work.start);
                let start = &work.start;
                let held = held.is_ok_and(|way| way.keys.iter().all(|key| start.meets(key)));
                if !held {
                    continue;
                }
            }
            if let Err(why) = work.set(setting, value, asked) {
                work.left_out.push((setting, value, why));
            }
        }
        work
    }

    fn set(
        &mut self,
        setting: &'a Setting,
        value: &'a str,
        asked: bool,
    ) -> Result<(), Cow<'static, str>> {
        let harness = self.host.harness;
        let found = way(harness, setting, value, &self.docs)?;
        let mut keys = found.keys;
        for key in &mut keys {
            for (claimed, by, chosen) in &self.claims {
                if claimed.slot != key.slot || claimed.path != key.path {
                    continue;
                }
                key.put = narrow(&key.put, &claimed.put).ok_or_else(|| {
                    format!(
                        "It doesn't go together with {} {}",
                        by.name,
                        by.label(chosen)
                    )
                })?;
            }
        }
        let name = setting.name;
        let label = setting.label(value);
        if keys.iter().all(|key| self.docs.meets(key)) {
            if asked {
                self.lines
                    .push(format!("Already there · {name}: {label}, in {harness}"));
            }
        } else {
            if setting.id == "sandbox" && value == "on" && crate::system::LINUX {
                let here = crate::library::accounts::binary(Path::new("/"), "bwrap").is_some();
                match harness {
                    _ if here => (),
                    "Grok" => {
                        return Err(
                            "Install bubblewrap first. Grok doesn't start without it".into()
                        );
                    }
                    "Claude Code" | "Kiro" | "Gemini CLI" => self.lines.push(format!(
                        "Not ready · {harness} has no sandbox until you install bubblewrap"
                    )),
                    _ => (),
                }
            }
            let was = current(self.host, setting, &self.docs).label;
            let was = was
                .filter(|was| *was != label)
                .map(|was| format!(", was {was}"));
            let mut next = self.docs.clone();
            for key in &keys {
                next.apply(key).map_err(|error| format!("{error:#}"))?;
            }
            self.docs = next;
            self.lines.push(format!(
                "{harness} · {name}: {label}{}",
                was.unwrap_or_default()
            ));
            match (setting.id, value) {
                ("approvals", "all") => self.lines.push(format!(
                    "No questions · {harness} edits files and runs commands without asking you"
                )),
                ("sandbox", "off") => self.lines.push(format!(
                    "No sandbox · Commands in {harness} can change every file that you can"
                )),
                _ => (),
            }
            if let Some(note) = found.note {
                self.lines.push(format!("Note · {note}"));
            }
        }
        let claims = keys.into_iter().map(|key| (key, setting, value));
        self.claims.extend(claims);
        Ok(())
    }
}

/// Plan the change of the shared file and of every harness it is about.
pub fn plan(
    root: &Path,
    home: &Path,
    state: &State,
    changes: &[Change],
    harnesses: &[String],
    all: bool,
) -> Result<Plan> {
    ensure!(all || !changes.is_empty(), "Choose a setting");
    ensure!(changes.len() <= 500, "Change fewer settings at once");
    let shared = File::read(path(root))?;
    let old = shared.text.clone().unwrap_or_default();
    // It has to be right before RigRune can say what a change means.
    let before = Shared::parse(&old).with_context(|| shared.path.display().to_string())?;
    let mut text = old.clone();
    let mut plan = Plan {
        next: state.assignments.clone(),
        ..Default::default()
    };
    for change in changes {
        let setting = Setting::find(&change.setting)
            .with_context(|| format!("There is no setting {}", change.setting))?;
        let value = change.value.as_deref();
        let value = value.map(|value| file::value(setting, value)).transpose()?;
        let harness = change.harness.as_deref();
        ensure!(
            harness.is_some() || !matches!(setting.kind, Kind::Text),
            "Each harness has models of its own. Choose the harness too"
        );
        let next = file::edit(&text, setting, harness, value.as_deref())?;
        if next != text {
            let whose = match harness {
                Some(harness) => format!(" for {harness} only"),
                None => String::new(),
            };
            plan.changes.push(match &value {
                Some(value) => {
                    format!("Config · {}: {}{whose}", setting.name, setting.label(value))
                }
                None => format!("Config · {}: taken out{whose}", setting.name),
            });
            text = next;
        }
    }
    let after = Shared::parse(&text)?;
    let mut texts = vec![];
    let mut written = vec![];
    let mut left_out = vec![];
    for host in HOSTS.iter() {
        let harness = host.harness;
        let named = |change: &Change| change.harness.as_deref() == Some(harness);
        if !harnesses.iter().any(|name| name == harness) && !changes.iter().any(named) {
            continue;
        }
        let own = |setting: &Setting| {
            let own = after.own.get(harness);
            own.is_some_and(|own| own.contains_key(setting.id))
        };
        let asked = |setting: &Setting| {
            all || changes.iter().any(|change| {
                change.setting == setting.id
                    && (named(change) || change.harness.is_none() && !own(setting))
            })
        };
        if !settings().any(|s| asked(s) && after.wanted(harness, s.id).is_some()) {
            continue;
        }
        if harness == "Cursor" && cursor_is_grok(home, &state.catalog) {
            if all || changes.iter().any(named) {
                left_out.push(format!("Cursor. {}", CURSOR.trim_end_matches('.')));
            }
            continue;
        }
        if !crate::permissions::ready(home, &state.catalog, harness) {
            if changes.iter().any(named) {
                left_out.push(format!("{harness}. It isn't set up here"));
            }
            continue;
        }
        let docs = match load(host, home, &state.catalog) {
            Ok(docs) => docs,
            Err(error) => {
                left_out.push(format!("{harness}. {error:#}"));
                continue;
            }
        };
        let mut work = Work::new(host, docs, &after, asked);
        let mut missing = vec![];
        for (setting, value, why) in work.left_out {
            if why == NONE {
                missing.push(setting.name);
                continue;
            }
            let why = why.trim_end_matches('.');
            left_out.push(format!(
                "{}: {}, in {harness}. {why}",
                setting.name,
                setting.label(value)
            ));
        }
        plan.changes.append(&mut work.lines);
        if !missing.is_empty() {
            missing.sort_by_key(|name| settings().position(|setting| setting.name == *name));
            left_out.push(format!(
                "{harness} has no setting for {}",
                missing.join(", ")
            ));
        }
        for (old, new) in work.start.0.into_iter().zip(work.docs.0) {
            for (old, new) in old.files.into_iter().zip(new.files) {
                if old.text == new.text {
                    continue;
                }
                written.push(new.path.display().to_string());
                texts.push(crate::native::rewrite(
                    &mut plan, state, new.path, old.text, new.text,
                )?);
            }
        }
    }
    if text != old {
        texts.push(crate::native::rewrite(
            &mut plan,
            state,
            shared.path,
            shared.text,
            Some(text),
        )?);
    }
    if !written.is_empty() {
        plan.changes.push(format!("Files · {}", written.join(", ")));
    }
    let same = before == after && plan.operations.is_empty();
    if same && !left_out.is_empty() && plan.changes.is_empty() {
        plan.blocked.clone_from(&left_out);
    }
    let left_out = left_out.iter().map(|line| format!("Left out · {line}"));
    plan.changes.extend(left_out);
    plan.review = hash(serde_json::to_vec(&(&plan.changes, &texts, state.version))?);
    Ok(plan)
}

/// What History calls it.
pub fn title(changes: &[Change]) -> String {
    let name = |change: &Change| {
        let setting = Setting::find(&change.setting);
        setting.map_or(change.setting.clone(), |setting| setting.name.to_owned())
    };
    match changes {
        [] => "Bring harnesses in line with the config".into(),
        [change] => {
            let place = match &change.harness {
                Some(harness) => format!(" in {harness}"),
                None => " in every harness".into(),
            };
            let value = change.value.as_ref().map(|value| {
                let setting = Setting::find(&change.setting);
                setting.map_or(value.clone(), |setting| setting.label(value))
            });
            match value {
                Some(value) => format!("Set {} to {value}{place}", name(change)),
                None => format!("Take {} out of the config{place}", name(change)),
            }
        }
        _ => format!("Change {} settings in the config", changes.len()),
    }
}
