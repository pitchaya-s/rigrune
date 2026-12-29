//! Suggest which collections suit a project, and deploy them there.
use super::{
    client::*,
    deploy,
    names::{Names, counted, listed, short},
    review::Consent,
    rows::{self, Answers},
};
use crate::{
    Request, Target,
    deploy::{Action, batch::Selection},
};
use anyhow::{Result, bail, ensure};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

#[derive(clap::Args)]
pub(super) struct Suggest {
    /// The projects' folders. The current folder when left out
    #[arg(value_name = "PROJECT")]
    folders: Vec<PathBuf>,
    /// Every project you added, and the ones where you used a harness
    #[arg(long, conflicts_with = "folders")]
    all: bool,
    /// Deploy to these, instead of the ones you use in the project
    #[arg(long, value_name = "HARNESS", value_delimiter = ',')]
    harness: Vec<String>,
    /// Leave out a collection, or everything for a technology
    #[arg(long, value_name = "NAME")]
    skip: Vec<String>,
    #[command(flatten)]
    answers: Answers,
    /// Deploy the suggestions without asking
    #[arg(long, short)]
    yes: bool,
}

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value[key].as_array().map_or(&[], Vec::as_slice)
}

/// Whether someone means this collection, or what it's for.
fn means(fit: &Value, word: &str) -> bool {
    let group = text(&fit["group"]);
    let mut reasons = list(fit, "reasons").iter();
    word.eq_ignore_ascii_case(group)
        || word.eq_ignore_ascii_case(group.rsplit('/').next().unwrap_or(group))
        || reasons.any(|reason| word.eq_ignore_ascii_case(text(&reason["name"])))
}

/// What a project gets.
struct Plan<'a> {
    project: &'a Value,
    harnesses: Vec<String>,
    skip: &'a [String],
}

impl<'a> Plan<'a> {
    fn folder(&self) -> &'a str {
        text(&self.project["folder"])
    }

    /// The harnesses that would get a collection.
    fn wanted(&self, fit: &Value) -> Vec<&str> {
        if self.skip.iter().any(|word| means(fit, word)) {
            return vec![];
        }
        let have = list(fit, "have");
        let all = self.harnesses.iter().map(String::as_str);
        all.filter(|name| !have.iter().any(|has| has == name))
            .collect()
    }

    fn rows(&self, scan: &Value) -> Vec<Selection> {
        let mut rows = vec![];
        for fit in list(self.project, "collections") {
            let group = text(&fit["group"]);
            let all = scan["memberships"][group].as_object();
            let all = all.into_iter().flatten().map(|(id, _)| id);
            let exclude = fit["only"].as_array().map(|only| {
                let rest = all.filter(|id| !only.iter().any(|one| one == id.as_str()));
                rest.cloned().collect::<BTreeSet<_>>()
            });
            rows.extend(self.wanted(fit).into_iter().map(|harness| Selection {
                target: Target {
                    group: group.into(),
                    harness: harness.into(),
                    project: Some(self.folder().into()),
                },
                action: Action::Enable,
                adopt: false,
                exclude: exclude.clone(),
                existing: Default::default(),
            }));
        }
        rows
    }
}

pub(super) fn run(c: &Client, choice: Suggest) -> Result<()> {
    let harnesses = choice.harness.iter().map(|word| Ok(tool(word)?.0.into()));
    let harnesses = harnesses.collect::<Result<Vec<String>>>()?;
    let scan = c.call(Request::Scan)?;
    let folders = match (choice.all, choice.folders.as_slice()) {
        (true, _) => None,
        (_, []) => Some(vec![folder(c, &scan, Path::new("."))?]),
        (_, some) => {
            let some = some.iter().map(|path| folder(c, &scan, path));
            Some(some.collect::<Result<Vec<_>>>()?)
        }
    };
    let report = c.call(Request::Suggest { folders })?;
    if !choice.yes && !c.words() {
        return c.print(&report);
    }
    let projects = list(&report, "projects");
    ensure!(
        !projects.is_empty(),
        c.hint("You have no projects yet. Name a folder: rigrune project suggest PATH")
    );
    for word in &choice.skip {
        let mut fits = projects.iter().flat_map(|p| list(p, "collections"));
        ensure!(
            fits.any(|fit| means(fit, word)),
            "Nothing called {word} is suggested"
        );
    }
    let plans = projects.iter().map(|project| Plan {
        project,
        harnesses: if harnesses.is_empty() {
            let used = list(project, "harnesses").iter();
            used.map(|name| text(name).into()).collect()
        } else {
            harnesses.clone()
        },
        skip: &choice.skip,
    });
    let plans = plans.collect::<Vec<_>>();
    let home = text(&scan["home"]);
    if c.words() {
        for plan in &plans {
            show(plan, home)?;
        }
        missing(c, projects)?;
    }
    for plan in &plans {
        if plan.harnesses.is_empty() && !list(plan.project, "collections").is_empty() {
            let place = safe(&short(plan.folder(), home));
            bail!("Say which harnesses {place} is for, with --harness");
        }
    }
    let rows = plans.iter().flat_map(|plan| plan.rows(&scan));
    let rows = rows.collect::<Vec<_>>();
    if rows.is_empty() {
        let report = serde_json::json!({"changes": [], "projects": report["projects"]});
        return c.say(&report, || "\nThere is nothing to deploy.".into());
    }
    let consent = Consent {
        yes: choice.yes,
        apply: None,
    };
    ensure!(
        report["version"] == scan["version"],
        "The library changed in the meantime. Try again"
    );
    rows::review(c, &scan, rows, &choice.answers, None, true, consent)
}

/// A folder here, or a project by its name.
fn folder(c: &Client, scan: &Value, path: &Path) -> Result<PathBuf> {
    if c.host.is_none() && path.is_dir() {
        return Ok(path.canonicalize()?);
    }
    ensure!(
        c.host.is_none() || path != Path::new("."),
        "Say which project on {}, by its path there or with --all",
        c.place()
    );
    if c.host.is_some() && path.is_absolute() {
        return Ok(path.into());
    }
    let projects = list(&scan["catalog"], "projects").iter().map(text);
    let mut named = projects.filter(|project| Path::new(project).ends_with(path));
    ensure!(
        named.next().is_some(),
        "There is no folder {} on {}, and no project with that name",
        path.display(),
        c.place()
    );
    Ok(Names::new(c, scan).project(path)?.into())
}

/// What is in a suggestion, such as "43 skills and 1 MCP server".
fn contents(fit: &Value) -> String {
    let n = |kind: &str| fit["kinds"][kind].as_u64().unwrap_or(0) as usize;
    let nouns = [
        ("Skill", "skill"),
        ("Agent", "agent"),
        ("Command", "command"),
        ("MCP", "MCP server"),
    ];
    let named = nouns.iter().filter(|(kind, _)| n(kind) > 0);
    let mut parts = named
        .map(|(kind, noun)| counted(n(kind), noun))
        .collect::<Vec<_>>();
    let all = fit["kinds"].as_object().into_iter().flatten();
    let all = all.filter_map(|(_, n)| n.as_u64()).sum::<u64>() as usize;
    let other = all - nouns.iter().map(|(kind, _)| n(kind)).sum::<usize>();
    if other > 0 {
        parts.push(counted(other, "other resource"));
    }
    let parts = listed(&parts);
    match fit["only"].is_null() {
        true => parts,
        false => format!("{parts} of {}", fit["of"]),
    }
}

fn why(fit: &Value) -> String {
    let reasons = list(fit, "reasons").iter().take(3).map(|reason| {
        let (name, what, file) = (
            safe(text(&reason["name"])),
            safe(text(&reason["what"])),
            safe(text(&reason["file"])),
        );
        match (what.is_empty(), file.is_empty()) {
            (_, true) if what.is_empty() => name,
            (_, true) => format!("{name} is {what}"),
            (true, _) => file,
            _ => format!("{what} in {file}"),
        }
    });
    reasons.collect::<Vec<_>>().join(", ")
}

fn show(plan: &Plan, home: &str) -> Result<()> {
    let project = plan.project;
    let place = safe(&short(plan.folder(), home));
    let to = match plan.harnesses.as_slice() {
        [] => String::new(),
        some => format!(", for {}", listed(some)),
    };
    write_line(format!("\n{place}{to}\n"))?;
    let fits = list(project, "collections");
    if fits.is_empty() {
        return write_line(match list(project, "technologies") {
            [] => "  RigRune found no package files or code here that it knows.",
            _ => "  Your library has no collection for what this project uses.",
        });
    }
    let mut total = BTreeMap::<&str, u64>::new();
    let rows = fits.iter().map(|fit| {
        let new = plan.wanted(fit);
        for harness in &new {
            let tokens = fit["tokens"][harness].as_u64();
            *total.entry(harness).or_default() += tokens.unwrap_or(0);
        }
        let mark = if new.is_empty() { ' ' } else { '+' };
        let there = !plan.harnesses.is_empty()
            && new.is_empty()
            && !plan.skip.iter().any(|word| means(fit, word));
        [
            format!("{mark} {}", safe(text(&fit["group"]))),
            contents(fit),
            if there {
                "There already".into()
            } else {
                why(fit)
            },
        ]
    });
    let rows = rows.collect::<Vec<_>>();
    deploy::columns(&rows)?;
    let weights = total.iter().filter(|(_, tokens)| **tokens > 0);
    let weights = weights.map(|(harness, tokens)| format!("{tokens} tokens in {harness}"));
    let weights = weights.collect::<Vec<_>>();
    if !weights.is_empty() {
        let weights = listed(&weights);
        write_line(format!(
            "\n  Adds about {weights} to the start of a session"
        ))?;
    }
    Ok(())
}

/// What the library has nothing for, once for all projects.
fn missing(c: &Client, projects: &[Value]) -> Result<()> {
    let names = projects.iter().flat_map(|p| list(p, "missing"));
    let names = names.map(|reason| safe(text(&reason["name"])));
    let names = names.collect::<BTreeSet<_>>();
    let Some(first) = names.first() else {
        return Ok(());
    };
    let search = c.hint(format!(
        "rigrune discover search {}",
        super::names::typed(&first.to_lowercase())
    ));
    let names = names.iter().cloned().collect::<Vec<_>>().join(", ");
    write_line(format!(
        "\nYour library has nothing for {names}.\nLook for more, such as with {search}"
    ))
}
