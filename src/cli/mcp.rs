//! Add, check and share MCP servers.
use super::{
    client::*,
    deploy::columns,
    names::{Names, counted, short},
    review::{self, Consent},
    workspace,
};
use crate::{Request, mcp::shared::Mode};
use anyhow::{Context, Result, ensure};
use clap::Subcommand;
use serde_json::Value;
use std::path::PathBuf;

#[derive(Subcommand)]
pub(super) enum Mcp {
    /// List servers, with what each one starts or connects to
    List,
    /// Add servers to the library from a command, a URL or a config. Reads
    /// stdin when nothing follows
    #[command(
        after_help = "Examples:\n  rigrune mcp add -- npx -y @upstash/context7-mcp\n  rigrune mcp add https://mcp.sentry.dev/mcp --group Work\n  rigrune mcp add --env API_KEY < .mcp.json"
    )]
    Add {
        #[arg(long, default_value = "")]
        group: String,
        /// Name the server, when there is only one
        #[arg(long)]
        name: Option<String>,
        /// Set NAME=VALUE. NAME alone copies it from this shell, and NAME= leaves it out
        #[arg(long, value_name = "NAME[=VALUE]")]
        env: Vec<String>,
        /// Show what would be added without adding it
        #[arg(long)]
        preview: bool,
        /// A command after --, a URL, or an `mcp add` line in quotes
        source: Vec<String>,
    },
    /// Check what a server starts, then start it once to list its tools
    Doctor {
        #[arg(value_name = "SERVER")]
        id: String,
        #[arg(long)]
        project: Option<PathBuf>,
        /// Start it without asking
        #[arg(long, short, conflicts_with = "test")]
        yes: bool,
        /// Start it with the token that an earlier check printed
        #[arg(long, value_name = "REVIEW")]
        test: Option<String>,
    },
    /// List running shared servers, with their connections and memory
    Status,
    /// Restart a shared server and disconnect its clients
    Restart {
        /// The instance from `rigrune mcp status`
        instance: String,
    },
    /// Combine equivalent entries under one reviewed command
    Consolidate {
        #[arg(value_name = "SERVER")]
        id: String,
        #[arg(required = true)]
        others: Vec<String>,
        #[arg(long, value_enum, default_value = "project")]
        mode: Mode,
        #[arg(long, default_value_t = 300)]
        idle: u64,
        #[command(flatten)]
        consent: Consent,
    },
    /// Choose whether harnesses share one running server. Other entries that
    /// start the same server join it when you first share one
    Mode {
        #[arg(value_name = "SERVER")]
        id: String,
        #[arg(value_enum)]
        mode: Mode,
        /// Shut down after this many seconds without clients
        #[arg(long, default_value_t = 300)]
        idle: u64,
        /// Leave out other entries that start the same server
        #[arg(long)]
        alone: bool,
        #[command(flatten)]
        consent: Consent,
    },
    /// Print a shared server's config. With --expected, save an edited config
    /// from stdin after a review
    Config {
        #[arg(value_name = "SERVER")]
        id: String,
        #[arg(long)]
        expected: Option<String>,
        #[command(flatten)]
        consent: Consent,
    },
    /// Connect a harness over stdio using its reviewed deployment
    Connect {
        key: String,
        #[arg(long, default_value = "CLI")]
        client: String,
    },
    #[command(hide = true)]
    Worker { key: String },
}

pub(super) fn run(c: &Client, cmd: Mcp) -> Result<()> {
    // Only what has to look a server up scans.
    let find = |words: Vec<String>| -> Result<Vec<String>> {
        let scan = c.call(Request::Scan)?;
        let names = Names::new(c, &scan);
        words.iter().map(|word| names.server(word)).collect()
    };
    let one = |word: String| Ok::<_, anyhow::Error>(find(vec![word])?.remove(0));
    match cmd {
        Mcp::List => list(c),
        Mcp::Add {
            group,
            name,
            env,
            preview,
            source,
        } => workspace::add_servers(c, group, name, &env, preview, source),
        Mcp::Doctor {
            id,
            project,
            yes,
            test,
        } => {
            let scan = c.call(Request::Scan)?;
            let names = Names::new(c, &scan);
            let id = names.server(&id)?;
            let project = match project {
                Some(path) => Some(names.project(&path)?),
                // Start it where its harness would.
                None => names.around(&id).filter(|_| {
                    let servers = c.call(Request::McpList).unwrap_or_default();
                    let mut rows = servers.as_array().into_iter().flatten();
                    !rows.any(|row| row["id"] == *id && row["mode"] == "global")
                }),
            };
            doctor(c, id, project.map(Into::into), yes, test)
        }
        Mcp::Status => {
            let running = c.call(Request::McpStatus)?;
            if !c.words() {
                return c.print(&running);
            }
            status(c, &running)
        }
        Mcp::Restart { instance } => {
            let result = c.call(Request::McpRestart { instance })?;
            c.say(&result, || "Restarting.".into())
        }
        Mcp::Consolidate {
            id,
            others,
            mode,
            idle,
            consent,
        } => {
            let mut ids = find([vec![id], others].concat())?;
            let id = ids.remove(0);
            review::run(
                c,
                consent,
                "Share one server between these entries",
                |review| Request::McpConsolidate {
                    id: id.clone(),
                    others: ids.iter().cloned().collect(),
                    unlink: Default::default(),
                    mode,
                    idle,
                    review,
                },
            )
        }
        Mcp::Mode {
            id,
            mode,
            idle,
            alone,
            consent,
        } => {
            let word = id.clone();
            let id = one(id)?;
            let others = match mode {
                Mode::Dedicated => vec![],
                _ if alone => vec![],
                _ => matches(c, &id)?,
            };
            let heading = match mode {
                Mode::Dedicated => format!("Start {word} separately for each harness"),
                Mode::Project => format!("Share {word} between harnesses in each project"),
                Mode::Global => format!("Share {word} between all harnesses"),
            };
            review::run(c, consent, &heading, |review| match others.is_empty() {
                true => Request::McpMode {
                    id: id.clone(),
                    mode,
                    idle,
                    review,
                },
                false => Request::McpConsolidate {
                    id: id.clone(),
                    others: others.iter().cloned().collect(),
                    unlink: Default::default(),
                    mode,
                    idle,
                    review,
                },
            })
        }
        Mcp::Config {
            id, expected: None, ..
        } => {
            let config = c.call(Request::McpConfig { id: one(id)? })?;
            c.print(&config)
        }
        Mcp::Config {
            id,
            expected: Some(expected),
            consent,
        } => {
            let (id, text) = (one(id)?, input()?);
            review::run(c, consent, "Save the shared config", |review| {
                Request::McpEditConfig {
                    id: id.clone(),
                    expected: expected.clone(),
                    text: text.clone(),
                    review,
                }
            })
        }
        Mcp::Connect { key, client } => {
            ensure!(c.host.is_none(), "Connect locally on the destination");
            crate::mcp::shared::connect(&key, &client)
        }
        Mcp::Worker { key } => crate::mcp::shared::worker(&key),
    }
}

/// The entries that join a server when it is first shared.
fn matches(c: &Client, id: &str) -> Result<Vec<String>> {
    let rows = c.call(Request::McpList)?;
    let row = rows.as_array().into_iter().flatten();
    let Some(row) = row.into_iter().find(|row| row["id"] == *id) else {
        return Ok(vec![]);
    };
    let joined = |row: &Value| row["members"].as_object().is_some_and(|m| !m.is_empty());
    let found = row["matches"].as_array().filter(|_| !joined(row));
    let ids = found.into_iter().flatten().filter_map(Value::as_str);
    Ok(ids.map(str::to_owned).collect())
}

fn list(c: &Client) -> Result<()> {
    let servers = c.call(Request::McpList)?;
    if !c.words() {
        return c.print(&servers);
    }
    let home = c.home()?;
    let rows = servers.as_array().context("Invalid server list")?;
    if rows.is_empty() {
        return write_line(c.hint("No MCP servers. Add one with rigrune mcp add -- COMMAND"));
    }
    let mut table = vec![];
    for server in rows {
        let starts = [&server["address"], &server["program"]];
        let starts = starts.into_iter().find_map(Value::as_str);
        table.push([
            text(&server["name"]).to_owned(),
            short(starts.unwrap_or("–"), &home),
            match text(&server["mode"]) {
                "dedicated" => short(text(&server["path"]), &home),
                _ => "shared config".into(),
            },
            match text(&server["mode"]) {
                _ if server["apart"].as_array().is_some_and(|a| !a.is_empty()) => {
                    "shared, but still starts its own copy. Run mcp mode again".into()
                }
                "project" => "shared in each project".into(),
                "global" => "shared".into(),
                _ => String::new(),
            },
        ]);
    }
    columns(&table)
}

fn status(c: &Client, running: &Value) -> Result<()> {
    let rows = running.as_array().context("Invalid status")?;
    if rows.is_empty() {
        return write_line("No shared servers are running.");
    }
    let home = c.home()?;
    let mut table = vec![];
    for server in rows {
        let clients = server["clients"].as_array().map_or(0, Vec::len);
        let memory = server["memoryKiB"].as_u64().unwrap_or(0) / 1024;
        let id = text(&server["id"]);
        let name = id.rsplit_once('#').map(|(_, name)| name.to_owned());
        table.push([
            name.unwrap_or_else(|| short(id, &home)),
            match server["error"].as_str() {
                Some(error) => error.into(),
                None => counted(clients, "connection"),
            },
            if memory > 0 {
                format!("{memory} MB")
            } else {
                String::new()
            },
            text(&server["instance"]).to_owned(),
        ]);
    }
    columns(&table)
}

/// Starting a server runs its command, so that waits for a yes.
fn doctor(
    c: &Client,
    id: String,
    project: Option<PathBuf>,
    yes: bool,
    test: Option<String>,
) -> Result<()> {
    let request = |test| Request::McpDoctor {
        id: id.clone(),
        project: project.clone(),
        test,
    };
    if test.is_some() || !yes && !c.words() {
        return c.print(&c.call(request(test))?);
    }
    let check = c.call(request(None))?;
    if let Some(reason) = check["reason"].as_str() {
        anyhow::bail!("{}", safe(reason));
    }
    if c.words() {
        let command = safe(&match &check["command"] {
            Value::Array(words) => words.iter().map(text).collect::<Vec<_>>().join(" "),
            other => text(other).to_owned(),
        });
        write_line(format!("It runs {command}"))?;
        write_line(format!("from    {}", safe(text(&check["executable"]))))?;
        write_line(format!("in      {}\n", safe(text(&check["cwd"]))))?;
    }
    confirm("Start it to list its tools?", yes)?;
    let result = c.call(request(Some(text(&check["review"]).into())))?;
    c.say(&result, || {
        let tools = result["tools"].as_array().into_iter().flatten();
        let tools = tools.map(|tool| format!("\n  {}", safe(text(tool))));
        let tools = tools.collect::<Vec<_>>();
        format!(
            "It works, with {} and about {} tokens in each session.{}",
            counted(tools.len(), "tool"),
            result["tokens"],
            tools.concat()
        )
    })
}
