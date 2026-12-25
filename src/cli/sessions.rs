//! Search, read and resume the sessions of every harness.
use super::{client::*, deploy::ago, names::counted};
use crate::{Library, Request, library::sessions};
use anyhow::{Context, Result, bail, ensure};
use clap::Subcommand;
use serde_json::{Value, json};
use std::io::IsTerminal;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

#[derive(clap::Args)]
#[command(args_conflicts_with_subcommands = true)]
pub(super) struct Command {
    #[command(subcommand)]
    action: Option<Action>,
    /// Words from the session. Leave them out for the latest ones
    #[arg(value_name = "WORDS")]
    words: Vec<String>,
    /// Only these harnesses, such as codex or claude
    #[arg(long, value_name = "HARNESS", value_delimiter = ',')]
    harness: Vec<String>,
    /// Only sessions in this folder, or in one with this name
    #[arg(long, value_name = "FOLDER")]
    project: Option<String>,
    /// Show at most this many
    #[arg(long, short = 'n', default_value_t = 15)]
    limit: usize,
}

#[derive(Subcommand)]
enum Action {
    /// Read a session
    Show {
        /// Its ID, or the start of it, from the list
        #[arg(value_name = "ID")]
        id: String,
        /// Only messages with all of these words
        #[arg(value_name = "WORDS")]
        words: Vec<String>,
        /// Only this many messages from the end
        #[arg(long)]
        last: Option<usize>,
    },
    /// Open a session in its harness again
    Resume {
        /// Its ID, or the start of it, from the list
        #[arg(value_name = "ID")]
        id: String,
    },
}

pub(super) fn run(c: &Client, command: Command) -> Result<()> {
    match command.action {
        None => list(c, command),
        Some(Action::Show { id, words, last }) => show(c, &id, &words, last),
        Some(Action::Resume { id }) => {
            let found = read(c, &id)?;
            let command = text(&found["command"]);
            ensure!(
                c.host.is_none(),
                "Run this on {} to open the session there: {}",
                c.place(),
                safe(command)
            );
            let (harness, id) = (text(&found["harness"]), text(&found["id"]));
            let (cwd, program, args) = Library::local()?.resumable(harness, id)?;
            let status = std::process::Command::new(&program)
                .args(args)
                .current_dir(cwd)
                .status()
                .with_context(|| format!("Can't start {}", program.display()))?;
            std::process::exit(status.code().unwrap_or(1))
        }
    }
}

/// Everything that matches, once every log is read.
fn call(c: &Client, request: impl Fn() -> sessions::Request) -> Result<Value> {
    let live = std::io::stderr().is_terminal() && !c.json;
    let mut told = false;
    loop {
        let found = c.call(Request::Sessions(request()))?;
        if found["off"] == true {
            bail!(
                "Session search is off on {}. Turn it on{} with rigrune settings set sessions:search on",
                c.place(),
                if c.host.is_some() { " there" } else { "" }
            );
        }
        let left = found["left"].as_u64().unwrap_or_default() as usize;
        if told {
            eprint!("\r\x1b[K");
        }
        if left == 0 {
            if found["behind"] == true && live {
                eprintln!("RigRune can't write here, so the latest sessions may be missing.");
            }
            return Ok(found);
        }
        if live {
            eprint!("Reading session logs, {} left…", counted(left, "session"));
            told = true;
        }
    }
}

fn read(c: &Client, id: &str) -> Result<Value> {
    // So that one from a moment ago is there.
    call(c, || sessions::Request::List {
        query: String::new(),
        harnesses: None,
        project: None,
        limit: Some(0),
    })?;
    call(c, || sessions::Request::Read {
        harness: String::new(),
        id: id.to_owned(),
    })
}

fn list(c: &Client, command: Command) -> Result<()> {
    let harnesses = match &command.harness[..] {
        [] => None,
        names => Some(enabled(names, &Value::Null)?),
    };
    let project = match &command.project {
        // A folder here, as `.` is.
        Some(folder) if c.host.is_none() => match std::path::Path::new(folder).canonicalize() {
            Ok(path) => Some(path.to_string_lossy().into_owned()),
            Err(_) => Some(folder.clone()),
        },
        project => project.clone(),
    };
    let query = command.words.join(" ");
    let found = call(c, || sessions::Request::List {
        query: query.clone(),
        harnesses: harnesses.clone(),
        project: project.clone(),
        limit: Some(command.limit),
    })?;
    if !c.words() {
        return c.print(&found);
    }
    let list = found["sessions"].as_array().context("Invalid reply")?;
    if list.is_empty() {
        return write_line(match found["all"].as_u64() {
            Some(0) => format!("No harness has a session on {}.", c.place()),
            _ if query.is_empty() => "No session matches.".into(),
            _ => "No session has all of these words.".into(),
        });
    }
    let now = OffsetDateTime::now_utc().unix_timestamp() as u64;
    let rows = list.iter().map(|s| {
        let time = OffsetDateTime::parse(text(&s["updated"]), &Rfc3339);
        let time = time.map_or(0, |time| time.unix_timestamp() as u64);
        let folder = text(&s["cwd"]).rsplit('/').next().unwrap_or_default();
        let cells = [
            text(&s["short"]),
            text(&s["harness"]),
            folder,
            text(&s["title"]),
        ];
        let [id, harness, folder, title] = cells.map(safe);
        [id, ago(now, time), harness, folder, title]
    });
    let rows = rows.collect::<Vec<_>>();
    let widths: [usize; 4] =
        std::array::from_fn(|i| rows.iter().map(|r| r[i].chars().count()).max().unwrap_or(0));
    for (row, session) in rows.iter().zip(list) {
        let cells = row
            .iter()
            .zip(widths)
            .map(|(cell, w)| format!("{cell:w$}  "));
        write_line(format!("{}{}", cells.collect::<String>(), row[4]))?;
        if let Some(part) = session["excerpt"].as_str() {
            write_line(format!("    {}", safe(part)))?;
        }
    }
    let total = found["total"].as_u64().unwrap_or_default() as usize;
    if total > list.len() {
        write_line(format!(
            "\nThe latest {} of {}. Add --limit {} for more, or words to search",
            list.len(),
            counted(total, "session"),
            list.len() * 4
        ))?;
    }
    write_line(c.hint(
        "\nRead one with rigrune sessions show ID, or open it again with rigrune sessions resume ID",
    ))
}

fn show(c: &Client, id: &str, words: &[String], last: Option<usize>) -> Result<()> {
    let mut found = read(c, id)?;
    let words = words.iter().map(|w| w.to_lowercase()).collect::<Vec<_>>();
    let messages = found["messages"].as_array_mut().context("Invalid reply")?;
    for (i, message) in messages.iter_mut().enumerate() {
        message["number"] = json!(i + 1);
    }
    messages.retain(|m| {
        let text = text(&m["text"]).to_lowercase();
        words.iter().all(|word| text.contains(word))
    });
    if let Some(last) = last {
        messages.drain(..messages.len().saturating_sub(last));
    }
    if !c.words() {
        return c.print(&found);
    }
    let harness = safe(text(&found["harness"]));
    write_line(safe(text(&found["title"])))?;
    write_line(format!("{harness} in {}", safe(text(&found["cwd"]))))?;
    let messages = found["messages"].as_array().into_iter().flatten();
    for m in messages {
        let who = if m["mine"] == true { "You" } else { &harness };
        let time = text(&m["time"]).get(..16).unwrap_or_default();
        write_line(format!("\n{who}, {}", time.replace('T', " ")))?;
        for line in text(&m["text"]).lines() {
            write_line(safe(line))?;
        }
    }
    let id = safe(text(&found["short"]));
    let again = c.hint(format!("Open it again with rigrune sessions resume {id}"));
    eprintln!("\n{again}");
    Ok(())
}
