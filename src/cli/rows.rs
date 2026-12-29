//! Reviews changes to deployments, asks about what is in their way, and
//! applies them.
use super::{
    client::*,
    names::{Names, counted, title},
    review::{self, Consent},
};
use crate::{
    Request, Target,
    deploy::{Action, Existing, batch::Selection},
    library::suggest::Choice,
};
use anyhow::{Context, Result, bail};
use serde_json::Value;

/// What to do with a different version that is already at a destination.
#[derive(clap::Args, Default)]
pub(super) struct Answers {
    /// Replace a different version already there. Takes a name, or "all".
    /// Undo or removal brings it back
    #[arg(long, value_name = "RESOURCE")]
    pub replace: Vec<String>,
    /// Keep a different version already there. Takes a name, or "all"
    #[arg(long, value_name = "RESOURCE")]
    pub keep: Vec<String>,
    /// Don't start new MCP servers once to see whether they work
    #[arg(long)]
    pub no_test: bool,
}

/// `together` sends even one row as a batch, which is how the library notices
/// a switch to another profile. It holds what projects get in the same step.
pub(super) fn review(
    c: &Client,
    scan: &Value,
    mut rows: Vec<Selection>,
    answers: &Answers,
    minutes: Option<u32>,
    together: Option<Vec<Choice>>,
    consent: Consent,
) -> Result<()> {
    let names = Names::new(c, scan);
    let decided = [
        (&answers.replace, Existing::Replace),
        (&answers.keep, Existing::Keep),
    ];
    // Keys from the JSON plan are exact. A name waits for the conflict it fits.
    for (words, answer) in decided {
        for word in words.iter().filter(|word| word.contains('/')) {
            for row in &mut rows {
                row.existing.insert(word.clone(), answer);
            }
        }
    }
    let named = |conflict: &Value| {
        let fits = |word: &String| {
            word == "all"
                || word.eq_ignore_ascii_case(text(&conflict["name"]))
                || word.eq_ignore_ascii_case(title(conflict))
                || names
                    .resource(word)
                    .is_ok_and(|id| conflict["id"] == id.as_str())
        };
        let found = decided
            .iter()
            .find(|(words, _)| words.iter().any(fits))
            .map(|(_, answer)| *answer);
        // One that can't be replaced can only be kept.
        found.filter(|answer| *answer == Existing::Keep || conflict["locked"].is_null())
    };
    let version = scan["version"].as_u64().context("Missing version")?;
    let request = |rows: &[Selection], review: Option<String>| -> Result<Request> {
        let (None, [row]) = (&together, rows) else {
            return Ok(Request::Batch {
                version,
                rows: serde_json::from_value(serde_json::to_value(rows)?)?,
                projects: together.clone().unwrap_or_default(),
                review,
            });
        };
        let (target, existing) = (row.target.clone(), row.existing.clone());
        let (adopt, exclude) = (row.adopt, row.exclude.clone());
        Ok(match row.action {
            Action::Refresh => Request::Refresh {
                target,
                adopt,
                exclude,
                existing,
                review,
            },
            action => Request::Switch {
                minutes,
                target,
                adopt,
                exclude: exclude.unwrap_or_default(),
                existing,
                enable: action == Action::Enable,
                review,
            },
        })
    };
    let plan = loop {
        let plan = c.call(request(&rows, None)?)?;
        let conflicts = plan["conflicts"].as_array().cloned().unwrap_or_default();
        let mut open = vec![];
        let mut answered = false;
        for conflict in &conflicts {
            let target: Target = serde_json::from_value(conflict["target"].clone())?;
            let row = rows
                .iter_mut()
                .find(|row| row.target == target)
                .context("Unexpected conflict")?;
            let key = text(&conflict["key"]).to_owned();
            if row.existing.contains_key(&key) {
                continue;
            }
            let answer = match named(conflict) {
                Some(answer) => answer,
                None if c.words() && !consent.yes => review::choose(conflict, names.home)?,
                None => {
                    open.push(conflict);
                    continue;
                }
            };
            row.existing.insert(key, answer);
            answered = true;
        }
        if answered {
            continue;
        }
        if consent.yes && !open.is_empty() {
            bail!(review::unanswered(&open));
        }
        break plan;
    };
    if let Some(review) = consent.apply {
        return c.print(&c.call(request(&rows, Some(review))?)?);
    }

    // What the projects get comes before the changes to files.
    let library = together.as_ref().filter(|projects| !projects.is_empty());
    let library = library.map(|_| (String::new(), "Your library".into()));
    let places = rows.iter().map(|row| {
        let Target {
            group,
            harness,
            project,
        } = &row.target;
        let path = project.as_ref().map(|path| path.to_string_lossy());
        let line = format!(
            " · {group} · {harness} · {}",
            path.as_deref().unwrap_or(names.home)
        );
        let (verb, to) = match row.action {
            Action::Enable => ("Deploy", "to"),
            Action::Disable => ("Remove", "from"),
            Action::Refresh => ("Update", "for"),
        };
        let place = names.place(path.as_deref());
        (line, format!("{verb} {group} {to} {harness} in {place}"))
    });
    let sections = library.into_iter().chain(places).collect::<Vec<_>>();
    review::finish(c, consent.yes, &plan, &sections, names.home, |review| {
        if !answers.no_test {
            test(c, &plan["servers"], consent.yes)?;
        }
        request(&rows, Some(review))
    })
}

/// Start the servers that a plan adds once, and ask about those that fail.
fn test(c: &Client, servers: &Value, yes: bool) -> Result<()> {
    let count = servers.as_array().map_or(0, Vec::len);
    if count == 0 {
        return Ok(());
    }
    eprintln!("Testing {}…", counted(count, "MCP server"));
    let servers = serde_json::from_value(servers.clone())?;
    let found = match c.call(Request::McpTry {
        servers,
        again: false,
    }) {
        Ok(found) => found,
        Err(error) => {
            eprintln!("Not tested. {}", safe(&error.to_string()));
            return Ok(());
        }
    };
    let failed = found["failed"].as_array().map_or(&[][..], Vec::as_slice);
    if failed.is_empty() {
        return Ok(());
    }
    for server in failed {
        let mut lines = text(&server["reason"]).lines().filter(|l| !l.is_empty());
        let reason = lines.next().unwrap_or_default();
        eprintln!(
            "\n{} doesn't work. {}",
            safe(text(&server["name"])),
            safe(reason)
        );
        lines.for_each(|line| eprintln!("  {}", safe(line)));
    }
    let what = if failed.len() == 1 { "it" } else { "them" };
    if yes {
        eprintln!("\nDeploying {what} anyway.");
        return Ok(());
    }
    confirm_unless(&format!("\nDeploy {what} anyway?"))
}
