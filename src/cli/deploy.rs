//! Put collections in place, and see or take back what was deployed.
use super::{
    client::*,
    names::{Names, counted, title, typed},
    review::{self, Consent},
};
use crate::{
    Request, Target,
    deploy::{Action, Choices, Existing, batch::Selection},
};
use anyhow::{Context, Result, bail, ensure};
use clap::Subcommand;
use serde_json::{Value, json};
use std::{collections::BTreeSet, path::PathBuf};

#[derive(Subcommand)]
pub(super) enum Changes {
    /// Deploy a collection to harnesses, or update or remove it there
    #[command(
        alias = "switch",
        after_help = "Examples:\n  rigrune deploy Frontend codex claude\n  rigrune deploy Frontend codex --project ~/work/shop\n  rigrune deploy --update\n  rigrune deploy Frontend codex --remove"
    )]
    Deploy(Choice),
    /// Teach your agents to use RigRune, with a skill that comes with it
    #[command(
        after_help = "Examples:\n  rigrune teach\n  rigrune teach codex claude\nThe skill explains how to find, install and deploy things and how to start another harness with rigrune run. The harness's own permissions decide what an agent may do without asking. After you update RigRune, run this again."
    )]
    Teach {
        /// Such as codex or claude. Leave it out for all of yours
        #[arg(value_name = "HARNESS", value_delimiter = ',')]
        harnesses: Vec<String>,
        #[command(flatten)]
        consent: Consent,
    },
    /// List what is deployed, and where an update is waiting
    #[command(alias = "assignments")]
    Deployments,
    /// List recent changes, newest first
    History,
    /// Take back the latest change
    #[command(alias = "restore")]
    Undo {
        /// Only if the latest change is this one from `rigrune history --json`
        id: Option<String>,
        /// Undo without asking
        #[arg(long, short)]
        yes: bool,
    },
    /// Check whether a reviewed change was made, by its review token
    Outcome { id: String },
    /// Remove deployments whose time limit has passed on this machine
    Expire,
}

#[derive(clap::Args, Default)]
pub(super) struct Choice {
    /// The collection. Leave it out to update every deployment that needs it
    #[arg(value_name = "COLLECTION", required_unless_present = "update")]
    group: Option<String>,
    /// Such as codex or claude. With --update or --remove, leave it out for
    /// every harness that has the collection
    #[arg(value_name = "HARNESS", value_delimiter = ',')]
    harnesses: Vec<String>,
    #[arg(long, hide = true, value_delimiter = ',')]
    harness: Vec<String>,
    /// Deploy into this project instead of Home. Takes its path or name
    #[arg(long)]
    project: Option<PathBuf>,
    /// Match the collection as it is now
    #[arg(long, alias = "refresh", conflicts_with_all = ["remove", "minutes"])]
    update: bool,
    /// Take the collection out again
    #[arg(long, alias = "disable")]
    remove: bool,
    /// Leave a resource out. Takes its name, path or ID
    #[arg(long, value_name = "RESOURCE")]
    exclude: Vec<String>,
    /// Include what earlier deployments left out
    #[arg(long, conflicts_with_all = ["exclude", "remove"])]
    reset_exclusions: bool,
    /// Replace a different version already there. Takes a name, or "all".
    /// Undo or removal brings it back
    #[arg(long, value_name = "RESOURCE")]
    replace: Vec<String>,
    /// Keep a different version already there. Takes a name, or "all"
    #[arg(long, value_name = "RESOURCE")]
    keep: Vec<String>,
    /// Remove it again after this many minutes
    #[arg(long)]
    minutes: Option<u32>,
    /// Let RigRune manage identical skills that are already there
    #[arg(long)]
    adopt: bool,
    #[command(flatten)]
    consent: Consent,
}

/// Resources a deployment put in place.
fn claimed(assignment: &Value) -> BTreeSet<&str> {
    let claims = assignment["claims"].as_object().into_iter().flatten();
    claims
        .flat_map(|(_, ids)| ids.as_array().into_iter().flatten().map(text))
        .collect()
}

/// Resources its harness reads from elsewhere.
fn provided(assignment: &Value) -> BTreeSet<&str> {
    let provided = assignment["provided"].as_object().into_iter().flatten();
    provided.map(|(id, _)| id.as_str()).collect()
}

fn current(assignment: &Value) -> BTreeSet<&str> {
    &claimed(assignment) | &provided(assignment)
}

fn excluded(assignment: &Value, scan: &Value) -> BTreeSet<String> {
    if let Some(saved) = assignment["excluded"].as_array() {
        return saved.iter().map(|id| text(id).into()).collect();
    }
    let current = current(assignment);
    let members = scan["memberships"][text(&assignment["target"]["group"])].as_object();
    let members = members.into_iter().flatten().map(|(id, _)| id);
    members
        .filter(|id| !current.contains(id.as_str()))
        .cloned()
        .collect()
}

/// Whether an update would change anything.
fn outdated(assignment: &Value, scan: &Value) -> bool {
    let held = current(assignment);
    let left_out = excluded(assignment, scan);
    let members = scan["memberships"][text(&assignment["target"]["group"])].as_object();
    let wanted = members
        .into_iter()
        .flatten()
        .map(|(id, _)| id.as_str())
        .filter(|id| !left_out.contains(*id))
        .collect::<BTreeSet<_>>();
    held != wanted
        // A second copy of a skill read elsewhere goes.
        || !claimed(assignment).is_disjoint(&provided(assignment))
        || ["updates", "changed", "moved"]
            .iter()
            .any(|list| assignment[list].is_array())
}

pub(super) fn run(c: &Client, cmd: Changes) -> Result<()> {
    match cmd {
        Changes::Deploy(choice) => deploy(c, choice),
        Changes::Teach { harnesses, consent } => teach(c, &harnesses, consent),
        Changes::Deployments => deployments(c),
        Changes::History => history(c),
        Changes::Undo { id, yes } => undo(c, id, yes),
        Changes::Outcome { id } => {
            let outcome = c.call(Request::Outcome { id })?;
            c.say(&outcome, || match text(&outcome["status"]) {
                "Unknown" => "No recent change on this machine has this token.".into(),
                status => safe(status),
            })
        }
        Changes::Expire => {
            let after = c.call(Request::Expire)?;
            let left = after["assignments"].as_array().map_or(0, Vec::len);
            c.say(&after, || format!("{} left.", counted(left, "deployment")))
        }
    }
}

fn teach(c: &Client, harnesses: &[String], consent: Consent) -> Result<()> {
    let mut scan = c.call(Request::Scan)?;
    if scan["guide"]["status"] != "current" {
        scan = c.call(Request::Teach)?;
    }
    let guide = &scan["guide"];
    let mut names = enabled(harnesses, &preferences()?)?;
    if harnesses.is_empty() {
        let ready = guide["ready"].as_array().context("Missing harnesses")?;
        names.retain(|name| ready.contains(&json!(name)));
    }
    ensure!(!names.is_empty(), "No harness is set up on {}", c.place());
    let group = guide["group"].as_str().context("Missing collection")?;
    deploy(
        c,
        Choice {
            group: Some(group.into()),
            harnesses: names,
            consent,
            ..Default::default()
        },
    )
}

/// Deploy a collection at home, after its own review.
pub(super) fn start(c: &Client, group: &str, harnesses: Vec<String>) -> Result<()> {
    deploy(
        c,
        Choice {
            group: Some(group.into()),
            harnesses,
            ..Default::default()
        },
    )
}

/// Whether an update waits for any deployment.
pub(super) fn waiting(scan: &Value) -> bool {
    let list = scan["assignments"].as_array().into_iter().flatten();
    list.into_iter().any(|a| outdated(a, scan))
}

fn deploy(c: &Client, choice: Choice) -> Result<()> {
    let scan = c.call(Request::Scan)?;
    let names = Names::new(c, &scan);
    let group = choice.group.as_deref();
    let group = group.map(|name| names.group(name)).transpose()?;
    let project = choice.project.as_deref();
    let project = project.map(|path| names.project(path)).transpose()?;
    let active = scan["assignments"].as_array().into_iter().flatten();
    let active = active
        .filter(|a| {
            let target = &a["target"];
            group.as_ref().is_none_or(|name| target["group"] == **name)
                && (project.is_none() || target["project"].as_str() == project.as_deref())
        })
        .collect::<Vec<_>>();
    let find = |target: &Target| active.iter().find(|a| a["target"] == json!(target));
    let mut targets = vec![];
    match &group {
        Some(group) if !choice.harnesses.is_empty() || !choice.harness.is_empty() => {
            let mut harnesses = BTreeSet::new();
            for word in choice.harnesses.iter().chain(&choice.harness) {
                let harness = tool(word)?.0.to_owned();
                if harnesses.insert(harness.clone()) {
                    targets.push(Target {
                        group: group.clone(),
                        harness,
                        project: project.clone().map(Into::into),
                    });
                }
            }
        }
        _ => {
            let what = group.as_deref().unwrap_or("This");
            ensure!(
                choice.update || choice.remove,
                "Say which harnesses, such as rigrune deploy {} codex. See rigrune harnesses",
                typed(what)
            );
            let place = match &project {
                Some(path) => format!("in {}", names.place(Some(path))),
                None => "anywhere".into(),
            };
            if group.is_some() {
                ensure!(!active.is_empty(), "{what} isn't deployed {place}");
            }
            for assignment in &active {
                if choice.remove || outdated(assignment, &scan) {
                    targets.push(serde_json::from_value(assignment["target"].clone())?);
                }
            }
            if targets.is_empty() {
                return up_to_date(c);
            }
        }
    }
    // Deploying again brings it up to date, if there is anything to do.
    let plain = choice.exclude.is_empty()
        && choice.minutes.is_none()
        && !(choice.update || choice.remove || choice.adopt || choice.reset_exclusions);
    let current = |target: &Target| find(target).is_some_and(|a| !outdated(a, &scan));
    if plain {
        targets.retain(|target| !current(target));
        if targets.is_empty() {
            return up_to_date(c);
        }
    }

    let extra = choice
        .exclude
        .iter()
        .map(|word| {
            let group = group.as_deref().context("--exclude needs a collection")?;
            names.member(word, group)
        })
        .collect::<Result<BTreeSet<_>>>()?;
    let mut rows = vec![];
    for target in targets {
        let deployed = find(&target);
        let action = match deployed {
            _ if choice.remove => Action::Disable,
            _ if choice.update => Action::Refresh,
            // Deploying again brings it up to date.
            Some(_) if choice.minutes.is_none() => Action::Refresh,
            _ => Action::Enable,
        };
        let exclude = match deployed {
            _ if choice.reset_exclusions => Some(BTreeSet::new()),
            Some(assignment) if !extra.is_empty() => {
                let mut all = excluded(assignment, &scan);
                all.extend(extra.iter().cloned());
                Some(all)
            }
            _ => (!extra.is_empty()).then(|| extra.clone()),
        };
        rows.push(Selection {
            target,
            action,
            adopt: choice.adopt,
            exclude,
            existing: Choices::new(),
        });
    }
    ensure!(
        rows.len() == 1 || choice.minutes.is_none(),
        "--minutes works with one harness at a time"
    );

    let answers = [
        (&choice.replace, Existing::Replace),
        (&choice.keep, Existing::Keep),
    ];
    // Keys from the JSON plan are exact. A name waits for the conflict it fits.
    for (words, answer) in answers {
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
        let found = answers
            .iter()
            .find(|(words, _)| words.iter().any(fits))
            .map(|(_, answer)| *answer);
        // One that can't be replaced can only be kept.
        found.filter(|answer| *answer == Existing::Keep || conflict["locked"].is_null())
    };
    let version = scan["version"].as_u64().context("Missing version")?;
    let request = |rows: &[Selection], review: Option<String>| -> Result<Request> {
        let [row] = rows else {
            return Ok(Request::Batch {
                version,
                rows: serde_json::from_value(serde_json::to_value(rows)?)?,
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
                minutes: choice.minutes,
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
                None if c.words() && !choice.consent.yes => review::choose(conflict, names.home)?,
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
        if choice.consent.yes && !open.is_empty() {
            bail!(review::unanswered(&open));
        }
        break plan;
    };
    if let Some(review) = choice.consent.apply {
        return c.print(&c.call(request(&rows, Some(review))?)?);
    }

    let sections = rows
        .iter()
        .map(|row| {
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
        })
        .collect::<Vec<_>>();
    review::finish(
        c,
        choice.consent.yes,
        &plan,
        &sections,
        names.home,
        |review| request(&rows, Some(review)),
    )
}

fn up_to_date(c: &Client) -> Result<()> {
    let plan = json!({"changes": [], "blocked": ["Everything is up to date."]});
    c.say(&plan, || "Everything is up to date.".into())
}

fn deployments(c: &Client) -> Result<()> {
    let scan = c.call(Request::Scan)?;
    let list = &scan["assignments"];
    let rows = list.as_array().context("Missing deployments")?;
    if !c.words() {
        return c.print(list);
    }
    if rows.is_empty() {
        return write_line("Nothing is deployed. Start with rigrune deploy COLLECTION HARNESS");
    }
    let names = Names::new(c, &scan);
    let now = scan["now"].as_u64().unwrap_or_default();
    let mut table = vec![];
    for assignment in rows {
        let target = &assignment["target"];
        let project = target["project"].as_str();
        let missing = scan["missingProjects"].as_array();
        let mut notes = vec![];
        if let Some(until) = assignment["expires"].as_u64() {
            notes.push(match until.saturating_sub(now).div_ceil(60) {
                0 => "expired".into(),
                left => format!("{} left", counted(left as usize, "minute")),
            });
        }
        if missing.is_some_and(|list| list.iter().any(|path| path.as_str() == project)) {
            notes.push("project is gone".into());
        } else if outdated(assignment, &scan) {
            notes.push("update waiting".into());
        }
        table.push([
            text(&target["group"]).to_owned(),
            text(&target["harness"]).to_owned(),
            names.place(project),
            counted(current(assignment).len(), "resource"),
            notes.join(", "),
        ]);
    }
    table.sort();
    columns(&table)?;
    if table.iter().any(|row| row[4].contains("update waiting")) {
        write_line("\nReview an update with rigrune deploy --update")?;
    }
    Ok(())
}

fn history(c: &Client) -> Result<()> {
    let scan = c.call(Request::Scan)?;
    let history = &scan["history"];
    if !c.words() {
        return c.print(history);
    }
    let events = history["events"].as_array().context("Missing history")?;
    if events.is_empty() {
        return write_line("No changes yet.");
    }
    let now = scan["now"].as_u64().unwrap_or_default();
    let table = events
        .iter()
        .map(|event| {
            [
                ago(now, event["time"].as_u64().unwrap_or(now)),
                text(&event["status"]).to_owned(),
                super::names::compact(text(&event["title"]), text(&scan["home"])),
            ]
        })
        .collect::<Vec<_>>();
    columns(&table)?;
    if let Some(title) = history["restore"]["title"].as_str() {
        let title = safe(title);
        write_line(format!("\nrigrune undo takes back the latest: {title}"))?;
    }
    Ok(())
}

pub(super) fn ago(now: u64, time: u64) -> String {
    let age = now.saturating_sub(time);
    let some = |seconds: u64, noun| counted((age / seconds) as usize, noun) + " ago";
    match age {
        0..60 => "just now".into(),
        60..3600 => some(60, "minute"),
        3600..86400 => some(3600, "hour"),
        _ => some(86400, "day"),
    }
}

fn undo(c: &Client, id: Option<String>, yes: bool) -> Result<()> {
    let scan = c.call(Request::Scan)?;
    let latest = &scan["history"]["restore"];
    // An ID shows that someone looked at what it is.
    let (id, yes) = match id {
        Some(id) => (id, true),
        None => (
            latest["id"].as_str().context("Nothing to undo")?.to_owned(),
            yes,
        ),
    };
    let title = safe(text(&latest["title"]));
    confirm(&format!("Undo this change? {title}"), yes)?;
    let after = c.call(Request::Restore { id })?;
    c.say(&after, || format!("Undone: {title}"))
}

/// Left-aligned columns, as wide as what is in them.
pub(super) fn columns<const N: usize>(rows: &[[String; N]]) -> Result<()> {
    let rows = rows.iter().map(|row| row.each_ref().map(|cell| safe(cell)));
    let rows = rows.collect::<Vec<_>>();
    let width = |i: usize| rows.iter().map(|row| row[i].chars().count()).max();
    let widths: [usize; N] = std::array::from_fn(|i| width(i).unwrap_or(0));
    for row in &rows {
        let cells = row.iter().zip(widths);
        let line = cells.map(|(cell, width)| format!("{cell:width$}"));
        write_line(line.collect::<Vec<_>>().join("  ").trim_end())?;
    }
    Ok(())
}

/// Shown after a collection changed that is deployed somewhere.
pub(super) fn reminder(after: &Value, group: &str) -> Option<String> {
    let list = after["assignments"].as_array()?;
    list.iter()
        .any(|a| a["target"]["group"] == group && outdated(a, after))
        .then(|| {
            format!(
                "Update where it's deployed with rigrune deploy {} --update",
                typed(group)
            )
        })
}
