//! One configuration for every harness, from the terminal.
use super::{
    client::*,
    names::{compact, listed},
    review::{self, Consent},
};
use crate::{
    Library, Request,
    config::{self, Change},
};
use anyhow::{Context, Result, bail, ensure};
use clap::Subcommand;
use serde_json::Value;

#[derive(clap::Args)]
pub(super) struct Command {
    #[command(subcommand)]
    action: Option<Action>,
}

#[derive(Subcommand)]
enum Action {
    /// List every setting and the values it takes
    List,
    /// Show one setting in every harness, or every setting of a harness
    Show {
        /// Such as effort or codex
        #[arg(value_name = "NAME")]
        setting: String,
    },
    /// Choose a value and write it to your harnesses
    Set {
        /// Such as effort. See them with rigrune config list
        setting: String,
        /// Such as high, on, off, or default for the harness's own
        value: String,
        /// Only for these, such as codex or claude
        #[arg(value_name = "HARNESS", value_delimiter = ',')]
        harnesses: Vec<String>,
        #[command(flatten)]
        consent: Consent,
    },
    /// Take a setting out of the config. Harnesses keep what they have
    Unset {
        setting: String,
        /// Only take out what is different for these
        #[arg(value_name = "HARNESS", value_delimiter = ',')]
        harnesses: Vec<String>,
        #[command(flatten)]
        consent: Consent,
    },
    /// Write the config to harnesses that don't follow it
    Apply {
        /// Leave it out for all of yours
        #[arg(value_name = "HARNESS", value_delimiter = ',')]
        harnesses: Vec<String>,
        #[command(flatten)]
        consent: Consent,
    },
    /// Take the settings of one harness for all of them
    Copy {
        /// The harness that has the settings, such as claude
        #[arg(value_name = "FROM")]
        reader: String,
        /// Only these settings, such as effort or telemetry
        #[arg(value_delimiter = ',')]
        setting: Vec<String>,
        #[command(flatten)]
        consent: Consent,
    },
    /// Open the config in your editor, then write it to your harnesses
    Edit {
        #[command(flatten)]
        consent: Consent,
    },
}

fn list(c: &Client) -> Result<Value> {
    c.call(Request::Config(config::Request::List))
}

fn settings(found: &Value) -> impl Iterator<Item = &Value> {
    let groups = found["groups"].as_array().into_iter().flatten();
    groups.flat_map(|group| group["settings"].as_array().into_iter().flatten())
}

fn setting<'a>(found: &'a Value, name: &str) -> Result<&'a Value> {
    settings(found)
        .find(|setting| {
            text(&setting["id"]) == name || text(&setting["name"]).eq_ignore_ascii_case(name)
        })
        .with_context(|| format!("There is no setting {name}. See them with rigrune config list"))
}

/// A value of the shared file in words.
fn label(setting: &Value, value: &Value) -> String {
    let value = text(value);
    match value {
        "default" => return "Default".into(),
        "forever" => return "Forever".into(),
        "1" => return "1 day".into(),
        _ => (),
    }
    let mut choices = setting["choices"].as_array().into_iter().flatten();
    match choices.find(|choice| choice["id"] == value) {
        Some(choice) => text(&choice["label"]).into(),
        None if setting["kind"] == "days" && value.bytes().all(|b| b.is_ascii_digit()) => {
            format!("{value} days")
        }
        None => value.into(),
    }
}

pub(super) fn run(c: &Client, command: Command) -> Result<()> {
    let set = |consent, changes: Vec<Change>, harnesses: Vec<String>, all| {
        let heading = config::title(&changes);
        review::run(c, consent, &heading, |review| {
            Request::Config(config::Request::Set {
                changes: changes.clone(),
                harnesses: harnesses.clone(),
                all,
                review,
            })
        })
    };
    let mine = || enabled(&[], &preferences()?);
    let changes = |setting: &str, value: Option<String>, named: &[String]| -> Result<Vec<_>> {
        let change = |harness| Change {
            setting: setting.to_owned(),
            harness,
            value: value.clone(),
        };
        if named.is_empty() {
            return Ok(vec![change(None)]);
        }
        let named = named
            .iter()
            .map(|name| Ok(change(Some(tool(name)?.0.into()))));
        named.collect()
    };
    match command.action {
        None => overview(c, &list(c)?),
        Some(Action::List) => every(c, &list(c)?),
        Some(Action::Show { setting }) => show(c, &list(c)?, &setting),
        Some(Action::Set {
            setting: name,
            value,
            harnesses,
            consent,
        }) => {
            let found = list(c)?;
            let id = text(&setting(&found, &name)?["id"]);
            set(
                consent,
                changes(id, Some(value), &harnesses)?,
                mine()?,
                false,
            )
        }
        Some(Action::Unset {
            setting: name,
            harnesses,
            consent,
        }) => {
            let found = list(c)?;
            let id = text(&setting(&found, &name)?["id"]);
            set(consent, changes(id, None, &harnesses)?, mine()?, false)
        }
        Some(Action::Apply { harnesses, consent }) => {
            let harnesses = enabled(&harnesses, &preferences()?)?;
            set(consent, vec![], harnesses, true)
        }
        Some(Action::Copy {
            reader,
            setting: names,
            consent,
        }) => {
            let found = list(c)?;
            let from = tool(&reader)?.0;
            let names = names
                .iter()
                .map(|name| Ok(text(&setting(&found, name)?["id"])));
            let names = names.collect::<Result<Vec<_>>>()?;
            let taken = settings(&found).filter_map(|setting| {
                let id = text(&setting["id"]);
                let value = found["cells"][id][from]["now"]["value"].as_str()?;
                let chosen = names.is_empty() || names.contains(&id);
                // Its model doesn't exist in the others.
                (chosen && setting["kind"] != "text" && found["shared"][id] != value).then(|| {
                    Change {
                        setting: id.into(),
                        harness: None,
                        value: Some(value.into()),
                    }
                })
            });
            let taken = taken.collect::<Vec<_>>();
            ensure!(
                !taken.is_empty(),
                "{from} has no other settings to copy. See what it has with rigrune config show {reader}"
            );
            set(consent, taken, mine()?, false)
        }
        Some(Action::Edit { consent }) => {
            ensure!(
                c.host.is_none(),
                "Edit the config on that machine, or change it with rigrune --ssh {} config set",
                c.name()
            );
            edit()?;
            let found = list(c)?;
            if let Some(problem) = found["problem"].as_str() {
                bail!("{}", safe(problem));
            }
            set(consent, vec![], mine()?, true)
        }
    }
}

/// Open the file in the editor that the terminal names.
fn edit() -> Result<()> {
    let library = Library::local()?;
    let path = config::path(&library.root);
    if !path.exists() {
        std::fs::create_dir_all(&library.root)?;
        std::fs::write(&path, config::template())?;
    }
    let named = ["VISUAL", "EDITOR"].iter().find_map(|name| {
        let value = std::env::var(name).ok()?;
        (!value.trim().is_empty()).then_some(value)
    });
    let editor = named.unwrap_or_else(|| "vi".into());
    // The variable can hold options, such as code --wait.
    let mut words = editor.split_whitespace();
    let program = words.next().context("EDITOR is empty")?;
    let status = std::process::Command::new(program)
        .args(words)
        .arg(&path)
        .status()
        .with_context(|| format!("Can't run {program}. Set EDITOR to your editor"))?;
    ensure!(status.success(), "{program} stopped without saving");
    Ok(())
}

fn problems(found: &Value, home: &str) {
    if let Some(problem) = found["problem"].as_str() {
        eprintln!("Can't read the config. {}", safe(&compact(problem, home)));
    }
    for host in found["harnesses"].as_array().into_iter().flatten() {
        if let Some(problem) = host["problem"].as_str() {
            let problem = safe(&compact(problem, home));
            eprintln!("Can't read {}. {problem}", text(&host["harness"]));
        }
    }
}

/// The harnesses that are set up here, in the order of yours.
fn ready(found: &Value) -> Result<Vec<String>> {
    let mut names = enabled(&[], &preferences()?)?;
    names.retain(|name| {
        let mut hosts = found["harnesses"].as_array().into_iter().flatten();
        hosts.any(|host| host["harness"] == *name && host["ready"] == true)
    });
    Ok(names)
}

fn wanted<'a>(found: &'a Value, harness: &str, id: &str) -> &'a Value {
    match &found["own"][harness][id] {
        Value::Null => &found["shared"][id],
        own => own,
    }
}

fn overview(c: &Client, found: &Value) -> Result<()> {
    if !c.words() {
        return c.print(found);
    }
    let home = c.home()?;
    problems(found, &home);
    let names = ready(found)?;
    let mut rows = vec![];
    let mut behind = false;
    for setting in settings(found) {
        let id = text(&setting["id"]);
        let cells = &found["cells"][id];
        let shared = &found["shared"][id];
        let (mut off, mut by) = (vec![], vec![]);
        for name in &names {
            let cell = &cells[name];
            let now = cell["now"]["label"].as_str();
            if cell["met"] == false {
                off.push(match now {
                    Some(now) => format!("{name} ({now})"),
                    None => name.clone(),
                });
            } else if !found["own"][name][id].is_null() {
                by.push(format!(
                    "{} in {name}",
                    label(setting, wanted(found, name, id))
                ));
            } else if let Some(now) = now.filter(|_| shared.is_null()) {
                by.push(format!("{now} in {name}"));
            }
        }
        behind |= !off.is_empty();
        let status = [
            (!off.is_empty()).then(|| format!("differs in {}", listed(&off))),
            (!by.is_empty()).then(|| listed(&by)),
        ];
        let status = status.into_iter().flatten().collect::<Vec<_>>().join("; ");
        if shared.is_null() && status.is_empty() {
            continue;
        }
        let value = match shared.is_null() {
            true => "\u{2013}".into(),
            false => label(setting, shared),
        };
        rows.push([text(&setting["name"]).to_owned(), value, status]);
    }
    if rows.is_empty() {
        write_line("Your harnesses all use their defaults.")?;
    }
    super::deploy::columns(&rows)?;
    let hint = if behind {
        "\nWrite the config to the ones that differ with rigrune config apply"
    } else if found["shared"].as_object().is_none_or(|all| all.is_empty()) {
        "\nChoose a value for all of them with rigrune config set effort high. See every setting with rigrune config list"
    } else {
        return Ok(());
    };
    write_line(c.hint(hint))
}

fn every(c: &Client, found: &Value) -> Result<()> {
    if !c.words() {
        return c.print(&found["groups"]);
    }
    let mut rows = vec![];
    for setting in settings(found) {
        let choices = setting["choices"].as_array().into_iter().flatten();
        let choices = choices
            .map(|choice| text(&choice["id"]))
            .collect::<Vec<_>>();
        let takes = match text(&setting["kind"]) {
            "days" => "days, forever".into(),
            "text" => "a name, for each harness".into(),
            _ => choices.join(", "),
        };
        rows.push([
            text(&setting["id"]).to_owned(),
            takes,
            text(&setting["about"]).to_owned(),
        ]);
    }
    super::deploy::columns(&rows)
}

fn show(c: &Client, found: &Value, name: &str) -> Result<()> {
    let row = |first: &str, setting: &Value, harness: &str| {
        let id = text(&setting["id"]);
        let cell = &found["cells"][id][harness];
        let wanted = wanted(found, harness, id);
        let now = match cell["now"]["label"].as_str() {
            Some(now) => now.to_owned(),
            // Its default is what the config says.
            None if cell["met"] == true => label(setting, wanted),
            None => "Default".into(),
        };
        let note = if let Some(why) = cell["none"].as_str() {
            why.to_owned()
        } else if let Some(why) = cell["why"].as_str() {
            format!("can't be {}: {why}", label(setting, wanted))
        } else if cell["met"] == false {
            format!("the config says {}", label(setting, wanted))
        } else {
            String::new()
        };
        let now = if cell["none"].is_null() {
            now
        } else {
            "\u{2013}".into()
        };
        [first.to_owned(), now, note]
    };
    let harness = tool(name).ok().map(|(harness, _)| harness);
    let rows = match harness {
        Some(harness) => {
            ensure!(
                ready(found)?.iter().any(|name| name == harness),
                "{harness} isn't set up on {}",
                c.place()
            );
            let rows =
                settings(found).filter(|s| !found["cells"][text(&s["id"])][harness].is_null());
            rows.map(|s| row(text(&s["name"]), s, harness))
                .collect::<Vec<_>>()
        }
        None => {
            let setting = setting(found, name)?;
            let id = text(&setting["id"]);
            let names = ready(found)?.into_iter();
            let names = names.filter(|name| !found["cells"][id][name].is_null());
            names.map(|name| row(&name, setting, &name)).collect()
        }
    };
    if !c.words() {
        let rows = rows
            .iter()
            .map(|[name, now, note]| serde_json::json!({"name": name, "now": now, "note": note}));
        return c.print(&rows.collect());
    }
    let mut hosts = found["harnesses"].as_array().into_iter().flatten();
    let host = hosts.find(|host| Some(text(&host["harness"])) == harness);
    if let Some(note) = host.and_then(|host| host["note"].as_str()) {
        return write_line(note);
    }
    problems(found, &c.home()?);
    super::deploy::columns(&rows)
}
