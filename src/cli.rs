mod abilities;
mod accounts;
mod cleanup;
mod client;
mod complete;
mod config;
mod deploy;
mod discover;
mod help;
mod identities;
mod installation;
mod machines;
mod mcp;
mod memory;
mod names;
mod pairing;
mod permissions;
mod preferences;
mod profile;
mod project;
mod remote;
mod replies;
mod reports;
mod review;
mod rows;
mod run;
mod sessions;
mod settings;
mod suggest;
mod sync;
mod trial;
mod workspace;
use client::Client;

use crate::{Library, Request};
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

/// `base` is the number of the library that the window holds, for [`replies`].
#[cfg(feature = "desktop")]
#[tauri::command]
async fn library(
    request: Request,
    host: Option<String>,
    identity: Option<String>,
    base: Option<String>,
) -> std::result::Result<tauri::ipc::Response, String> {
    let answer = move || {
        let base = base.unwrap_or_default();
        match host {
            Some(host) => remote::show(&host, identity, request, &base),
            None if matches!(request, Request::Machine(_) | Request::Release { .. }) => {
                Ok(serde_json::to_string(&dispatch(request, None, None)?)?)
            }
            None => replies::here(Library::local()?, request, &base),
        }
    };
    tauri::async_runtime::spawn_blocking(answer)
        .await
        .map_err(|_| "Library worker stopped".to_owned())?
        .map(tauri::ipc::Response::new)
        .map_err(|e: anyhow::Error| format!("{e:#}"))
}

#[derive(Parser)]
#[command(
    version,
    about = "Manage skills, agents, MCP servers and accounts across coding harnesses"
)]
struct Args {
    /// Run on another machine, added with rigrune machine add
    #[arg(long, global = true, display_order = 100, value_name = "MACHINE")]
    ssh: Option<String>,
    /// The installation ID to expect there, if you haven't added it
    #[arg(long, global = true, display_order = 101, requires = "ssh")]
    identity: Option<String>,
    /// Print compact JSON for scripts
    #[arg(long, global = true, display_order = 102)]
    json: bool,
    #[command(subcommand)]
    cmd: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    #[command(flatten)]
    Reports(reports::Reports),
    /// Sign in, save accounts and switch between them
    #[command(subcommand)]
    Account(accounts::Account),
    #[command(flatten)]
    Workspace(workspace::Workspace),
    #[command(flatten)]
    Changes(deploy::Changes),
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
    /// Print a script that completes commands and names when you press Tab
    #[command(
        after_help = "Add the line for your shell to its startup file:\n  bash  source <(rigrune completions bash)\n  zsh   source <(rigrune completions zsh)\n  fish  rigrune completions fish | source"
    )]
    Completions {
        #[arg(value_name = "SHELL", value_parser = ["bash", "zsh", "fish", "elvish"])]
        shell: String,
    },
    /// Check for a newer RigRune
    SelfUpdate {
        /// Install this version with Cargo
        #[arg(long)]
        apply: Option<semver::Version>,
    },
    /// Add, check and share MCP servers
    #[command(subcommand)]
    Mcp(mcp::Mcp),
    /// Stop harnesses from running a command, or make them ask first
    #[command(
        after_help = "Examples:\n  rigrune permissions\n  rigrune permissions block \"git push\"\n  rigrune permissions ask \"npm publish\" claude codex\n  rigrune permissions copy claude\nA rule covers every command that starts with these words. It keeps a harness from doing something by accident. It isn't a wall: the same thing written another way, such as git -C . push, gets past it.\nSome harnesses skip ask when you start them with everything approved. Block always holds."
    )]
    Permissions(permissions::Command),
    /// Choose settings once for every harness
    #[command(
        after_help = "Examples:\n  rigrune config\n  rigrune config set effort high\n  rigrune config set approvals ask codex,claude\n  rigrune config copy claude\n  rigrune config show codex\nThe config is a file, config.toml in RigRune's folder. rigrune config edit opens it. RigRune writes each setting to the harness's own files under the name it has there, after a review, and rigrune undo takes it back. Start a new session afterwards."
    )]
    Config(config::Command),
    /// Switch between sets of deployments that you saved under a name
    #[command(
        after_help = "Examples:\n  rigrune profile save Frontend\n  rigrune profile Writing\n  rigrune profile\nA profile is what is deployed in Home: which collections, in which harnesses. Switching removes and deploys what differs, after one review, and rigrune undo takes it back. Projects keep what they have. Sessions that are open may need a restart."
    )]
    Profile(profile::Command),
    /// Deploy the collections that suit a project, or set it up from its apm.yml
    #[command(
        subcommand,
        after_help = "Examples:\n  rigrune project suggest\n  rigrune project suggest ~/work/shop --skip Docker\n  rigrune project suggest --ask claude\n  rigrune project install\n  rigrune project save Frontend ~/work/shop\nSuggestions are what public projects with the same technologies use most, out of your library. apm.yml is the project file of Microsoft's Agent Package Manager (APM). It lists the skills, agents, commands and MCP servers that a project uses. Commit it, and others get the same ones with either program."
    )]
    Project(project::Command),
    /// Keep skills only in the harnesses that use them
    #[command(
        after_help = "Examples:\n  rigrune cleanup\n  rigrune cleanup --unused\n  rigrune cleanup design --keep codex,claude\nMost harnesses read ~/.agents/skills, so one skill there loads in all of them. This moves skills into RigRune's library and deploys each one only where you used it in the last 30 days, or where --keep says. You review it first, and rigrune undo puts everything back."
    )]
    Cleanup(cleanup::Command),
    /// Start a harness with a collection it has for this run only
    #[command(
        after_help = "Examples:\n  rigrune run codex --with Research\n  rigrune run claude --with Research -p \"Which papers cite this one?\"\n  rigrune run codex --with Review --with docs -p \"Review my last commit\" -- --model gpt-5.5\n  rigrune run codex --or claude --with Review -p \"Review my last commit\"\n  rigrune run claude --wait -p - < task.md\nThe harness keeps its own settings, sign-in and permissions, and nothing is deployed. A sandboxed or headless harness may refuse to use a tool. Pass its own options after -- to allow it."
    )]
    Run(run::Start),
    /// Try prompts and see which harnesses open a skill
    #[command(
        after_help = "Examples:\n  rigrune test pdf-forms \"Fill in this form\"\n  rigrune test pdf-forms \"Fill in this form\" \"Merge two files\" --harness codex,claude\nEach prompt starts one session in each harness, which uses your quota there. A harness starts in an empty folder with the skills it has in Home, can read files but not change them or run commands, and stops once the skill is open. A skill it doesn't have is there for the test only."
    )]
    Test(trial::Command),
    /// Read, edit and delete the notes that Claude Code keeps for itself
    #[command(
        after_help = "Examples:\n  rigrune memory\n  rigrune memory list ports\n  rigrune memory show commit-rules\n  rigrune memory use commit-rules\n  rigrune memory use commit-rules codex,gemini --delete\n  rigrune memory delete shop/ports\nClaude Code calls this auto memory. It's on unless its settings turn it off. rigrune undo takes back a change."
    )]
    Memory(memory::Command),
    /// Search, read and resume the sessions of every harness
    #[command(
        after_help = "Examples:\n  rigrune sessions\n  rigrune sessions login bug\n  rigrune sessions migration --harness codex --project shop\n  rigrune sessions show 01a2a8c3\n  rigrune sessions resume 01a2a8c3\nA search finds sessions with all of the words. RigRune keeps a copy of the messages on this computer for that, without secrets and tool calls. rigrune settings set sessions:search off deletes it."
    )]
    Sessions(sessions::Command),
    /// Run a hook written for another harness
    #[command(subcommand)]
    Hook(HookCommand),
    /// Print everything RigRune knows on this machine
    Scan,
    /// Keep collections the same on several computers through a Git repository
    #[command(
        after_help = "Start with an empty private repository:\n  rigrune sync connect OWNER/NAME\nRun the same command on the next computer. After that, rigrune sync is enough."
    )]
    Sync(sync::Command),
    /// Write a collection to stdout to share it
    ///
    /// RigRune takes out what looks like a secret and says where. Read it
    /// through before you send it to anyone.
    Pack { group: String },
    /// Add a shared collection from stdin, after a review
    Merge {
        group: String,
        #[command(flatten)]
        consent: review::Consent,
    },
    /// Answer one JSON request from stdin, as the app does
    Request,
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

/// Commands by what someone wants to do, for `rigrune --help`.
const TASKS: [(&str, &[&str]); 8] = [
    (
        "Library",
        &[
            "list",
            "create",
            "copy",
            "inspect",
            "edit",
            "test",
            "external",
            "label",
            "filter",
            "collections",
            "collection",
            "organize",
            "sessions",
            "memory",
            "path",
            "root",
        ],
    ),
    (
        "Find and install",
        &[
            "search",
            "recommend",
            "browse",
            "install",
            "install-mcp",
            "imports",
        ],
    ),
    (
        "Deploy",
        &[
            "deploy",
            "project",
            "profile",
            "cleanup",
            "run",
            "teach",
            "deployments",
            "history",
            "undo",
            "expire",
            "deployment",
            "permissions",
            "config",
            "compat",
        ],
    ),
    ("MCP servers and hooks", &["mcp", "hook"]),
    (
        "Accounts and usage",
        &["accounts", "account", "usage", "context", "budget"],
    ),
    (
        "Machines",
        &[
            "machines", "machine", "pair", "compare", "sync", "pack", "merge",
        ],
    ),
    (
        "Settings",
        &[
            "settings",
            "harnesses",
            "harness",
            "versions",
            "upgrade",
            "completions",
            "self-update",
            "install-launcher",
        ],
    ),
    (
        "For scripts",
        &[
            "scan",
            "catalog",
            "save",
            "configure",
            "batch",
            "outcome",
            "digests",
            "export",
            "import",
            "update",
            "request",
        ],
    ),
];

fn command() -> clap::Command {
    use clap::CommandFactory;
    let command = help::explained(Args::command(), "");
    let mut tasks = String::new();
    for (title, names) in TASKS {
        tasks += &format!("{title}:\n");
        // Some commands are only in some builds.
        for found in names.iter().filter_map(|n| command.find_subcommand(n)) {
            let about = found.get_about().cloned().unwrap_or_default();
            tasks += &format!("  {:16} {about}\n", found.get_name());
        }
        tasks += "\n";
    }
    command.help_template(format!(
        "{{about}}\n\n{{usage-heading}} {{usage}}\n\n{tasks}Options:\n{{options}}\n\nRun rigrune COMMAND --help for details. Guides: https://pitchaya-s.github.io/rigrune/"
    ))
}

pub(crate) fn run() -> Result<()> {
    use clap::FromArgMatches;
    complete::answer();
    let args = Args::from_arg_matches(&command().get_matches()).unwrap_or_else(|e| e.exit());
    let client = || Client::new(args.ssh.clone(), args.identity.clone(), args.json);
    let req = match args.cmd {
        Some(Command::Reports(cmd)) => return reports::run(&client()?, cmd),
        Some(Command::Account(cmd)) => return accounts::run(&client()?, cmd),
        Some(Command::Discover(cmd)) => return discover::run(&client()?, cmd),
        Some(Command::Changes(cmd)) => return deploy::run(&client()?, cmd),
        Some(Command::Workspace(cmd)) => return workspace::run(&client()?, cmd),
        Some(Command::Settings(cmd)) => return settings::run(&client()?, cmd),
        #[cfg(all(feature = "desktop", not(target_os = "macos")))]
        Some(Command::InstallLauncher) => {
            anyhow::ensure!(args.ssh.is_none(), "Register the launcher locally");
            let path = installation::launcher::install(false)?;
            return client::write_line(serde_json::json!({"launcher":path}));
        }
        Some(Command::Completions { shell }) => return complete::script(&shell),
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
        Some(Command::Mcp(cmd)) => return mcp::run(&client()?, cmd),
        Some(Command::Sync(cmd)) => return sync::run(&client()?, cmd),
        Some(Command::Profile(cmd)) => return profile::run(&client()?, cmd),
        Some(Command::Project(cmd)) => return project::run(&client()?, cmd),
        Some(Command::Cleanup(cmd)) => return cleanup::run(&client()?, cmd),
        Some(Command::Run(cmd)) => return run::run(&client()?, cmd),
        Some(Command::Test(cmd)) => return trial::run(&client()?, cmd),
        Some(Command::Memory(cmd)) => return memory::run(&client()?, cmd),
        Some(Command::Sessions(cmd)) => return sessions::run(&client()?, cmd),
        Some(Command::Permissions(cmd)) => return permissions::run(&client()?, cmd),
        Some(Command::Config(cmd)) => return config::run(&client()?, cmd),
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
        Some(Command::Pack { group }) => {
            let c = client()?;
            let scan = c.call(Request::Scan)?;
            let group = names::Names::new(&c, &scan).group(&group)?;
            return client::share(&c, c.call(Request::Pack { group })?);
        }
        Some(Command::Merge { group, consent }) => {
            let package = client::read_json::<crate::package::Package>()?;
            let heading = format!("Add to {group}");
            return review::run(&client()?, consent, &heading, |review| Request::Merge {
                group: group.clone(),
                package: package.clone(),
                review,
            });
        }
        Some(Command::Request) => serde_json::from_reader(std::io::stdin().take(8_000_000))?,
        None if args.ssh.is_some() => Request::Scan,
        None => {
            #[cfg(all(feature = "desktop", not(target_os = "macos")))]
            if let Err(e) = installation::launcher::install(true) {
                eprintln!("Could not register RigRune in the application menu: {e}");
            }
            #[cfg(feature = "desktop")]
            if crate::system::MACOS && installation::detach()? {
                return Ok(());
            }
            #[cfg(feature = "desktop")]
            return tauri::Builder::default()
                .invoke_handler(tauri::generate_handler![
                    library,
                    crate::library::accounts::signin::open_login,
                    crate::system::open_page
                ])
                .run(tauri::generate_context!())
                .map_err(Into::into);
            #[cfg(not(feature = "desktop"))]
            return Ok(command().print_help()?);
        }
    };
    client::write_line(client()?.call(req)?)
}

#[test]
fn command_tree_is_consistent() {
    let command = command();
    let listed = TASKS.iter().flat_map(|(_, names)| names.iter().copied());
    let listed = listed.collect::<Vec<_>>();
    for found in command.get_subcommands().filter(|c| !c.is_hide_set()) {
        let count = listed.iter().filter(|n| **n == found.get_name()).count();
        assert_eq!(count, 1, "{} in rigrune --help", found.get_name());
    }
    command.debug_assert();
}
