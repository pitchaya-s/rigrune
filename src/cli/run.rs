//! Start a harness with a collection that it has for this run only.
use super::{
    client::*,
    names::{Names, compact, counted, listed},
};
use crate::{Library, Request};
use anyhow::{Result, ensure};
use std::{collections::BTreeSet, ffi::OsString, io::Read};

#[derive(clap::Args)]
pub(super) struct Start {
    /// Such as codex or claude
    harness: String,
    /// A collection or one resource to add. Repeat it for more
    #[arg(long, value_name = "COLLECTION", required = true)]
    with: Vec<String>,
    /// Answer this prompt and exit, instead of opening the harness. Use - to
    /// read it from standard input
    #[arg(long, short)]
    prompt: Option<String>,
    /// Options for the harness itself, after --
    #[arg(last = true)]
    args: Vec<OsString>,
}

/// Arguments that make a harness answer one prompt and exit.
fn headless(harness: &str, args: Vec<OsString>, prompt: &str) -> Vec<OsString> {
    // A prompt that starts with a dash would look like an option.
    let dash = if prompt.starts_with('-') { " " } else { "" };
    let prompt = OsString::from(format!("{dash}{prompt}"));
    let (before, flag): (&[&str], Option<&str>) = match harness {
        "Codex" => (&["exec"], None),
        "Kiro" => (&["chat", "--no-interactive"], None),
        "OpenCode" | "Kilo Code" => (&["run"], None),
        _ => (&[], Some("-p")),
    };
    let mut all = before.iter().map(OsString::from).collect::<Vec<_>>();
    all.extend(args);
    all.extend(flag.map(OsString::from));
    all.push(prompt);
    all
}

pub(super) fn run(c: &Client, start: Start) -> Result<()> {
    ensure!(
        c.host.is_none(),
        "This starts a harness on this computer. Run the command on the other machine instead"
    );
    let harness = tool(&start.harness)?.0;
    let scan = c.call(Request::Scan)?;
    let names = Names::new(c, &scan);
    let mut ids = BTreeSet::new();
    let mut titles = vec![];
    for word in &start.with {
        match names.group(word) {
            Ok(group) => {
                let members = scan["memberships"][&group].as_object();
                ids.extend(members.into_iter().flatten().map(|(id, _)| id.clone()));
                titles.push(group);
            }
            Err(unknown) => {
                let id = names.resource(word).map_err(|_| unknown)?;
                titles.push(names.of(&id));
                ids.insert(id);
            }
        }
    }
    ensure!(!ids.is_empty(), "There is nothing in {}", listed(&titles));
    let prompt = match start.prompt.as_deref() {
        Some("-") => {
            let mut text = String::new();
            std::io::stdin().read_to_string(&mut text)?;
            Some(text.trim().to_owned())
        }
        prompt => prompt.map(str::to_owned),
    };
    ensure!(
        prompt.as_ref().is_none_or(|text| !text.trim().is_empty()),
        "The prompt is empty"
    );
    let run = Library::local()?.prepare(harness, &ids, &titles[0])?;
    eprintln!("{}", summary(harness, &titles, &run.added, run.had));
    for note in &run.notes {
        eprintln!("  {}", safe(&compact(note, text(&scan["home"]))));
    }
    let mut args = run.args.clone();
    match prompt {
        Some(prompt) => args.extend(headless(harness, start.args, &prompt)),
        // Its bare command only prints help.
        None if harness == "Kiro" => {
            args.push("chat".into());
            args.extend(start.args);
        }
        None => args.extend(start.args),
    }
    std::process::exit(run.start(args)?)
}

fn summary(harness: &str, titles: &[String], added: &[(&str, String)], had: usize) -> String {
    let from = safe(&listed(titles));
    if added.is_empty() {
        return format!("{harness} already has everything in {from}");
    }
    let nouns = [
        ("Skill", "skill"),
        ("Agent", "agent"),
        ("Command", "command"),
        ("MCP", "MCP server"),
        ("Hook", "hook"),
        ("Rule", "rule"),
        ("Instructions", "instruction file"),
    ];
    let parts = nouns.iter().filter_map(|(kind, noun)| {
        let n = added.iter().filter(|(k, _)| k == kind).count();
        (n > 0).then(|| counted(n, noun))
    });
    let parts = parts.collect::<Vec<_>>();
    let parts = match parts.split_last() {
        Some((last, first)) if !first.is_empty() => format!("{} and {last}", first.join(", ")),
        _ => parts.concat(),
    };
    let mut line = format!("{harness} has {parts} from {from} for this run");
    if had > 0 {
        line += &format!(", and had {had} already");
    }
    line
}
