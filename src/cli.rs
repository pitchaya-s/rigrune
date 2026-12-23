mod accounts;
mod client;
mod discover;
mod identities;
mod installation;
mod machines;
mod pairing;
mod remote;
mod reports;
mod settings;
mod workspace;
use client::Client;

use crate::{Library, Request, Target, deploy::Existing};
use anyhow::Result;
use clap::{Parser, Subcommand};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    io::{Read, Write},
    path::PathBuf,
};
fn dispatch(request: Request, host: Option<String>, identity: Option<String>) -> Result<Value> {
    match host {
        None => match request {
            Request::Machine(setup) => machines::setup(setup),
            Request::Release { check: false } => {
                Ok(serde_json::json!({ "current": env!("CARGO_PKG_VERSION") }))
            }
            Request::Release { check: true } => installation::update(None),
            request => Library::local()?.execute(request),
        },
        Some(host) => remote::send(&host, identity, request),
    }
}

#[cfg(feature = "desktop")]
#[tauri::command]
async fn library(
    request: Request,
    host: Option<String>,
    identity: Option<String>,
) -> std::result::Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || dispatch(request, host, identity))
        .await
        .map_err(|_| "Library worker stopped".to_owned())?
        .map_err(|e: anyhow::Error| format!("{e:#}"))
}

#[derive(Parser)]
#[command(
    version,
    about = "Manage coding harnesses, accounts, usage, skills and MCP servers"
)]
struct Args {
    /// Run on a trusted OpenSSH alias with RigRune installed
    #[arg(long, global = true)]
    ssh: Option<String>,
    /// Remote installation ID from scan, unless registered by machine add
    #[arg(long, global = true, requires = "ssh")]
    identity: Option<String>,
    /// Emit compact JSON for scripts
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    cmd: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    #[command(flatten)]
    Reports(reports::Reports),
    /// Manage sign-ins, saved accounts and provider authentication
    #[command(subcommand)]
    Account(accounts::Account),
    #[command(flatten)]
    Workspace(workspace::Workspace),
    #[command(flatten)]
    Discover(discover::Discover),
    #[command(flatten)]
    Settings(settings::DeviceCommand),
    #[command(hide = true)]
    ServeStdio {
        #[arg(long)]
        paired: Option<String>,
    },
    #[command(hide = true)]
    LoginWorker,
    /// Stop a command after a time limit, for systems without `timeout`
    #[command(hide = true)]
    Limit {
        grace: u64,
        seconds: u64,
        #[arg(last = true, required = true)]
        command: Vec<std::ffi::OsString>,
    },
    /// Register the desktop app in this user's application menu
    #[cfg(all(feature = "desktop", not(target_os = "macos")))]
    InstallLauncher,
    /// Check for a newer RigRune release. Cargo installs can apply the reported version
    SelfUpdate {
        #[arg(long)]
        apply: Option<semver::Version>,
    },
    /// Review sharing, monitor servers and connect a harness
    #[command(subcommand)]
    Mcp(McpCommand),
    /// Run hooks written for one harness in another
    #[command(subcommand)]
    Hook(HookCommand),
    /// Remove deployments whose time limit has elapsed on this machine
    Expire,
    /// List resources and private catalog metadata as JSON
    Scan,
    /// Write portable collection contents to stdout. Review for secrets before sharing
    Pack { group: String },
    /// Review a portable collection from stdin. Repeat with --apply REVIEW to add it
    Merge {
        group: String,
        #[arg(long)]
        apply: Option<String>,
    },
    /// Read a catalog request as JSON from stdin
    Request,
    /// Restore the most recent operation by its reviewed history ID
    Restore { id: String },
    /// Review deploying a collection. Repeat with --apply REVIEW to commit
    Switch {
        group: String,
        #[arg(long)]
        harness: String,
        #[arg(long)]
        project: Option<PathBuf>,
        #[arg(long)]
        disable: bool,
        /// Update a deployment to match the collection as it is now
        #[arg(long, conflicts_with_all = ["disable", "minutes"])]
        refresh: bool,
        /// Clear saved exclusions when refreshing
        #[arg(long, requires = "refresh", conflicts_with = "exclude")]
        reset_exclusions: bool,
        /// Expire via the desktop or the expire subcommand
        #[arg(long)]
        minutes: Option<u32>,
        /// Move existing target skills into the managed library with live links
        #[arg(long)]
        adopt: bool,
        /// Leave a resource ID out of this deployment
        #[arg(long)]
        exclude: Vec<String>,
        /// Replace the version already there. Takes a key from the preview's
        /// conflicts. The replaced one stays in history
        #[arg(long, value_name = "KEY")]
        replace: Vec<String>,
        /// Keep the version already there. Takes a key from the preview's conflicts
        #[arg(long, value_name = "KEY")]
        keep: Vec<String>,
        #[arg(long)]
        apply: Option<String>,
    },
}

#[derive(Subcommand)]
enum McpCommand {
    /// Show definitions, sharing modes and current deployments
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
    /// Check a command without starting it. Repeat with --test REVIEW to list tools
    Doctor {
        id: String,
        #[arg(long)]
        project: Option<std::path::PathBuf>,
        #[arg(long)]
        test: Option<String>,
    },
    /// List worker IDs, connections, memory and recent errors
    Status,
    /// Restart a worker and disconnect its clients
    Restart { instance: String },
    /// Combine equivalent entries under one reviewed command
    Consolidate {
        id: String,
        #[arg(required = true)]
        others: Vec<String>,
        #[arg(long, value_enum, default_value = "project")]
        mode: crate::mcp::shared::Mode,
        #[arg(long, default_value_t = 300)]
        idle: u64,
        #[arg(long)]
        apply: Option<String>,
    },
    /// Preview a sharing mode. Repeat with --apply REVIEW to commit
    Mode {
        id: String,
        #[arg(value_enum)]
        mode: crate::mcp::shared::Mode,
        /// Shut down after this many seconds without clients
        #[arg(long, default_value_t = 300)]
        idle: u64,
        #[arg(long)]
        apply: Option<String>,
    },
    /// Print a shared server's config. With --expected, review an edited
    /// config from stdin, then repeat with --apply REVIEW
    Config {
        id: String,
        #[arg(long)]
        expected: Option<String>,
        #[arg(long, requires = "expected")]
        apply: Option<String>,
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

#[derive(Subcommand)]
enum HookCommand {
    /// Run a hook command for a harness that speaks another hook dialect.
    /// RigRune writes these commands when it deploys hooks across harnesses
    Run {
        /// The dialect of the harness that runs this command
        #[arg(long, value_enum)]
        from: crate::hooks::Dialect,
        /// The dialect the command reads and writes
        #[arg(long, value_enum)]
        to: crate::hooks::Dialect,
        /// The shell command, after --
        #[arg(last = true, required = true)]
        command: String,
    },
}

pub(crate) fn run() -> Result<()> {
    let args = Args::parse();
    let client = || Client::new(args.ssh.clone(), args.identity.clone(), args.json);
    let req = match args.cmd {
        Some(Command::Reports(cmd)) => return reports::run(&client()?, cmd),
        Some(Command::Account(cmd)) => return accounts::run(&client()?, cmd),
        Some(Command::Discover(cmd)) => return discover::run(&client()?, cmd),
        Some(Command::Workspace(cmd)) => return workspace::run(&client()?, cmd),
        Some(Command::Settings(cmd)) => return settings::run(&client()?, cmd),
        #[cfg(all(feature = "desktop", not(target_os = "macos")))]
        Some(Command::InstallLauncher) => {
            anyhow::ensure!(args.ssh.is_none(), "Register the launcher locally");
            let path = installation::launcher::install(false)?;
            return client::write_line(serde_json::json!({"launcher":path}));
        }
        Some(Command::SelfUpdate { apply }) => {
            anyhow::ensure!(
                args.ssh.is_none(),
                "Use machine update for a remote installation"
            );
            let result = installation::update(apply)?;
            return if args.json {
                client::write_line(result)
            } else {
                client::write_line(client::text(&result["message"]))
            };
        }
        Some(Command::Mcp(cmd)) => {
            let req = match cmd {
                McpCommand::List => Request::McpList,
                McpCommand::Add {
                    group,
                    name,
                    env,
                    preview,
                    source,
                } => return workspace::add_servers(&client()?, group, name, &env, preview, source),
                McpCommand::Doctor { id, project, test } => {
                    Request::McpDoctor { id, project, test }
                }
                McpCommand::Status => Request::McpStatus,
                McpCommand::Consolidate {
                    id,
                    others,
                    mode,
                    idle,
                    apply,
                } => Request::McpConsolidate {
                    id,
                    others: others.into_iter().collect(),
                    unlink: Default::default(),
                    mode,
                    idle,
                    review: apply,
                },
                McpCommand::Mode {
                    id,
                    mode,
                    idle,
                    apply,
                } => Request::McpMode {
                    id,
                    mode,
                    idle,
                    review: apply,
                },
                McpCommand::Restart { instance } => Request::McpRestart { instance },
                McpCommand::Config {
                    id, expected: None, ..
                } => Request::McpConfig { id },
                McpCommand::Config {
                    id,
                    expected: Some(expected),
                    apply,
                } => Request::McpEditConfig {
                    id,
                    expected,
                    text: client::input()?,
                    review: apply,
                },
                McpCommand::Connect { key, client } => {
                    anyhow::ensure!(args.ssh.is_none(), "Connect locally on the destination");
                    return crate::mcp::shared::connect(&key, &client);
                }
                McpCommand::Worker { key } => return crate::mcp::shared::worker(&key),
            };
            let c = client()?;
            return c.print(&c.call(req)?);
        }
        Some(Command::Expire) => Request::Expire,
        Some(Command::LoginWorker) => return crate::library::accounts::signin::worker(),
        Some(Command::Limit {
            grace,
            seconds,
            command,
        }) => std::process::exit(crate::system::limit(grace, seconds, &command)?),
        Some(Command::Hook(HookCommand::Run { from, to, command })) => {
            std::process::exit(crate::hooks::run(from, to, &command)?)
        }
        Some(Command::ServeStdio { paired }) => return remote::serve(paired),
        Some(Command::Scan) => Request::Scan,
        Some(Command::Pack { group }) => Request::Pack { group },
        Some(Command::Merge { group, apply }) => Request::Merge {
            group,
            package: client::read_json()?,
            review: apply,
        },
        Some(Command::Request) => serde_json::from_reader(std::io::stdin().take(8_000_000))?,
        Some(Command::Restore { id }) => Request::Restore { id },
        Some(Command::Switch {
            minutes,
            adopt,
            exclude,
            replace,
            keep,
            group,
            harness,
            project,
            disable,
            refresh,
            reset_exclusions,
            apply,
        }) => {
            let target = Target {
                group,
                harness: client::tool(&harness)
                    .map(|t| t.0.to_owned())
                    .unwrap_or(harness),
                project,
            };
            let exclude = exclude.into_iter().collect::<BTreeSet<_>>();
            let existing = replace
                .into_iter()
                .map(|id| (id, Existing::Replace))
                .chain(keep.into_iter().map(|id| (id, Existing::Keep)))
                .collect();
            if refresh {
                Request::Refresh {
                    target,
                    adopt,
                    exclude: (reset_exclusions || !exclude.is_empty()).then_some(exclude),
                    existing,
                    review: apply,
                }
            } else {
                Request::Switch {
                    minutes,
                    adopt,
                    exclude,
                    existing,
                    target,
                    enable: !disable,
                    review: apply,
                }
            }
        }
        None if args.ssh.is_some() => Request::Scan,
        None => {
            #[cfg(all(feature = "desktop", not(target_os = "macos")))]
            if let Err(e) = installation::launcher::install(true) {
                eprintln!("Could not register RigRune in the application menu: {e}");
            }
            #[cfg(feature = "desktop")]
            return tauri::Builder::default()
                .invoke_handler(tauri::generate_handler![
                    library,
                    crate::library::accounts::signin::open_login
                ])
                .run(tauri::generate_context!())
                .map_err(Into::into);
            #[cfg(not(feature = "desktop"))]
            anyhow::bail!("Choose a subcommand or build with --features desktop")
        }
    };
    client::write_line(client()?.call(req)?)
}

#[test]
fn command_tree_is_consistent() {
    use clap::CommandFactory;
    Args::command().debug_assert();
}
