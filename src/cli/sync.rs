//! Keep collections the same on several computers through a Git repository.
use super::{
    client::*,
    deploy::{self, columns},
    names::{Names, counted, listed, title, typed},
    review::{self, Consent},
};
use crate::{
    Request,
    library::sync::{Request as Sync, Side},
};
use anyhow::{Context, Result, bail, ensure};
use clap::Subcommand;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::IsTerminal,
    sync::mpsc,
    thread,
    time::Duration,
};

#[derive(clap::Args)]
#[command(args_conflicts_with_subcommands = true)]
pub(super) struct Command {
    #[command(subcommand)]
    action: Option<Action>,
    #[command(flatten)]
    answers: Answers,
}

#[derive(clap::Args, Default)]
struct Answers {
    /// Where both sides changed a resource, keep the version on this
    /// computer. Takes a name, or "all"
    #[arg(long, value_name = "RESOURCE")]
    keep: Vec<String>,
    /// Where both sides changed a resource, take the repository's version.
    /// Takes a name, or "all"
    #[arg(long, value_name = "RESOURCE")]
    replace: Vec<String>,
    #[command(flatten)]
    consent: Consent,
}

#[derive(Subcommand)]
enum Action {
    /// Connect a Git repository, and sync with it
    ///
    /// Everything in the repository comes to this computer. Name the
    /// collections to send. An empty repository gets all of them.
    #[command(
        after_help = "Examples:\n  rigrune sync connect me/agent-setup\n  rigrune sync connect git@github.com:team/skills.git Frontend Review\n  rigrune sync connect team/skills --receive-only\n  rigrune sync connect me/agent-setup --memory"
    )]
    Connect {
        /// OWNER/NAME on GitHub, or any address Git can use
        #[arg(value_name = "REPOSITORY")]
        repository: String,
        #[arg(value_name = "COLLECTION")]
        collections: Vec<String>,
        /// Send every collection, new ones too
        #[arg(long, conflicts_with = "collections")]
        all: bool,
        /// Get changes, and send none
        #[arg(long, conflicts_with_all = ["collections", "all"])]
        receive_only: bool,
        /// Don't tell the other computers where collections are deployed
        #[arg(long)]
        no_deployments: bool,
        /// Sync the notes Claude Code keeps in your projects too. They can say
        /// private things
        #[arg(long, overrides_with = "no_memory")]
        memory: bool,
        /// Stop syncing those notes
        #[arg(long)]
        no_memory: bool,
        /// Sync the config for every harness too. On when all collections sync
        #[arg(long, overrides_with = "no_config")]
        config: bool,
        /// Keep the config on this computer
        #[arg(long)]
        no_config: bool,
        #[command(flatten)]
        answers: Answers,
    },
    /// List the connected repositories
    List,
    /// Stop syncing with a repository. Nothing is deleted on either side
    Disconnect {
        #[arg(value_name = "REPOSITORY")]
        repository: String,
    },
}

fn call(c: &Client, request: Sync) -> Result<Value> {
    c.call(Request::Sync(request))
}

/// Do something that a large library makes slow, and say so when it is.
fn slowly(c: &Client, doing: &str, request: Sync) -> Result<Value> {
    let live = c.words() && std::io::stderr().is_terminal();
    let (done, waiting) = mpsc::channel::<()>();
    thread::scope(|scope| {
        scope.spawn(move || {
            let slow = waiting.recv_timeout(Duration::from_secs(2));
            if live && slow == Err(mpsc::RecvTimeoutError::Timeout) {
                eprint!("{doing} The first time can take several minutes…");
                let _ = waiting.recv();
                eprint!("\r\x1b[K");
            }
        });
        let result = call(c, request);
        drop(done);
        result
    })
}

fn repositories(c: &Client) -> Result<Vec<Value>> {
    let found = call(c, Sync::List)?["repositories"].take();
    Ok(serde_json::from_value(found)?)
}

/// Connected repositories, as someone would type them.
pub(super) fn known(library: &crate::Library) -> Vec<String> {
    let found = library.execute(Request::Sync(Sync::List));
    let found = found.unwrap_or_default()["repositories"].take();
    let found = found.as_array().into_iter().flatten();
    found.map(|r| text(&r["name"]).to_owned()).collect()
}

pub(super) fn run(c: &Client, command: Command) -> Result<()> {
    match command.action {
        None => {
            let all = repositories(c)?;
            if all.is_empty() {
                return c.say(&json!([]), || {
                    "No repository is connected.\nMake an empty private one, then run rigrune sync connect OWNER/NAME".into()
                });
            }
            ensure!(
                all.len() == 1 || command.answers.consent.apply.is_none(),
                "--apply works with one repository"
            );
            for repository in &all {
                sync(c, repository, &command.answers)?;
            }
            Ok(())
        }
        Some(Action::List) => {
            let all = repositories(c)?;
            if c.words() {
                list(&all)
            } else {
                c.print(&json!(all))
            }
        }
        Some(Action::Disconnect { repository }) => {
            let all = repositories(c)?;
            let found = all.iter().find(|r| {
                [&r["url"], &r["name"]]
                    .iter()
                    .any(|v| text(v) == repository)
            });
            let url = found.map_or(repository, |r| text(&r["url"]).to_owned());
            let left = call(c, Sync::Disconnect { url })?;
            c.say(&left, || {
                "Disconnected. Your collections stay here and in the repository.".into()
            })
        }
        Some(Action::Connect {
            repository,
            collections,
            all,
            receive_only,
            no_deployments,
            memory,
            no_memory,
            config,
            no_config,
            answers,
        }) => {
            let scan = c.call(Request::Scan)?;
            let names = Names::new(c, &scan);
            let collections = collections.iter().map(|name| names.group(name));
            let collections = collections.collect::<Result<BTreeSet<_>>>()?;
            let before = repositories(c)?;
            let connect = |all: bool| {
                let found = call(
                    c,
                    Sync::Connect {
                        url: repository.clone(),
                        all,
                        collections: collections.clone(),
                        send: !receive_only,
                        deployments: !no_deployments,
                        memory: (memory || no_memory).then_some(memory),
                        config: (config || no_config).then_some(config),
                    },
                )?;
                // An address can be written in several ways. The new one is it.
                let (url, new) = (text(&found["connected"]), found["new"] == true);
                let found = found["repositories"].as_array().into_iter().flatten();
                let mut found = found.filter(|r| r["url"] == url);
                let found = found.next().cloned().context("Missing repository")?;
                Ok::<_, anyhow::Error>((found, new))
            };
            let (mut found, new) = connect(all)?;
            ensure!(
                !memory || found["memory"] == true,
                "The RigRune there doesn't sync notes yet. Update it first"
            );
            ensure!(
                !config || found["config"] == true,
                "The RigRune there doesn't sync the config yet. Update it first"
            );
            let known = before.iter().any(|r| r["url"] == found["url"]);
            if new && !known && !receive_only && !all && collections.is_empty() {
                found = connect(true)?.0;
                if c.words() {
                    write_line(
                        "The repository is empty, so all your collections go into it. To send only some, name them after the address.",
                    )?;
                }
            }
            let done = sync(c, &found, &answers);
            if done.is_err() && !known {
                let url = text(&found["url"]).to_owned();
                let now = repositories(c).unwrap_or_default();
                let now = now.iter().find(|r| r["url"] == *url);
                // Nothing went either way, so nothing is left behind.
                if now.is_some_and(|r| r["started"] == false) {
                    let _ = call(c, Sync::Disconnect { url });
                }
            }
            done
        }
    }
}

/// What a repository gets.
fn what(repository: &Value, names: &[String]) -> String {
    let more = [("memory", "notes"), ("config", "config")];
    let more = more.iter().filter(|(field, _)| repository[field] == true);
    let more = more.map(|(_, name)| (*name).to_owned()).collect::<Vec<_>>();
    let names = match repository["all"] == true {
        true => "All collections".into(),
        false => listed(names),
    };
    match (names.is_empty(), more.is_empty()) {
        (_, true) => names,
        (true, false) => format!("Only {}", listed(&more)),
        (false, false) => format!("{names}, with {}", listed(&more)),
    }
}

fn list(all: &[Value]) -> Result<()> {
    if all.is_empty() {
        return write_line("No repository is connected.");
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_secs();
    let rows = all.iter().map(|r| {
        let names = r["collections"].as_array().into_iter().flatten();
        let names = names.map(|n| safe(text(n))).collect::<Vec<_>>();
        [
            text(&r["name"]).to_owned(),
            what(r, &names),
            match r["send"] == true {
                true => String::new(),
                false => "receive only".into(),
            },
            r["synced"]
                .as_u64()
                .map_or("never synced".into(), |time| deploy::ago(now, time)),
        ]
    });
    columns(&rows.collect::<Vec<_>>())
}

fn sync(c: &Client, repository: &Value, answers: &Answers) -> Result<()> {
    let url = text(&repository["url"]).to_owned();
    let name = safe(text(&repository["name"]));
    let mut choices = BTreeMap::<String, Side>::new();
    let consent = &answers.consent;
    let plan = loop {
        let plan = slowly(
            c,
            &format!("Checking {name}."),
            Sync::Check {
                url: url.clone(),
                choices: choices.clone(),
            },
        )?;
        let conflicts = plan["conflicts"].as_array().cloned().unwrap_or_default();
        let mut open = vec![];
        let mut answered = false;
        for conflict in &conflicts {
            let fits = |words: &[String]| {
                let fits = |word: &String| {
                    word == "all"
                        || word.eq_ignore_ascii_case(title(conflict))
                        || word == text(&conflict["key"])
                };
                words.iter().any(fits)
            };
            let side = if fits(&answers.keep) {
                Side::Here
            } else if fits(&answers.replace) {
                Side::Repository
            } else if c.words() && !consent.yes {
                choose(conflict)?
            } else {
                open.push(conflict);
                continue;
            };
            choices.insert(text(&conflict["key"]).into(), side);
            answered = true;
        }
        if answered {
            continue;
        }
        if consent.yes && !open.is_empty() {
            let names = open.iter().map(|c| safe(title(c))).collect::<Vec<_>>();
            bail!(
                "{} changed both here and in the repository. Choose with --keep NAME or --replace NAME, or \"all\"",
                listed(&names)
            );
        }
        break plan;
    };
    if plan["upToDate"] == true {
        if !c.words() {
            return c.print(&plan);
        }
        notes(&plan)?;
        return write_line(format!("{name} is up to date."));
    }
    if !c.words() && !consent.yes && consent.apply.is_none() {
        return c.print(&plan);
    }
    if c.words() && consent.apply.is_none() {
        show(&name, &plan)?;
        if !consent.yes {
            ask(&plan)?;
        }
    }
    let review = consent.apply.clone();
    let mut done = slowly(
        c,
        &format!("Syncing with {name}."),
        Sync::Apply {
            url,
            choices,
            review: review.unwrap_or_else(|| text(&plan["review"]).into()),
        },
    )?;
    let after = done["snapshot"].take();
    if !c.words() {
        done.as_object_mut().map(|d| d.remove("snapshot"));
        c.print(&done)?;
    }
    if let Some(problem) = done["problem"].as_str() {
        bail!(
            "This computer has the repository's changes, but yours didn't get there. {}",
            safe(problem)
        );
    }
    if !c.words() {
        return Ok(());
    }
    let count = |side: &str| plan[side].as_array().map_or(0, Vec::len);
    write_line(match (count("incoming"), count("outgoing")) {
        (0, sent) => format!("Sent {}.", counted(sent, "change")),
        (got, 0) => format!("Got {}.", counted(got, "change")),
        (got, sent) => format!("Got {} and sent {sent}.", counted(got, "change")),
    })?;
    let mut got = plan["incoming"].as_array().into_iter().flatten();
    if got.any(|row| row["kind"] == "Config") {
        write_line(
            c.hint("The config changed. Write it to your harnesses with rigrune config apply"),
        )?;
    }
    follow_up(c, &done["suggested"], &after, consent.yes)
}

/// Deployments that other computers have, and ones here that fell behind.
fn follow_up(c: &Client, suggested: &Value, after: &Value, yes: bool) -> Result<()> {
    let mut wanted = BTreeMap::<&str, Vec<String>>::new();
    for row in suggested.as_array().into_iter().flatten() {
        let tools = wanted.entry(text(&row["group"])).or_default();
        tools.push(text(&row["harness"]).into());
    }
    for (group, tools) in wanted {
        let shown = safe(group);
        let place = listed(&tools);
        if yes {
            let tools = tools.iter().map(|t| typed(t)).collect::<Vec<_>>();
            write_line(format!(
                "{shown} is in {place} on another computer. To deploy it here too, run rigrune deploy {} {}",
                typed(group),
                tools.join(" ")
            ))?;
            continue;
        }
        let question =
            format!("\n{shown} is in {place} on another computer. Deploy it here too? [y/N] ");
        if agreed(&prompt(&question)?) {
            deploy::start(
                c,
                group,
                tools,
                None,
                Default::default(),
                Consent::default(),
            )?;
        }
    }
    if deploy::waiting(after) {
        write_line("Bring deployments up to date with rigrune deploy --update")?;
    }
    Ok(())
}

fn agreed(answer: &str) -> bool {
    matches!(answer.trim().to_lowercase().as_str(), "y" | "yes")
}

fn ask(plan: &Value) -> Result<()> {
    loop {
        let answer = prompt("Sync this? [y/N, or d to see what differs] ")?;
        if answer.trim().eq_ignore_ascii_case("d") {
            let mut hidden = 0;
            for (side, heading) in [("incoming", "From"), ("outgoing", "To")] {
                for row in plan[side].as_array().into_iter().flatten() {
                    hidden += usize::from(row["omitted"].is_u64() && row["change"] != "remove");
                    if row["files"].as_array().is_some_and(|f| !f.is_empty()) {
                        eprintln!("\n{heading} the repository: {}", safe(title(row)));
                        review::differences(&row["files"]);
                    }
                }
            }
            if hidden > 0 {
                eprintln!(
                    "\nThe files of {} more are too much to show here.",
                    counted(hidden, "resource")
                );
            }
            continue;
        }
        ensure!(agreed(&answer), "Cancelled");
        return Ok(());
    }
}

fn choose(conflict: &Value) -> Result<Side> {
    let name = safe(title(conflict));
    let kind = kind(conflict);
    let [here, there] = ["here", "repository"].map(|side| conflict[side] == true);
    let options = match (here, there) {
        (true, false) => {
            eprintln!("\nThe {kind} {name} changed here, and was taken out of the repository.");
            "Keep it (k), take it out here too (r), or see it (d): "
        }
        (false, true) => {
            eprintln!("\nThe {kind} {name} was taken out here, and changed in the repository.");
            "Leave it out (k), get it back (r), or see it (d): "
        }
        _ => {
            eprintln!("\nThe {kind} {name} changed both here and in the repository.");
            "Keep the version here (k), take the repository's (r), or see what differs (d): "
        }
    };
    loop {
        match prompt(options)?.trim().to_lowercase().as_str() {
            "k" | "keep" => return Ok(Side::Here),
            "r" | "replace" => return Ok(Side::Repository),
            "d" | "diff" if conflict["omitted"].is_u64() => {
                eprintln!("Its files are too much to show here.");
            }
            "d" | "diff" => review::differences(&conflict["files"]),
            _ => {}
        }
    }
}

fn kind(row: &Value) -> String {
    match text(&row["kind"]) {
        "MCP" => "MCP server".into(),
        kind => kind.to_lowercase(),
    }
}

/// How many changes a terminal shows. The first sync has everything in it.
const MOST: usize = 200;

fn more(rows: usize) -> Result<()> {
    match rows.saturating_sub(MOST) {
        0 => Ok(()),
        left => write_line(format!("  and {left} more")),
    }
}

/// Names that more than one resource in a list has.
fn several(rows: &[Value]) -> BTreeSet<(String, &str)> {
    let mut seen = BTreeSet::new();
    let names = rows.iter().map(|row| (kind(row), title(row)));
    names.filter(|name| !seen.insert(name.clone())).collect()
}

/// What tells apart two resources by one name.
fn origin(row: &Value) -> String {
    match text(&row["from"]) {
        "" => String::new(),
        from => format!("(from {})", safe(from)),
    }
}

fn show(name: &str, plan: &Value) -> Result<()> {
    for (side, heading) in [
        ("incoming", format!("From {name}")),
        ("outgoing", format!("To {name}")),
    ] {
        let rows = plan[side].as_array().map_or(&[][..], Vec::as_slice);
        if rows.is_empty() {
            continue;
        }
        write_line(format!("\n{heading}\n"))?;
        let several = several(rows);
        let lines = rows.iter().take(MOST).map(|row| {
            let words = |list: &Value| {
                let list = list.as_array().into_iter().flatten();
                list.map(|w| safe(text(w))).collect::<Vec<_>>().join(", ")
            };
            let hook = row["kind"] == "Hook" && side == "incoming" && row["change"] != "remove";
            let verb = match text(&row["change"]) {
                "add" => "Add",
                "remove" => "Remove",
                "organize" => "Organize",
                _ => "Update",
            };
            let mut about = match row["change"] == "add" && row["kind"] != "Collection" {
                true => words(&row["collections"]),
                false => words(&row["detail"]),
            };
            if several.contains(&(kind(row), title(row))) {
                about = [about, origin(row)].join(" ").trim().to_owned();
            }
            if hook {
                about += if about.is_empty() { "" } else { ". " };
                about += "It runs by itself once deployed";
            }
            if let Some(program) = row["missing"].as_str() {
                about += if about.is_empty() { "" } else { ". " };
                about += &format!("{} isn't on this computer", safe(program));
            }
            [
                format!("{} {verb}", if hook { '!' } else { ' ' }),
                kind(row),
                title(row).to_owned(),
                about,
            ]
        });
        columns(&lines.collect::<Vec<_>>())?;
        more(rows.len())?;
    }
    notes(plan)?;
    for line in plan["notes"].as_array().into_iter().flatten() {
        write_line(format!("\n{}.", safe(text(line))))?;
    }
    write_line("")
}

/// What takes no part in it.
fn notes(plan: &Value) -> Result<()> {
    let joined = plan["joined"].as_array().into_iter().flatten();
    let joined = joined.map(|n| safe(text(n))).collect::<Vec<_>>();
    if !joined.is_empty() {
        write_line(format!(
            "\nThe repository has {} as well. Syncing brings them together.",
            listed(&joined)
        ))?;
    }
    for (list, heading) in [
        ("held", "Stays on this computer"),
        ("skipped", "Can't be read in the repository"),
    ] {
        let rows = plan[list].as_array().map_or(&[][..], Vec::as_slice);
        if rows.is_empty() {
            continue;
        }
        write_line(format!("\n{heading}\n"))?;
        let several = several(rows);
        let lines = rows.iter().take(MOST).map(|row| {
            let mut reason = text(&row["reason"]).to_owned();
            if several.contains(&(kind(row), title(row))) {
                reason = [reason, origin(row)].join(" ").trim().to_owned();
            }
            [format!("  {}", title(row)), kind(row), reason]
        });
        columns(&lines.collect::<Vec<_>>())?;
        more(rows.len())?;
    }
    Ok(())
}
