//! Notes that Claude Code keeps for itself, across projects.
use super::{
    client::*,
    names::{counted, listed, short, typed},
    review::{self, Consent},
};
use crate::{
    Request,
    memory::{self, Promotion},
};
use anyhow::{Context, Result, bail, ensure};
use clap::Subcommand;
use serde_json::Value;
use std::{collections::BTreeSet, path::PathBuf};

#[derive(clap::Args)]
pub(super) struct Command {
    #[command(subcommand)]
    action: Option<Action>,
}

#[derive(Subcommand)]
enum Action {
    /// List the notes of every project
    List {
        /// Words from a note
        #[arg(value_name = "WORDS")]
        words: Vec<String>,
        /// Only the notes of this project
        #[arg(long)]
        project: Option<String>,
    },
    /// Read a note
    Show {
        /// Its name, as in the list. Put the project in front when two have it, as in shop/ports
        #[arg(value_name = "NOTE")]
        note: String,
    },
    /// Save edited text from stdin, after a review
    Edit {
        /// Its name, as in the list
        #[arg(value_name = "NOTE")]
        note: String,
        /// The revision the edit started from, to notice other changes
        #[arg(long)]
        expected: Option<String>,
        #[command(flatten)]
        consent: Consent,
    },
    /// Add a note to the index, so that Claude Code finds it
    Index {
        /// Its name, as in the list
        #[arg(value_name = "NOTE")]
        note: String,
        #[command(flatten)]
        consent: Consent,
    },
    /// Delete notes, and their lines in the index
    Delete {
        /// Their names, as in the list
        #[arg(value_name = "NOTE", required = true)]
        notes: Vec<String>,
        #[command(flatten)]
        consent: Consent,
    },
    /// Add a note to the instructions of your harnesses
    Use {
        /// Its name, as in the list
        #[arg(value_name = "NOTE")]
        note: String,
        /// Such as codex or claude. Leave it out for all of yours
        #[arg(value_name = "HARNESS", value_delimiter = ',')]
        harnesses: Vec<String>,
        /// Only in the note's project, in files that are part of it
        #[arg(long)]
        here: bool,
        /// Add this text instead of the whole note
        #[arg(long)]
        text: Option<String>,
        /// Delete the note after that
        #[arg(long)]
        delete: bool,
        #[command(flatten)]
        consent: Consent,
    },
}

pub(super) fn run(c: &Client, command: Command) -> Result<()> {
    let found = c.call(Request::Memory(memory::Request::List))?;
    let action = command.action.unwrap_or(Action::List {
        words: vec![],
        project: None,
    });
    match action {
        Action::List { words, project } => list(c, found, &words, project.as_deref()),
        Action::Show { note } => {
            let note = find(&found, &note)?;
            if !c.words() {
                return c.print(note);
            }
            write_line(text(&note["text"]).trim_end())?;
            let path = short(text(&note["file"]), &c.home()?);
            eprintln!("\n{}", safe(&path));
            Ok(())
        }
        Action::Edit {
            note,
            expected,
            consent,
        } => {
            let note = find(&found, &note)?;
            let expected = expected.unwrap_or_else(|| text(&note["revision"]).into());
            let new = input()?;
            review::run(c, consent, "Edit", |review| {
                Request::Memory(memory::Request::Save {
                    file: file(note),
                    expected: expected.clone(),
                    text: new.clone(),
                    review,
                })
            })
        }
        Action::Index { note, consent } => {
            let note = find(&found, &note)?;
            review::run(c, consent, "Add to the index", |review| {
                Request::Memory(memory::Request::Relist {
                    file: file(note),
                    review,
                })
            })
        }
        Action::Delete { notes, consent } => {
            let notes = notes.iter().map(|note| Ok(file(find(&found, note)?)));
            let files = notes.collect::<Result<BTreeSet<_>>>()?;
            let heading = format!("Delete {}", counted(files.len(), "note"));
            review::run(c, consent, &heading, |review| {
                Request::Memory(memory::Request::Delete {
                    files: files.clone(),
                    review,
                })
            })
        }
        Action::Use {
            note,
            harnesses,
            here,
            text: words,
            delete,
            consent,
        } => {
            let note = find(&found, &note)?;
            let mut names = enabled(&harnesses, &preferences()?)?;
            if harnesses.is_empty() {
                let hosts = found["harnesses"].as_array().into_iter().flatten();
                let ready = hosts.filter(|host| host["ready"] == true);
                let ready = ready.map(|host| text(&host["harness"]));
                let ready = ready.collect::<BTreeSet<_>>();
                names.retain(|name| ready.contains(name.as_str()));
            }
            ensure!(!names.is_empty(), "No harness is set up on {}", c.place());
            let heading = format!("Add {} to the instructions", text(&note["title"]));
            review::run(c, consent, &heading, |review| {
                Request::Memory(memory::Request::Promote(Promotion {
                    file: file(note),
                    text: words.clone(),
                    harnesses: names.iter().cloned().collect(),
                    project: here,
                    remove: delete,
                    review,
                }))
            })
        }
    }
}

fn projects(found: &Value) -> impl Iterator<Item = &Value> {
    found["projects"].as_array().into_iter().flatten()
}

fn notes(project: &Value) -> impl Iterator<Item = &Value> {
    project["notes"].as_array().into_iter().flatten()
}

fn file(note: &Value) -> PathBuf {
    text(&note["file"]).into()
}

/// What to call a note in a command: its file, without the ending.
fn name(note: &Value) -> &str {
    let name = text(&note["name"]);
    name.strip_suffix(".md").unwrap_or(name)
}

fn find<'a>(found: &'a Value, wanted: &str) -> Result<&'a Value> {
    let wanted = wanted.strip_suffix(".md").unwrap_or(wanted).to_lowercase();
    let mut matches = vec![];
    for project in projects(found) {
        let within = text(&project["name"]).to_lowercase();
        let index = &project["index"];
        if wanted == format!("{within}/memory") && !index.is_null() {
            return Ok(index);
        }
        for note in notes(project) {
            let name = name(note).to_lowercase();
            let path = text(&note["file"]).to_lowercase();
            if [&*name, &text(&note["title"]).to_lowercase()].contains(&&*wanted)
                || format!("{within}/{name}") == wanted
                || path.strip_suffix(".md") == Some(&wanted)
            {
                matches.push((project, note));
            }
        }
    }
    match matches[..] {
        [(_, note)] => Ok(note),
        [] => bail!("No note is called {wanted}. See them with rigrune memory"),
        _ => {
            let names = matches.iter().map(|(project, note)| {
                typed(&format!("{}/{}", text(&project["name"]), name(note)))
            });
            bail!(
                "Several projects have a note called {wanted}. Put the project in front: {}",
                listed(&names.collect::<Vec<_>>())
            )
        }
    }
}

fn list(c: &Client, mut found: Value, words: &[String], project: Option<&str>) -> Result<()> {
    let words = words.iter().map(|w| w.to_lowercase()).collect::<Vec<_>>();
    let all = found["projects"].as_array_mut().context("Invalid reply")?;
    if let Some(wanted) = project {
        let wanted = wanted.trim_end_matches('/');
        all.retain(|p| {
            text(&p["name"]).eq_ignore_ascii_case(wanted) || text(&p["project"]).ends_with(wanted)
        });
        ensure!(!all.is_empty(), "No notes for a project called {wanted}");
    }
    if !words.is_empty() {
        for project in &mut *all {
            if let Some(notes) = project["notes"].as_array_mut() {
                notes.retain(|note| {
                    let title = text(&note["title"]);
                    let all = format!("{title} {} {}", text(&note["name"]), text(&note["text"]));
                    let all = all.to_lowercase();
                    words.iter().all(|word| all.contains(word))
                });
            }
        }
        all.retain(|project| notes(project).next().is_some());
    }
    if !c.words() {
        return c.print(&found);
    }
    if projects(&found).next().is_none() {
        return write_line(match words.is_empty() {
            true => format!("Claude Code has no notes on {}.", c.place()),
            false => "No note has these words.".into(),
        });
    }
    let home = c.home()?;
    for (i, project) in projects(&found).enumerate() {
        let place = project["project"].as_str().map(|path| {
            let gone = if project["gone"] == true {
                ", gone"
            } else {
                ""
            };
            format!("  {}{gone}", short(path, &home))
        });
        let above = if i > 0 { "\n" } else { "" };
        let place = place.unwrap_or_default();
        write_line(format!(
            "{above}{}{}",
            safe(text(&project["name"])),
            safe(&place)
        ))?;
        let rows = notes(project).map(|note| {
            let about = text(&note["about"]);
            let short = match about.char_indices().nth(90) {
                Some((at, _)) => format!("{}…", about[..at].trim_end()),
                None => about.to_owned(),
            };
            let kind = text(&note["type"]).to_owned();
            [format!("  {}", name(note)), kind, short]
        });
        super::deploy::columns(&rows.collect::<Vec<_>>())?;
        if let Some(read) = project["index"]["read"].as_u64() {
            eprintln!(
                "! Its index is too long. Claude Code reads only the first {read} of {} lines",
                project["index"]["lines"]
            );
        }
        let missing = notes(project).filter(|note| note["listed"] == "missing");
        let missing = missing
            .map(|note| name(note).to_owned())
            .collect::<Vec<_>>();
        if !missing.is_empty() {
            let (are, them) = match missing.len() {
                1 => ("is", "it"),
                _ => ("are", "them"),
            };
            eprintln!(
                "! {} {are} not in the index, so Claude Code may not find {them}. Add {them} with rigrune memory index",
                listed(&missing)
            );
        }
    }
    for problem in found["problems"].as_array().into_iter().flatten() {
        eprintln!("Can't read {}", safe(&short(text(problem), &home)));
    }
    if found["off"] == true {
        eprintln!("\nClaude Code's settings turn its memory off, so it doesn't use these now.");
    }
    Ok(())
}

/// Every note, for completion.
pub(super) fn names(found: &Value) -> Vec<(String, String)> {
    let count = |wanted: &str| {
        let all = projects(found).flat_map(notes);
        all.filter(|note| name(note) == wanted).count()
    };
    let named = |project: &Value, note: &Value| {
        let (within, name) = (text(&project["name"]), name(note));
        let word = match count(name) {
            1 => name.to_owned(),
            _ => format!("{within}/{name}"),
        };
        (word, format!("{within}: {}", text(&note["title"])))
    };
    projects(found)
        .flat_map(|project| notes(project).map(move |note| (project, note)))
        .map(|(project, note)| named(project, note))
        .collect()
}
