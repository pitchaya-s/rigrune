//! Commands that harnesses may not run, or have to ask about first.
use super::{
    client::*,
    review::{self, Consent},
};
use crate::{
    Request,
    permissions::{self, Change, Decision},
};
use anyhow::{Result, ensure};
use clap::Subcommand;
use serde_json::Value;

#[derive(clap::Args)]
pub(super) struct Command {
    #[command(subcommand)]
    action: Option<Action>,
}

#[derive(Subcommand)]
enum Action {
    /// Stop harnesses from running a command
    Block(Rule),
    /// Have harnesses ask before they run a command
    Ask(Rule),
    /// List risky commands that agents ran in the last 30 days
    Ran {
        /// Such as codex or claude. Leave it out for all of yours
        #[arg(value_name = "HARNESS", value_delimiter = ',')]
        harnesses: Vec<String>,
        /// List every command, not only the risky ones
        #[arg(long)]
        all: bool,
    },
    /// Take a rule out again
    Remove(Rule),
    /// Give other harnesses the rules that one of them has
    Copy {
        /// The harness that has the rules, such as claude
        #[arg(value_name = "FROM")]
        reader: String,
        /// The ones to give them to. Leave it out for all of yours
        #[arg(value_name = "HARNESS", value_delimiter = ',')]
        harnesses: Vec<String>,
        #[command(flatten)]
        consent: Consent,
    },
}

#[derive(clap::Args)]
struct Rule {
    /// The first words of the command, in quotes, such as "git push"
    #[arg(value_name = "COMMAND")]
    command: String,
    /// Such as codex or claude. Leave it out for all of yours
    #[arg(value_name = "HARNESS", value_delimiter = ',')]
    harnesses: Vec<String>,
    #[command(flatten)]
    consent: Consent,
}

pub(super) fn run(c: &Client, command: Command) -> Result<()> {
    if let Some(Action::Ran { harnesses, all }) = &command.action {
        return ran(c, harnesses, *all);
    }
    let found = c.call(Request::Permissions(permissions::Request::List {
        commands: vec![],
    }))?;
    let (rule, decision) = match command.action {
        None | Some(Action::Ran { .. }) => return show(c, &found),
        Some(Action::Block(rule)) => (rule, Some(Decision::Block)),
        Some(Action::Ask(rule)) => (rule, Some(Decision::Ask)),
        Some(Action::Remove(rule)) => (rule, None),
        Some(Action::Copy {
            reader,
            harnesses,
            consent,
        }) => return copy(c, &found, &reader, &harnesses, consent),
    };
    let Rule {
        command,
        harnesses,
        consent,
    } = rule;
    let command = command.split_whitespace().collect::<Vec<_>>().join(" ");
    let to = if decision.is_none() && harnesses.is_empty() {
        let rules = rules(&found).filter(|(name, ..)| *name == command);
        rules.map(|(_, harness, _)| harness.to_owned()).collect()
    } else {
        targets(&found, &harnesses).map_err(|error| match command.contains(' ') {
            true => error,
            false => error.context(format!(
                "Put a command with several words in quotes: rigrune permissions block \"{command} {}\"",
                harnesses[0]
            )),
        })?
    };
    ensure!(
        !to.is_empty() || decision.is_some(),
        "No harness has a rule for {command}. See them with rigrune permissions"
    );
    let changes = to.into_iter().map(|harness| Change {
        command: command.clone(),
        harness,
        decision,
    });
    set(c, consent, changes.collect())
}

fn set(c: &Client, consent: Consent, changes: Vec<Change>) -> Result<()> {
    ensure!(
        !changes.is_empty(),
        "None of your harnesses is set up on {}",
        c.place()
    );
    let heading = permissions::title(&changes);
    review::run(c, consent, &heading, |review| {
        Request::Permissions(permissions::Request::Set {
            changes: changes.clone(),
            review,
        })
    })
}

/// The harnesses someone named, or else those in use that are set up here.
fn targets(found: &Value, named: &[String]) -> Result<Vec<String>> {
    let mut names = enabled(named, &preferences()?)?;
    if named.is_empty() {
        let ready = |name: &String| {
            let hosts = found["harnesses"].as_array().into_iter().flatten();
            hosts
                .filter(|host| host["ready"] == true)
                .any(|host| host["harness"] == *name)
        };
        names.retain(ready);
    }
    Ok(names)
}

/// Every rule as (command, harness, decision), without what a wider one adds.
fn rules(found: &Value) -> impl Iterator<Item = (&str, &str, &Value)> {
    let rules = found["rules"].as_array().into_iter().flatten();
    rules.flat_map(|rule| {
        let cells = rule["harnesses"].as_object().into_iter().flatten();
        cells
            .filter(|(_, cell)| cell["by"].is_null())
            .map(|(harness, cell)| (text(&rule["command"]), harness.as_str(), &cell["decision"]))
    })
}

fn copy(c: &Client, found: &Value, from: &str, named: &[String], consent: Consent) -> Result<()> {
    let from = tool(from)?.0;
    let to = targets(found, named)?;
    let mut changes = vec![];
    for (command, harness, decision) in rules(found).filter(|(_, harness, _)| *harness == from) {
        for other in to.iter().filter(|other| *other != harness) {
            changes.push(Change {
                command: command.into(),
                harness: other.clone(),
                decision: serde_json::from_value(decision.clone())?,
            });
        }
    }
    ensure!(!changes.is_empty(), "There is nothing to copy from {from}");
    set(c, consent, changes)
}

fn ran(c: &Client, named: &[String], all: bool) -> Result<()> {
    let found = c.call(Request::Commands {
        harnesses: Some(enabled(named, &preferences()?)?),
    })?;
    if !c.words() {
        return c.print(&found);
    }
    let mut rows = vec![];
    let mut open = None;
    let commands = found["commands"].as_array().into_iter().flatten();
    for command in commands.filter(|command| all || !command["why"].is_null()) {
        let start = text(&command["command"]);
        let cells = command["harnesses"].as_object().into_iter().flatten();
        let mut used = vec![];
        for (harness, cell) in cells {
            let rule = match text(&cell["decision"]) {
                "block" => " (blocked)",
                "ask" => " (asks first)",
                _ => {
                    open = open.or((!command["why"].is_null()).then_some(start));
                    ""
                }
            };
            used.push(format!("{harness}{rule}"));
        }
        let count = command["count"].as_u64().unwrap_or_default();
        // A program can have a very long path.
        let mut name = start.chars().take(48).collect::<String>();
        if name.len() < start.len() {
            name.push('…');
        }
        rows.push([
            name,
            text(&command["why"]).to_owned(),
            format!("{count}\u{d7}"),
            used.join(", "),
        ]);
    }
    if rows.is_empty() {
        return write_line(format!(
            "No {}commands in the session logs of the last {} days.",
            if all { "" } else { "risky " },
            found["days"]
        ));
    }
    super::deploy::columns(&rows)?;
    if let Some(command) = open {
        let command = super::names::typed(command);
        write_line(c.hint(format!(
            "\nHave your harnesses ask before one with rigrune permissions ask {command}, or stop it with rigrune permissions block {command}"
        )))?;
    }
    Ok(())
}

fn show(c: &Client, found: &Value) -> Result<()> {
    if !c.words() {
        return c.print(found);
    }
    let mut rows = vec![];
    for rule in found["rules"].as_array().into_iter().flatten() {
        let mut command = match text(&rule["command"]) {
            "" => "every command".to_owned(),
            command => command.to_owned(),
        };
        for (decision, name) in [("block", "Blocked in"), ("ask", "Asks first in")] {
            let cells = rule["harnesses"].as_object().into_iter().flatten();
            let harnesses = cells
                .filter(|(_, cell)| cell["decision"] == decision)
                .map(|(harness, _)| harness.clone())
                .collect::<Vec<_>>();
            if !harnesses.is_empty() {
                let command = std::mem::take(&mut command);
                rows.push([command, name.to_owned(), harnesses.join(", ")]);
            }
        }
    }
    if rows.is_empty() {
        write_line(c.hint(format!(
            "No rules on {}. Add one with rigrune permissions block \"git push\"",
            c.place()
        )))?;
    }
    super::deploy::columns(&rows)?;
    for host in found["harnesses"].as_array().into_iter().flatten() {
        if let Some(problem) = host["problem"].as_str() {
            eprintln!(
                "Can't read the rules of {}. {}",
                text(&host["harness"]),
                safe(problem)
            );
        }
    }
    Ok(())
}
