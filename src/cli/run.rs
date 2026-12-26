//! Start a harness with a collection that it has for this run only.
use super::{
    client::*,
    names::{Names, compact, counted, listed},
    reports::span,
};
use crate::{Library, Request, library::run::headless};
use anyhow::{Result, ensure};
use rustix::event;
use std::{
    collections::BTreeSet,
    ffi::OsString,
    io::{IsTerminal, Read},
    process::Stdio,
};

#[derive(clap::Args)]
pub(super) struct Start {
    /// Such as codex or claude
    harness: String,
    /// A collection or one resource to add. Repeat it for more
    #[arg(long, value_name = "COLLECTION", required_unless_present_any = ["or", "wait"])]
    with: Vec<String>,
    /// Use this harness instead when the first one has used up its limits.
    /// Repeat it for more
    #[arg(long, value_name = "HARNESS")]
    or: Vec<String>,
    /// When the limits are used up, wait until they reset
    #[arg(long)]
    wait: bool,
    /// Answer this prompt and exit, instead of opening the harness. Use - to
    /// read it from standard input
    #[arg(long, short)]
    prompt: Option<String>,
    /// Options for the harness itself, after --
    #[arg(last = true)]
    args: Vec<OsString>,
}

pub(super) fn run(c: &Client, start: Start) -> Result<()> {
    ensure!(
        c.host.is_none(),
        "This starts a harness on this computer. Run the command on the other machine instead"
    );
    let first = tool(&start.harness)?.0;
    let mut harnesses = vec![first];
    for name in &start.or {
        let harness = tool(name)?.0;
        if !harnesses.contains(&harness) {
            harnesses.push(harness);
        }
    }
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
    ensure!(
        !ids.is_empty() || start.with.is_empty(),
        "There is nothing in {}",
        listed(&titles)
    );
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
    let mut own = start.args;
    let harness = match start.or.is_empty() && !start.wait {
        true => first,
        false => with_room(c, &harnesses, start.wait)?,
    };
    if harness != first && !own.is_empty() {
        eprintln!("The options after -- are for {first}, so {harness} starts without them");
        own.clear();
    }
    let name = titles.first().map_or("", String::as_str);
    let run = Library::local()?.prepare(harness, &ids, name, false)?;
    if !titles.is_empty() {
        eprintln!("{}", summary(harness, &titles, &run.added, run.had));
    }
    for note in &run.notes {
        eprintln!("  {}", safe(&compact(note, text(&scan["home"]))));
    }
    let input = match prompt {
        Some(_) => piped(harness),
        None => Stdio::inherit(),
    };
    let mut args = run.args.clone();
    match prompt {
        Some(prompt) => args.extend(headless(harness, own, &prompt)),
        // Its bare command only prints help.
        None if harness == "Kiro" => {
            args.push("chat".into());
            args.extend(own);
        }
        None => args.extend(own),
    }
    std::process::exit(run.start(args, input)?)
}

/// The first of these harnesses that can still work within its plan. One that
/// doesn't tell its limits can, as far as anyone knows.
fn with_room(c: &Client, harnesses: &[&'static str], wait: bool) -> Result<&'static str> {
    let mut told = 0;
    loop {
        let names = harnesses.iter().map(|name| name.to_string()).collect();
        let report = c.call(Request::Accounts {
            harnesses: Some(names),
        })?;
        let account = |name: &str| {
            let mut accounts = report["accounts"].as_array().into_iter().flatten();
            accounts.find(|a| a["tool"] == name).cloned()
        };
        let mut out = vec![];
        let mut missing = vec![];
        for name in harnesses {
            let Some(account) = account(name) else {
                return Ok(name);
            };
            if account["installed"] == false || account["connected"] == false {
                missing.push(*name);
            } else if account["usedUp"].is_null() {
                if name != &harnesses[0] {
                    let first = harnesses[0];
                    let why = match missing.contains(&first) {
                        true => "isn't ready to use",
                        false => "has used up its limits",
                    };
                    eprintln!("{first} {why}, so {name} starts");
                }
                return Ok(name);
            } else {
                out.push((account["usedUp"]["until"].as_i64(), *name));
            }
        }
        ensure!(
            !out.is_empty(),
            "Install {} and sign in first",
            listed(
                &missing
                    .iter()
                    .map(|name| name.to_string())
                    .collect::<Vec<_>>()
            )
        );
        let now = || time::OffsetDateTime::now_utc().unix_timestamp();
        let next = out
            .iter()
            .filter_map(|(until, name)| Some(((*until)?, *name)));
        let next = next.min();
        let when = match next {
            Some((until, name)) => format!("{name} is back in {}", span((until - now()) / 60 + 1)),
            None => "It isn't known when they reset".into(),
        };
        let names = out.iter().map(|(_, name)| name.to_string());
        let names = listed(&names.collect::<Vec<_>>());
        let other = match harnesses.len() {
            1 => ", or --or HARNESS to use another one",
            _ => "",
        };
        ensure!(
            wait,
            "The limits of {names} are used up. {when}. Add --wait to start then{other}"
        );
        let until = next.map_or(0, |(until, _)| until);
        // Reset times are a few seconds apart from one reading to the next.
        if told == 0 || (until - told).abs() > 600 {
            eprintln!("The limits of {names} are used up. {when}. Waiting, press Ctrl-C to stop");
            told = until.max(1);
        }
        // Look again now and then, because limits can refill early. A laptop
        // that was asleep has to notice too, so go by the clock.
        let look = match next {
            Some((until, _)) if until + 20 > now() => (until + 20).min(now() + 900),
            _ => now() + 300,
        };
        while now() < look {
            std::thread::sleep(std::time::Duration::from_secs(
                (look - now()).clamp(1, 20) as u64
            ));
        }
    }
}

/// What a harness that answers a prompt reads besides it. Some wait for the
/// end of a pipe, and an agent that calls this may leave its pipe open.
fn piped(harness: &str) -> Stdio {
    let stdin = std::io::stdin();
    if stdin.is_terminal() {
        return Stdio::inherit();
    }
    let mut fds = [event::PollFd::new(&stdin, event::PollFlags::IN)];
    let wait = event::Timespec {
        tv_sec: 3,
        tv_nsec: 0,
    };
    match event::poll(&mut fds, Some(&wait)) {
        Ok(0) => {
            eprintln!("Nothing came in on standard input, so {harness} starts without it");
            Stdio::null()
        }
        _ => Stdio::inherit(),
    }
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
