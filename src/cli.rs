mod remote;

use crate::{Library, Request, Target};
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
        None => Library::local()?.execute(request),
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
#[command(about = "Organize agent skills and MCP servers")]
struct Args {
    /// Run on a trusted OpenSSH alias with RigRune installed
    #[arg(long)]
    ssh: Option<String>,
    /// Remote installation ID returned by scan (required for changes)
    #[arg(long, requires = "ssh")]
    identity: Option<String>,
    #[command(subcommand)]
    cmd: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    #[command(hide = true)]
    ServeStdio,
    /// Disable assignments whose time limit has elapsed on this machine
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
    /// Review a collection assignment. Repeat with --apply REVIEW to commit
    Switch {
        group: String,
        #[arg(long)]
        harness: String,
        #[arg(long)]
        project: Option<PathBuf>,
        #[arg(long)]
        disable: bool,
        /// Update an active assignment to match current collection membership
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
        /// Exclude a resource ID from this assignment
        #[arg(long)]
        exclude: Vec<String>,
        #[arg(long)]
        apply: Option<String>,
    },
}

pub(crate) fn run() -> Result<()> {
    let args = Args::parse();
    let req = match args.cmd {
        Some(Command::Expire) => Request::Expire,
        Some(Command::ServeStdio) => return remote::serve(),
        Some(Command::Scan) => Request::Scan,
        Some(Command::Pack { group }) => Request::Pack { group },
        Some(Command::Merge { group, apply }) => {
            let mut data = String::new();
            std::io::stdin()
                .take(16_000_001)
                .read_to_string(&mut data)?;
            anyhow::ensure!(data.len() <= 16_000_000, "Collection input too large");
            crate::mcp::unique_json(&data)?;
            Request::Merge {
                group,
                package: serde_json::from_str(&data)?,
                review: apply,
            }
        }
        Some(Command::Request) => serde_json::from_reader(std::io::stdin().take(8_000_000))?,
        Some(Command::Restore { id }) => Request::Restore { id },
        Some(Command::Switch {
            minutes,
            adopt,
            exclude,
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
                harness,
                project,
            };
            let exclude = exclude.into_iter().collect::<BTreeSet<_>>();
            if refresh {
                Request::Refresh {
                    target,
                    adopt,
                    exclude: (reset_exclusions || !exclude.is_empty()).then_some(exclude),
                    review: apply,
                }
            } else {
                Request::Switch {
                    minutes,
                    adopt,
                    exclude,
                    target,
                    enable: !disable,
                    review: apply,
                }
            }
        }
        None if args.ssh.is_some() => Request::Scan,
        None => {
            #[cfg(feature = "desktop")]
            return tauri::Builder::default()
                .invoke_handler(tauri::generate_handler![library])
                .run(tauri::generate_context!())
                .map_err(Into::into);
            #[cfg(not(feature = "desktop"))]
            anyhow::bail!("Choose a subcommand or build with --features desktop")
        }
    };
    let output = dispatch(req, args.ssh, args.identity)?;
    if let Err(e) = writeln!(std::io::stdout().lock(), "{output}")
        && e.kind() != std::io::ErrorKind::BrokenPipe
    {
        return Err(e.into());
    }
    Ok(())
}
