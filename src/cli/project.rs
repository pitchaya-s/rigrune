//! Set up a project from its `apm.yml`, and write a collection into one.
use super::{
    abilities,
    client::*,
    deploy,
    names::{Names, counted, listed, short, typed},
    review::{self, Consent},
    rows::Answers,
    suggest,
};
use crate::{Request, package::project};
use anyhow::{Result, ensure};
use clap::Subcommand;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

#[derive(Subcommand)]
pub(super) enum Command {
    /// Pick what suits a project from your library, and deploy it there
    Suggest(suggest::Suggest),
    /// Install what a project's apm.yml asks for, and deploy it there
    Install {
        /// The project's folder
        #[arg(value_name = "PROJECT", default_value = ".")]
        folder: PathBuf,
        /// Deploy to these, instead of the ones that the file names
        #[arg(long, value_name = "HARNESS", value_delimiter = ',')]
        harness: Vec<String>,
        /// Collection to put it in. Named after the project at first
        #[arg(long)]
        group: Option<String>,
        #[command(flatten)]
        answers: Answers,
        /// Install and deploy without asking
        #[arg(long, short)]
        yes: bool,
    },
    /// Write a collection into a project's apm.yml, for others to install
    Save {
        group: String,
        /// The project's folder
        #[arg(value_name = "PROJECT", default_value = ".")]
        folder: PathBuf,
        /// Harnesses that a new file is for. Any harness when left out
        #[arg(long, value_name = "HARNESS", value_delimiter = ',')]
        harness: Vec<String>,
        #[command(flatten)]
        consent: Consent,
    },
}

/// The folder as that machine knows it. Only a full path means the same on
/// another one.
fn folder(c: &Client, path: PathBuf, scan: impl FnOnce() -> Result<Value>) -> Result<PathBuf> {
    if c.host.is_none() {
        return Ok(std::path::absolute(path)?);
    }
    ensure!(
        path != Path::new("."),
        "Say which project on {}, by its path there",
        c.place()
    );
    if path.is_absolute() {
        return Ok(path);
    }
    let scan = scan()?;
    Ok(Names::new(c, &scan).project(&path)?.into())
}

pub(super) fn run(c: &Client, command: Command) -> Result<()> {
    let scan = || c.call(Request::Scan);
    match command {
        Command::Suggest(choice) => suggest::run(c, choice),
        Command::Install {
            folder: at,
            harness,
            group,
            answers,
            yes,
        } => {
            let at = folder(c, at, scan)?;
            install(c, at, &harness, group, answers, yes)
        }
        Command::Save {
            group,
            folder: at,
            harness,
            consent,
        } => {
            let at = folder(c, at, scan)?;
            let group = Names::new(c, &scan()?).group(&group)?;
            save(c, at, group, &harness, consent)
        }
    }
}

const KINDS: [(&str, &str); 5] = [
    ("Skill", "Skills"),
    ("Agent", "Agents"),
    ("Command", "Commands"),
    ("MCP", "MCP servers"),
    ("Hook", "Hooks"),
];

/// Names by kind, for the items that `line` gives a name to show for.
fn kinds(items: &Value, line: impl Fn(&Value) -> Option<String>) -> Vec<[String; 2]> {
    let all = items.as_array().map_or(&[][..], Vec::as_slice);
    let rows = KINDS.iter().filter_map(|(kind, title)| {
        let same = all.iter().filter(|item| item["kind"] == *kind);
        let names = same.filter_map(&line).collect::<Vec<_>>();
        (!names.is_empty()).then(|| [format!("  {title}"), names.join(", ")])
    });
    rows.collect()
}

fn name(item: &Value) -> String {
    super::names::title(item).to_owned()
}

fn left(found: &Value) -> Result<()> {
    for (kept, heading) in [(false, "Left out"), (true, "Good to know")] {
        let all = found["left"].as_array().into_iter().flatten();
        let mut all = all.filter(|one| one["kept"] == kept).peekable();
        if all.peek().is_some() {
            write_line(format!("\n{heading}"))?;
        }
        for one in all {
            let mark = if kept { ' ' } else { '!' };
            let (name, why) = (safe(text(&one["name"])), safe(text(&one["why"])));
            write_line(format!("{mark} {name}: {why}"))?;
        }
    }
    Ok(())
}

fn install(
    c: &Client,
    folder: PathBuf,
    harnesses: &[String],
    group: Option<String>,
    answers: Answers,
    yes: bool,
) -> Result<()> {
    let chosen = harnesses.iter().map(|word| Ok(tool(word)?.0.to_owned()));
    let chosen = chosen.collect::<Result<Vec<_>>>()?;
    let request = |group: Option<String>, review| {
        Request::Project(project::Request::Install {
            folder: folder.clone(),
            group,
            review,
        })
    };
    let found = c.call(request(group, None))?;
    if !yes && !c.words() {
        return c.print(&found);
    }
    let group = text(&found["group"]).to_owned();
    if c.words() {
        look(&found, &c.home()?)?;
    }
    let taken = found["items"].as_array().into_iter().flatten();
    let taken = taken.filter(|item| item["state"] == "taken").map(name);
    let taken = taken.collect::<Vec<_>>();
    ensure!(
        taken.is_empty(),
        "{group} already has a different {}. Choose another collection with --group",
        listed(&taken)
    );
    ensure!(
        found["items"].as_array().is_some_and(|all| !all.is_empty()) || found["changes"] == true,
        "This project's file has nothing that RigRune can install"
    );
    if found["changes"] == true {
        if c.words() {
            write_line("")?;
        }
        confirm("Install it?", yes)?;
    }
    let review = text(&found["review"]).to_owned();
    let after = c.call(request(Some(group.clone()), Some(review)))?;

    // A file can name harnesses that this person doesn't use.
    let named = found["harnesses"].as_array();
    let named = named.map(|all| all.iter().map(|h| text(h).to_owned()).collect::<Vec<_>>());
    let ready = after["guide"]["ready"].as_array();
    let (mut targets, mut absent) = (chosen, vec![]);
    if targets.is_empty() {
        let set = |name: &String| ready.is_none_or(|all| all.contains(&json!(name)));
        (targets, absent) = named.unwrap_or_default().into_iter().partition(set);
    }
    if c.words() && !absent.is_empty() {
        let (what, are) = (
            listed(&absent),
            if absent.len() == 1 { "is" } else { "are" },
        );
        write_line(format!("\n{what} {are}n't set up on {}.", c.place()))?;
    }
    if targets.is_empty() {
        let project = safe(&typed(&folder.to_string_lossy()));
        return c.say(&found, || {
            c.hint(format!(
                "{group} is in your library. Deploy it with\n  rigrune deploy {} HARNESS --project {project}",
                typed(&group)
            ))
        });
    }
    let consent = Consent { yes, apply: None };
    let place = text(&found["folder"]).into();
    deploy::start(c, &group, targets, Some(place), answers, consent)
}

fn look(found: &Value, home: &str) -> Result<()> {
    let items = &found["items"];
    let group = safe(text(&found["group"]));
    let place = safe(&short(text(&found["folder"]), home));
    let to = match (found["shared"] == true, found["exists"] == true) {
        (true, _) => format!("your collection {group}, which has other things in it"),
        (_, true) => format!("the collection {group}"),
        _ => format!("a new collection, {group}"),
    };
    let shown = |state: &'static str| {
        kinds(items, move |item| {
            let from = item["from"].as_str();
            let from = from.map(|repo| format!(" ({repo})")).unwrap_or_default();
            (item["state"] == state).then(|| name(item) + &from)
        })
    };
    if found["changes"] == true {
        write_line(format!("\nFrom {place}/apm.yml into {to}"))?;
    }
    let sections = [
        ("new", "Add"),
        ("updated", "Update"),
        ("edited", "Keep, because you changed it in the library"),
        ("taken", "In the way, because it's different there"),
    ];
    for (state, heading) in sections {
        let rows = shown(state);
        if !rows.is_empty() {
            write_line(format!("\n{heading}"))?;
            deploy::columns(&rows)?;
        }
    }
    let removed = kinds(&found["removed"], |item| Some(name(item)));
    if !removed.is_empty() {
        write_line("\nTake out, because the file no longer has it")?;
        deploy::columns(&removed)?;
    }
    let all = items.as_array().map_or(&[][..], Vec::as_slice);
    let same = all.iter().filter(|item| item["state"] == "same").count();
    if found["changes"] != true && all.iter().any(|item| item["state"] == "edited") {
        write_line("\nNothing else to install")?;
    } else if same > 0 {
        let there = counted(same, "other resource");
        write_line(match found["changes"] == true {
            true if same == 1 => format!("\n{there} stays as it is"),
            true => format!("\n{there} stay as they are"),
            false => format!("{group} has everything in {place}/apm.yml."),
        })?;
    }
    left(found)?;
    let new = all
        .iter()
        .any(|item| item["state"] == "new" || item["state"] == "updated");
    if new {
        let none = "Nothing here runs or goes online on its own.";
        abilities::show(found, "What this can do", none)?;
    }
    Ok(())
}

fn save(
    c: &Client,
    folder: PathBuf,
    group: String,
    harnesses: &[String],
    consent: Consent,
) -> Result<()> {
    let harnesses = harnesses.iter().map(|word| Ok(tool(word)?.0.to_owned()));
    let harnesses = harnesses.collect::<Result<_>>()?;
    let request = |review| {
        Request::Project(project::Request::Save {
            folder: folder.clone(),
            group: group.clone(),
            harnesses: std::clone::Clone::clone(&harnesses),
            review,
        })
    };
    if let Some(review) = consent.apply {
        return c.print(&c.call(request(Some(review)))?);
    }
    let found = c.call(request(None))?;
    let home = if c.words() { c.home()? } else { String::new() };
    let place = safe(&short(text(&found["folder"]), &home));
    if c.words() {
        left(&found)?;
        let dropped = found["dropped"].as_array().into_iter().flatten();
        let dropped = dropped.map(|name| safe(text(name))).collect::<Vec<_>>();
        if !dropped.is_empty() {
            write_line("\nNo longer in the file, or replaced")?;
            for name in dropped {
                write_line(format!("  {name}"))?;
            }
        }
        if found["changes"].as_array().is_some_and(Vec::is_empty) {
            return write_line(format!("{place} already has everything in {group}."));
        }
    }
    let heading = format!("{group} in {place}");
    review::finish(
        c,
        consent.yes,
        &found,
        &[(String::new(), heading)],
        &home,
        |review| Ok(request(Some(review))),
    )
}
