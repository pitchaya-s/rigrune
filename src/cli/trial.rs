//! Try prompts and see which harnesses open a skill.
use super::{
    client::*,
    names::{Names, counted, listed},
};
use crate::{Request, library::run::trial};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    io::IsTerminal,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};

#[derive(clap::Args)]
pub(super) struct Command {
    #[arg(value_name = "SKILL")]
    skill: String,
    /// What someone would ask. Repeat it for more
    #[arg(value_name = "PROMPT", required = true)]
    prompts: Vec<String>,
    /// Such as codex,claude. Without it, those that have the skill in Home
    #[arg(long, value_name = "HARNESS", value_delimiter = ',')]
    harness: Vec<String>,
    /// The model to test with, as the harness names it. Without it, its default
    #[arg(long, value_name = "MODEL", requires = "harness")]
    model: Option<String>,
    /// How much the model thinks, such as low or high. Without it, its default
    #[arg(long, value_name = "EFFORT", requires = "harness")]
    effort: Option<String>,
    /// Start without asking
    #[arg(long, short)]
    yes: bool,
}

pub(super) fn run(c: &Client, command: Command) -> Result<()> {
    let scan = c.call(Request::Scan)?;
    let names = Names::new(c, &scan);
    let id = names.resource(&command.skill)?;
    let name = names.of(&id);
    let start = |request| c.call(Request::Trial(request));
    let installed = || start(trial::Request::Harnesses { id: id.clone() });
    let harnesses = if command.harness.is_empty() {
        let found = installed()?;
        let shown = enabled(&[], &preferences()?)?;
        let have = found["harnesses"].as_array().into_iter().flatten();
        let have = have.filter(|h| h["has"] == true).map(|h| text(&h["name"]));
        let have = have.collect::<Vec<_>>();
        shown
            .into_iter()
            .filter(|h| have.contains(&&**h))
            .collect::<Vec<_>>()
    } else {
        enabled(&command.harness, &Value::Null)?
    };
    ensure!(
        !harnesses.is_empty(),
        "No harness has {name} in Home. Choose some with --harness codex,claude, and they get it for the test only"
    );
    if command.model.is_some() {
        ensure!(
            harnesses.len() == 1,
            "Each harness has its own models. Choose one harness for --model"
        );
        ensure!(
            installed()?["models"] == true,
            "{} runs an older RigRune, which can't choose a model. Update it first",
            c.name()
        );
    }
    if command.effort.is_some() {
        let found = installed()?;
        let all = found["harnesses"].as_array().into_iter().flatten();
        let able = all.filter(|one| one["efforts"].is_array());
        let able = able.map(|one| text(&one["name"])).collect::<Vec<_>>();
        for harness in &harnesses {
            ensure!(
                able.contains(&&**harness),
                "{harness} has no effort to choose here"
            );
        }
    }
    let total = command.prompts.len() * harnesses.len();
    eprintln!(
        "This starts {}: {} in {}. They use your quota there.",
        counted(total, "session"),
        counted(command.prompts.len(), "prompt"),
        safe(&listed(&harnesses)),
    );
    confirm("Start?", command.yes)?;

    let done = AtomicUsize::new(0);
    let live = std::io::stderr().is_terminal() && !c.json;
    let said = |done: usize| {
        if live {
            eprint!("\r\x1b[K{done} of {} done…", counted(total, "session"));
        }
    };
    said(0);
    // One session at a time in each harness, as someone would use it.
    let columns = stoppable(c, |batch, stop| {
        let column = |harness: &String| {
            let attempt = |prompt: &String| {
                if stop.load(Ordering::Relaxed) {
                    return json!({"stopped": true});
                }
                let found = start(trial::Request::Start {
                    id: id.clone(),
                    harness: harness.clone(),
                    model: command.model.clone(),
                    effort: command.effort.clone(),
                    prompt: prompt.clone(),
                    batch: batch.into(),
                });
                said(done.fetch_add(1, Ordering::Relaxed) + 1);
                found.unwrap_or_else(|e| json!({"problem": format!("{e:#}")}))
            };
            command.prompts.iter().map(attempt).collect::<Vec<_>>()
        };
        thread::scope(|scope| {
            let jobs = harnesses.iter().map(|h| scope.spawn(|| column(h)));
            let jobs = jobs.collect::<Vec<_>>().into_iter();
            jobs.map(|job| job.join().ok()).collect::<Option<Vec<_>>>()
        })
    });
    if live {
        eprint!("\r\x1b[K");
    }
    let columns = columns?.context("A test ended early")?;
    if c.words() {
        return show(&harnesses, &command.prompts, &columns);
    }
    let mut results = vec![];
    for (harness, column) in harnesses.iter().zip(&columns) {
        for (prompt, result) in command.prompts.iter().zip(column) {
            let mut result = result.clone();
            result["harness"] = json!(harness);
            result["prompt"] = json!(prompt);
            results.push(result);
        }
    }
    c.print(&json!({"skill": name, "results": results}))
}

/// Run sessions, and stop them all when someone cancels. The work gets what to
/// stop them by, and whether that happened.
pub(super) fn stoppable<T: Send>(
    c: &Client,
    work: impl FnOnce(&str, &AtomicBool) -> T + Send,
) -> Result<T> {
    let stop = Arc::new(AtomicBool::new(false));
    for signal in [
        signal_hook::consts::SIGINT,
        signal_hook::consts::SIGTERM,
        signal_hook::consts::SIGHUP,
    ] {
        signal_hook::flag::register(signal, stop.clone())?;
    }
    let batch = format!("{}-{:?}", std::process::id(), std::time::SystemTime::now());
    let result = thread::scope(|scope| {
        let job = scope.spawn(|| work(&batch, &stop));
        while !job.is_finished() {
            thread::sleep(Duration::from_millis(100));
            if stop.load(Ordering::Relaxed) {
                // Again and again, for one that was only about to start.
                let batch = batch.clone();
                let _ = c.call(Request::Trial(trial::Request::Stop { batch }));
                thread::sleep(Duration::from_millis(500));
            }
        }
        job.join().ok()
    });
    ensure!(!stop.load(Ordering::Relaxed), "Cancelled");
    result.context("A session ended early")
}

fn show(harnesses: &[String], prompts: &[String], columns: &[Vec<Value>]) -> Result<()> {
    let word = |result: &Value| match () {
        () if result["opened"] == true => "Opened",
        () if result["opened"] == false => "Not opened",
        () => "Failed",
    };
    // A row for each harness fits any number of them.
    let wide = harnesses.iter().map(|h| h.chars().count()).max();
    let wide = wide.unwrap_or_default() + 2;
    for (i, prompt) in prompts.iter().enumerate() {
        if i > 0 {
            write_line("")?;
        }
        write_line(safe(prompt))?;
        for (harness, column) in harnesses.iter().zip(columns) {
            let result = &column[i];
            let seconds = result["seconds"].as_u64();
            let seconds = seconds.map_or(String::new(), |s| format!("{s} s"));
            let line = format!("  {harness:wide$}{:12}{seconds}", word(result));
            write_line(line.trim_end())?;
            for line in text(&result["problem"]).lines() {
                write_line(format!("  {:wide$}{}", "", safe(line)))?;
            }
        }
    }
    for column in columns {
        // A skill that opened for some prompt is one that it can find.
        if column.iter().all(|result| result["opened"] != true)
            && let Some(note) = column.iter().find_map(|result| result["note"].as_str())
        {
            write_line(format!("\n{note}"))?;
        }
    }
    let opened = columns.iter().flatten().filter(|r| r["opened"] == true);
    write_line(format!(
        "\nOpened in {} of {}",
        opened.count(),
        counted(prompts.len() * harnesses.len(), "session")
    ))
}
