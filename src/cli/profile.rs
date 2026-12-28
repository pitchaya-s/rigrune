//! Named sets of what is deployed in Home, and switching between them.
use super::{
    client::*,
    deploy::columns,
    names::{counted, listed, typed},
    review::Consent,
    rows::{self, Answers},
};
use crate::{Request, library::profiles};
use anyhow::{Context, Result, bail, ensure};
use clap::Subcommand;
use serde_json::Value;

#[derive(clap::Args)]
#[command(args_conflicts_with_subcommands = true)]
pub(super) struct Command {
    #[command(subcommand)]
    action: Option<Action>,
    /// Switch to this one. Leave it out to list them
    #[arg(value_name = "PROFILE")]
    name: Option<String>,
    #[command(flatten)]
    answers: Answers,
    #[command(flatten)]
    consent: Consent,
}

#[derive(Subcommand)]
enum Action {
    /// List the profiles, and which one is in use
    List,
    /// Save what is deployed in Home now
    Save {
        /// A new name, or a profile to replace
        #[arg(value_name = "PROFILE")]
        name: String,
        /// Replace a profile without asking
        #[arg(long, short)]
        yes: bool,
    },
    /// Give a profile another name
    Rename {
        /// Its name now
        #[arg(value_name = "PROFILE")]
        name: String,
        /// Its new name
        #[arg(value_name = "NAME")]
        to: String,
    },
    /// Delete a profile. What is deployed stays
    Delete {
        /// Its name
        #[arg(value_name = "PROFILE")]
        name: String,
    },
}

fn all(scan: &Value) -> Result<&Vec<Value>> {
    let list = scan["profiles"].as_array();
    list.context("RigRune on that machine is too old for profiles. Update it first")
}

fn find<'a>(c: &Client, scan: &'a Value, name: &str) -> Result<&'a Value> {
    let list = all(scan)?;
    let same = |p: &&Value| text(&p["name"]).to_lowercase() == name.trim().to_lowercase();
    if let Some(found) = list.iter().find(same) {
        return Ok(found);
    }
    let names = list.iter().map(|p| safe(text(&p["name"])));
    match names.collect::<Vec<_>>() {
        none if none.is_empty() => {
            bail!(c.hint("You have no profiles yet. Save one with rigrune profile save NAME"))
        }
        names => bail!(
            "There is no profile called {name}. You have {}",
            listed(&names)
        ),
    }
}

/// "Frontend and Writing in Codex, Claude Code and 2 more".
fn contents(profile: &Value) -> String {
    let parts = profile["deployments"].as_array().into_iter().flatten();
    let mut groups: Vec<String> = vec![];
    let mut harnesses: Vec<String> = vec![];
    for part in parts {
        for (list, key) in [(&mut groups, "group"), (&mut harnesses, "harness")] {
            let value = safe(text(&part[key]));
            if !list.contains(&value) {
                list.push(value);
            }
        }
    }
    match groups.is_empty() {
        true => "nothing deployed".into(),
        false => format!("{} in {}", listed(&groups), listed(&harnesses)),
    }
}

pub(super) fn run(c: &Client, cmd: Command) -> Result<()> {
    let Some(action) = cmd.action else {
        return match cmd.name {
            Some(name) => switch(c, &name, &cmd.answers, cmd.consent),
            None => list(c),
        };
    };
    match action {
        Action::List => list(c),
        Action::Save { name, yes } => save(c, name, yes),
        Action::Rename { name, to } => {
            let request = profiles::Request::Rename {
                from: name.clone(),
                to: to.clone(),
            };
            let after = c.call(Request::Profile(request))?;
            c.say(&after["profiles"], || {
                format!("Renamed {} to {}", safe(&name), safe(&to))
            })
        }
        Action::Delete { name } => {
            let request = profiles::Request::Delete { name: name.clone() };
            let after = c.call(Request::Profile(request))?;
            c.say(&after["profiles"], || {
                format!("Deleted {}. What is deployed stays", safe(&name))
            })
        }
    }
}

fn list(c: &Client) -> Result<()> {
    let scan = c.call(Request::Scan)?;
    let list = all(&scan)?;
    if !c.words() {
        return c.print(&scan["profiles"]);
    }
    if list.is_empty() {
        return write_line(c.hint(
            "No profiles yet. Save what is deployed in Home now with rigrune profile save NAME",
        ));
    }
    let mut table = vec![];
    for profile in list {
        let state = match (&profile["current"], &profile["changed"]) {
            (Value::Bool(true), _) => "in use".into(),
            (_, Value::Bool(true)) => "in use, changed since".into(),
            _ => {
                let n = profile["rows"].as_array().map_or(0, Vec::len);
                format!("{} away", counted(n, "change"))
            }
        };
        table.push([text(&profile["name"]).to_owned(), contents(profile), state]);
    }
    columns(&table)?;
    if let Some(changed) = list.iter().find(|p| p["changed"] == true) {
        let name = typed(text(&changed["name"]));
        write_line(c.hint(format!(
            "\nKeep what changed with rigrune profile save {name}, or go back with rigrune profile {name}"
        )))?;
    }
    Ok(())
}

fn save(c: &Client, name: String, yes: bool) -> Result<()> {
    let scan = c.call(Request::Scan)?;
    let known = find(c, &scan, &name).ok();
    if let Some(known) = known
        && known["current"] == false
    {
        let name = safe(text(&known["name"]));
        let has = contents(known);
        confirm(
            &format!("{name} exists, with {has}. Replace it with what is deployed now?"),
            yes,
        )?;
    }
    let request = profiles::Request::Save { name: name.clone() };
    let after = c.call(Request::Profile(request))?;
    let saved = find(c, &after, &name)?;
    c.say(saved, || {
        format!("Saved {}: {}", safe(text(&saved["name"])), contents(saved))
    })
}

fn switch(c: &Client, name: &str, answers: &Answers, consent: Consent) -> Result<()> {
    let scan = c.call(Request::Scan)?;
    let profile = find(c, &scan, name)?;
    let name = safe(text(&profile["name"]));
    let rows: Vec<_> = serde_json::from_value(profile["rows"].clone())?;
    if rows.is_empty() {
        ensure!(
            profile["current"] == true,
            "A temporary deployment is in the way of {name}. Switch again when it ends, or remove it"
        );
        return c.say(profile, || format!("{name} is in use already."));
    }
    let saved = all(&scan)?.iter().any(|p| p["current"] == true);
    let deployed = scan["assignments"].as_array().into_iter().flatten();
    let home = deployed
        .filter(|a| a["target"]["project"].is_null())
        .count();
    if c.words() && !saved && home > 0 {
        let how = c.hint(
            "To come back to it, save it first with rigrune profile save NAME, or use rigrune undo afterwards.",
        );
        eprintln!("What is deployed now isn't in a profile. {how}");
    }
    rows::review(c, &scan, rows, answers, None, Some(vec![]), consent)
}
