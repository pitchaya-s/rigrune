//! What a shell offers for Tab. The shell asks this program each time, so it
//! offers the collections, resources and projects that exist right now.
use super::{
    client::{safe, text},
    names::title,
};
use crate::library::{Library, Request, accounts::TOOLS};
use anyhow::{Context, Result};
use clap_complete::{
    CompleteEnv,
    engine::{ArgValueCandidates, CompletionCandidate as Candidate},
    env::Shells,
};
use serde_json::Value;
use std::{collections::BTreeMap, path::Path};

/// Set by the script from `rigrune completions`, never by a person.
const REQUEST: &str = "RIGRUNE_COMPLETE";

/// Answer a shell that wants completions, and exit. Does nothing otherwise.
pub(super) fn answer() {
    let factory = || completed(super::command(), "");
    CompleteEnv::with_factory(factory).var(REQUEST).complete();
}

pub(super) fn script(shell: &str) -> Result<()> {
    let shells = Shells::builtins();
    let shell = shells.completer(shell).context("Unknown shell")?;
    let mut script = vec![];
    shell.write_registration(REQUEST, "rigrune", "rigrune", "rigrune", &mut script)?;
    super::client::write_line(String::from_utf8(script)?.trim_end())
}

/// Say what fits each argument. They follow a few naming rules, so a new
/// command gets this without doing anything.
fn completed(command: clap::Command, parent: &str) -> clap::Command {
    let name = command.get_name().to_owned();
    let on_collection = parent == "collection" && name != "create";
    command
        .mut_args(|arg| {
            let value = arg.get_value_names().and_then(|names| names.first());
            let candidates = match (arg.get_id().as_str(), value.map(|name| name.as_str())) {
                (_, Some("COLLECTION")) | ("group", _) => collections,
                ("name", _) if on_collection => collections,
                (_, Some("SERVER")) => servers,
                (_, Some("RESOURCE")) => resources,
                ("harness" | "harnesses" | "reader", _) => harnesses,
                ("project" | "location", _) => projects,
                ("ssh", _) => machines,
                ("setting", _) => options,
                ("value", _) if parent == "config" => values,
                (_, Some("SETTING")) => settings,
                (_, Some("NOTE")) => notes,
                (_, Some("PROFILE")) => profiles,
                (_, Some("REPOSITORY")) if name == "disconnect" => repositories,
                ("filter", _) => filters,
                _ => return arg,
            };
            arg.add(ArgValueCandidates::new(candidates))
        })
        .mut_subcommands(|command| completed(command, &name))
}

/// There is nobody to show an error to.
fn scan() -> Value {
    let scan = Library::local().and_then(|library| library.execute(Request::Scan));
    scan.unwrap_or_default()
}

fn strings(list: &Value) -> Vec<Candidate> {
    let list = list.as_array().into_iter().flatten();
    list.map(|name| Candidate::new(safe(text(name)))).collect()
}

fn settings() -> Vec<Candidate> {
    let settings = super::preferences::keys();
    settings
        .map(|(key, about)| Candidate::new(key).help(Some(about.into())))
        .collect()
}

/// The settings of the config for every harness.
fn options() -> Vec<Candidate> {
    let (names, _) = crate::config::words();
    let names = names.into_iter();
    names
        .map(|(name, about)| Candidate::new(name).help(Some(about.into())))
        .collect()
}

fn values() -> Vec<Candidate> {
    let (_, values) = crate::config::words();
    values.into_iter().map(Candidate::new).collect()
}

fn collections() -> Vec<Candidate> {
    strings(&scan()["catalog"]["groups"])
}

fn profiles() -> Vec<Candidate> {
    let scan = scan();
    let profiles = scan["profiles"].as_array().into_iter().flatten();
    profiles
        .map(|profile| Candidate::new(safe(text(&profile["name"]))))
        .collect()
}

fn filters() -> Vec<Candidate> {
    let scan = scan();
    let filters = scan["catalog"]["filters"].as_object().into_iter().flatten();
    filters
        .map(|(name, _)| Candidate::new(safe(name)))
        .collect()
}

fn resources() -> Vec<Candidate> {
    items(|_| true)
}

fn servers() -> Vec<Candidate> {
    items(|item| item["kind"] == "MCP")
}

/// By name, or by path when several have the same name.
fn items(fits: fn(&Value) -> bool) -> Vec<Candidate> {
    let scan = scan();
    let items = scan["inventory"]["items"].as_array().into_iter().flatten();
    let items = items.filter(|item| fits(item)).collect::<Vec<_>>();
    let mut named = BTreeMap::new();
    for item in &items {
        *named.entry(title(item).to_lowercase()).or_insert(0) += 1;
    }
    let candidates = items.iter().map(|item| {
        let name = title(item);
        let alone = named[&name.to_lowercase()] == 1;
        let path = super::names::short(text(&item["id"]), text(&scan["home"]));
        let (word, about) = if alone {
            (name, &*path)
        } else {
            (&*path, name)
        };
        let about = format!("{}, {}", text(&item["kind"]), about);
        Candidate::new(safe(word)).help(Some(safe(&about).into()))
    });
    candidates.collect()
}

/// By the shortest end of the path that only one project has.
fn projects() -> Vec<Candidate> {
    let scan = scan();
    let projects = scan["catalog"]["projects"].as_array();
    let projects = projects.into_iter().flatten().map(text).collect::<Vec<_>>();
    let candidates = projects.iter().map(|project| {
        let path = Path::new(project);
        let parts = path.iter().collect::<Vec<_>>();
        let ends = (1..parts.len()).map(|n| {
            parts[parts.len() - n..]
                .iter()
                .collect::<std::path::PathBuf>()
        });
        let alone = |end: &std::path::PathBuf| {
            projects
                .iter()
                .filter(|other| Path::new(other).ends_with(end))
                .count()
                == 1
        };
        let word = ends
            .into_iter()
            .find(alone)
            .unwrap_or_else(|| path.to_owned());
        let about = super::names::short(project, text(&scan["home"]));
        Candidate::new(safe(&word.to_string_lossy())).help(Some(safe(&about).into()))
    });
    candidates.collect()
}

fn notes() -> Vec<Candidate> {
    let request = Request::Memory(crate::memory::Request::List);
    let found = Library::local().and_then(|library| library.execute(request));
    let names = super::memory::names(&found.unwrap_or_default()).into_iter();
    names
        .map(|(name, about)| Candidate::new(safe(&name)).help(Some(safe(&about).into())))
        .collect()
}

fn harnesses() -> Vec<Candidate> {
    let candidates = TOOLS.iter().map(|(name, command)| {
        let word = match name.contains(' ') {
            true => (*command).to_owned(),
            false => name.to_lowercase(),
        };
        Candidate::new(word).help(Some((*name).into()))
    });
    candidates.collect()
}

fn repositories() -> Vec<Candidate> {
    let known = Library::local().map(|library| super::sync::known(&library));
    let known = known.unwrap_or_default().into_iter();
    known.map(|name| Candidate::new(safe(&name))).collect()
}

fn machines() -> Vec<Candidate> {
    let saved = super::client::preferences().unwrap_or_default();
    let machines = saved["machines"].as_array().into_iter().flatten();
    machines
        .map(|machine| Candidate::new(safe(text(&machine["alias"]))))
        .collect()
}
