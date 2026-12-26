use super::{client::*, *};
use crate::library::accounts::{self, signin};
use anyhow::{Context, bail, ensure};
use rustix::{event, termios};
use serde_json::json;
use std::{
    io::{self, BufRead, IsTerminal},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

#[derive(Subcommand)]
pub(super) enum Account {
    /// Show identity, current limits, configured providers and saved logins
    Status { harness: String },
    /// Start browser/device login or the native provider picker
    #[command(visible_alias = "add")]
    Login {
        harness: String,
        /// OpenCode or Kilo provider ID
        #[arg(long)]
        provider: Option<String>,
        /// Prefill a Claude Code address
        #[arg(long, conflicts_with = "save_current")]
        email: Option<String>,
        /// Save the current Codex, Claude or Antigravity sign-in first
        #[arg(long)]
        save_current: bool,
        /// Run the native CLI in this terminal
        #[arg(long,conflicts_with_all=["save_current","detach"])]
        native: bool,
        /// Open the validated sign-in page in this computer’s browser
        #[arg(long,conflicts_with_all=["native","detach"])]
        open: bool,
        /// Return the session ID for poll, submit and cancel
        #[arg(long)]
        detach: bool,
    },
    /// Read a detached sign-in prompt or completion
    Poll { harness: String, session: String },
    /// Submit a detached authorization code from stdin
    Submit { harness: String, session: String },
    /// Cancel a detached login and wait for recovery
    Cancel { harness: String, session: String },
    /// Switch the harness default to an existing saved account
    Switch { harness: String, name: String },
    /// Restore the previous login after an interrupted switch
    Recover { harness: String },
    /// Show saved resets, and when the limits refilled before
    ///
    /// Days are in UTC. Codex's own logs tell how its limits refilled before
    /// you had RigRune. For other harnesses, the history starts when RigRune
    /// first reads their limits.
    Resets {
        harness: String,
        /// How far to look back
        #[arg(long,default_value="90",value_parser=clap::value_parser!(u16).range(1..=366))]
        days: u16,
    },
    /// Use a reset that OpenAI saved on your Codex account
    ///
    /// It refills the limits at once, and you can't take it back. Of several,
    /// it uses the one that expires first.
    UseReset {
        harness: String,
        #[arg(long)]
        yes: bool,
    },
    /// Sign out in the current terminal
    Logout { harness: String },
    /// Run a harness's native account manager
    Manage { harness: String },
    /// Set a display label. Use an empty label to clear it
    Label {
        harness: String,
        name: String,
        label: String,
        #[arg(long)]
        plan: Option<String>,
    },
    /// Remove a remembered name without deleting any sign-in
    Forget { harness: String, name: String },
}
/// Saved-account switching is on unless the person at this device turned it
/// off in Settings or with this preference.
pub(super) const SWITCHING: &str = "accounts:switching";
fn require_switching() -> Result<()> {
    ensure!(
        preferences()?[SWITCHING] != false,
        "Saved account switching is off on this device. \
         To turn it on, run: rigrune settings set {SWITCHING} on"
    );
    Ok(())
}
pub(super) fn label_key(tool: &str, name: &str, plan: Option<&str>) -> String {
    format!(
        "account:identity-label:{}",
        json!([
            tool,
            name.trim().to_lowercase(),
            plan.map(str::to_lowercase)
        ])
    )
}
fn action(c: &Client, label: &str, op: &str, email: Option<String>) -> Result<Value> {
    c.call(Request::AccountAction {
        provider: label.into(),
        operation: op.into(),
        email,
        service: None,
    })
}
fn use_reset(c: &Client, label: &str, yes: bool) -> Result<()> {
    ensure!(
        label == "Codex",
        "RigRune can only use saved resets of Codex. For Claude, open https://claude.ai/settings/usage"
    );
    let report = c.call(Request::Accounts {
        harnesses: Some(vec![label.into()]),
    })?;
    let account = &report["accounts"][0];
    let name = account["name"]
        .as_str()
        .context("Codex isn't signed in with a ChatGPT account")?;
    let count = account["resets"]["count"].as_u64();
    let count = count.context("Codex didn't say how many resets are saved")?;
    ensure!(count > 0, "There is no saved reset on {}", safe(name));
    let used = account["limits"].as_array().into_iter().flatten();
    let used = used
        .map(|l| format!("{} {}", super::reports::window(l), super::reports::used(l)))
        .collect::<Vec<_>>();
    if !yes {
        eprintln!("{}: {}", safe(name), used.join(", "));
    }
    let which = match count {
        1 => "your only saved reset".to_owned(),
        n => format!("one of your {n} saved resets"),
    };
    confirm(&format!("Use {which} now? You can't take this back."), yes)?;
    let result = action(c, label, "use-reset", Some(name.to_owned()))?;
    c.say(&result, || {
        let left = match result["left"].as_u64() {
            Some(1) => "1 is left".into(),
            left => format!("{} are left", left.unwrap_or_default()),
        };
        match text(&result["outcome"]) {
            "earlier" => format!(
                "The try before this one worked after all, so this one used no reset. {left}."
            ),
            _ => format!("Your Codex limits are refilled. {left}."),
        }
    })
}
fn native(
    c: &Client,
    bin: &str,
    op: &str,
    email: Option<&str>,
    provider: Option<&str>,
) -> Result<()> {
    ensure!(
        c.host.is_none(),
        "Native interactive commands require a local terminal"
    );
    let home = Library::local()?.home;
    let path = accounts::binary(&home, bin).context("CLI not installed")?;
    let args = accounts::action_args(bin, op, email, provider)?;
    let status = std::process::Command::new(path)
        .args(args)
        .current_dir(home)
        .status()?;
    ensure!(status.success(), "Harness exited with {status}");
    Ok(())
}
struct Login<'a> {
    client: &'a Client,
    label: &'a str,
    id: String,
}
impl Login<'_> {
    fn send(&self, op: &str, code: Option<String>) -> Result<Value> {
        self.client.call(Request::SignIn(signin::Request {
            provider: self.label.into(),
            operation: op.into(),
            session: Some(self.id.clone()),
            code,
            email: None,
        }))
    }
    fn cancel(&self) -> Result<Value> {
        let mut step = self.send("cancel", None)?;
        while step["state"] == "cancelling" {
            thread::sleep(Duration::from_millis(150));
            step = self.send("poll", None)?
        }
        if step["error"] == "Sign-in cancelled" {
            return Ok(json!({"state":"cancelled"}));
        }
        ensure!(step["state"] == "done", "{}", safe(text(&step["error"])));
        Ok(step)
    }
    fn follow(&self, bin: &str, stop: &AtomicBool, open: bool) -> Result<Value> {
        let mut shown = false;
        let mut prompt = None;
        loop {
            let mut code = None;
            if prompt.is_some() {
                let stdin = io::stdin();
                let mut fds = [event::PollFd::new(&stdin, event::PollFlags::IN)];
                if event::poll(
                    &mut fds,
                    Some(&event::Timespec {
                        tv_sec: 1,
                        tv_nsec: 0,
                    }),
                )
                .unwrap_or_default()
                    > 0
                {
                    let mut raw = String::new();
                    stdin.lock().take(4097).read_line(&mut raw)?;
                    drop(prompt.take());
                    ensure!(!raw.trim().is_empty(), "Sign-in cancelled");
                    code = Some(raw.trim().into());
                }
            }
            ensure!(!stop.load(Ordering::Relaxed), "Sign-in cancelled");
            let step = self.send(if code.is_some() { "submit" } else { "poll" }, code)?;
            match text(&step["state"]) {
                "done" => return Ok(step),
                "failed" => return Ok(step),
                "invalid" => bail!("Invalid authorization code"),
                "prompt" if !shown => {
                    let url = text(&step["url"]);
                    ensure!(
                        signin::prompt::allowed(bin, url)
                            && !url.chars().any(|c| c.is_control() || c.is_whitespace()),
                        "Unexpected authorization link"
                    );
                    eprintln!("Approve {} on {}\n{url}", self.label, self.client.place());
                    if open && let Err(e) = signin::open_login(self.label.into(), url.to_owned()) {
                        eprintln!("{e}")
                    }
                    if step["manual"] == true {
                        prompt = Some(Hidden::new()?);
                        eprint!("Paste authorization code if prompted, or wait for approval > ");
                    } else {
                        eprintln!("Device code  {}", safe(text(&step["deviceCode"])))
                    }
                    shown = true;
                }
                "prompt" | "waiting" | "starting" => {}
                _ => bail!("Unexpected login response"),
            }
            if prompt.is_none() {
                thread::sleep(Duration::from_millis(if self.client.host.is_some() {
                    1600
                } else {
                    500
                }))
            }
        }
    }
}
// Keep polling for browser callbacks while waiting for an optional pasted code.
struct Hidden(Option<termios::Termios>);
impl Hidden {
    fn new() -> Result<Self> {
        let stdin = io::stdin();
        if !stdin.is_terminal() {
            return Ok(Self(None));
        }
        let old = termios::tcgetattr(&stdin)?;
        let mut mode = old.clone();
        mode.local_modes.remove(termios::LocalModes::ECHO);
        termios::tcsetattr(&stdin, termios::OptionalActions::Now, &mode)?;
        Ok(Self(Some(old)))
    }
}
impl Drop for Hidden {
    fn drop(&mut self) {
        if let Some(mode) = &self.0 {
            let _ = termios::tcsetattr(io::stdin(), termios::OptionalActions::Now, mode);
        }
        eprintln!();
    }
}
pub(super) fn run(c: &Client, cmd: Account) -> Result<()> {
    use Account::*;
    let harness = match &cmd {
        Status { harness }
        | Login { harness, .. }
        | Poll { harness, .. }
        | Submit { harness, .. }
        | Cancel { harness, .. }
        | Switch { harness, .. }
        | Recover { harness }
        | Resets { harness, .. }
        | UseReset { harness, .. }
        | Logout { harness }
        | Manage { harness }
        | Label { harness, .. }
        | Forget { harness, .. } => harness,
    };
    let (label, bin) = tool(harness)?;
    let result = match cmd {
        Status { .. } => {
            return super::reports::accounts(c, vec![label.into()], false, Default::default());
        }
        Manage { .. } => return native(c, bin, "manage", None, None),
        Logout { .. } => return native(c, bin, "logout", None, None),
        Recover { .. } => action(c, label, "recover", None)?,
        Resets { days, .. } => return super::reports::resets(c, label, days),
        UseReset { yes, .. } => return use_reset(c, label, yes),
        Switch { name, .. } => {
            require_switching()?;
            action(c, label, "activate", Some(name)).with_context(|| {
                format!("Can't switch. rigrune accounts {bin} shows which sign-ins are saved")
            })?
        }
        Label {
            name,
            label: value,
            plan,
            ..
        } => {
            ensure!(c.host.is_none(), "Account labels are local preferences");
            set(&label_key(label, &name, plan.as_deref()), json!(value))?;
            json!({"label":value})
        }
        Forget { name, .. } => {
            ensure!(c.host.is_none(), "Remembered names are local preferences");
            let key = "accounts:local-identities";
            let mut rows = preferences()?[key].as_array().cloned().unwrap_or_default();
            let count = rows.len();
            rows.retain(|r| r["tool"] != label || !text(&r["name"]).eq_ignore_ascii_case(&name));
            ensure!(
                rows.len() < count,
                "No matching remembered name. Saved sign-ins must be activated and signed out."
            );
            set(key, json!(rows))?;
            json!({"forgot":name})
        }
        Poll { session, .. } => self::Login {
            client: c,
            label,
            id: session,
        }
        .send("poll", None)?,
        Cancel { session, .. } => self::Login {
            client: c,
            label,
            id: session,
        }
        .cancel()?,
        Submit { session, .. } => {
            let _hidden = Hidden::new()?;
            let mut code = String::new();
            io::stdin().read_line(&mut code)?;
            self::Login {
                client: c,
                label,
                id: session,
            }
            .send("submit", Some(code.trim().into()))?
        }
        Login {
            provider,
            email,
            save_current,
            open,
            native: direct,
            detach,
            ..
        } => {
            if direct || !signin::supported(bin) {
                ensure!(
                    !save_current && !detach && !open,
                    "This harness requires a native login"
                );
                return native(c, bin, "login", email.as_deref(), provider.as_deref());
            }
            ensure!(
                provider.is_none(),
                "Only OpenCode and Kilo accept --provider"
            );
            ensure!(
                email.is_none() || bin == "claude",
                "Only Claude accepts --email"
            );
            let stop = Arc::new(AtomicBool::new(false));
            for sig in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
                signal_hook::flag::register(sig, stop.clone())?;
            }
            if save_current {
                require_switching()?;
            }
            let email = if save_current {
                let status = action(c, label, "identity", None)?;
                Some(
                    status["name"]
                        .as_str()
                        .context("No current sign-in")?
                        .to_owned(),
                )
            } else {
                email
            };
            let start = c.call(Request::SignIn(signin::Request {
                provider: label.into(),
                operation: if save_current { "park" } else { "start" }.into(),
                email,
                code: None,
                session: None,
            }))?;
            if detach {
                return c.print(&start);
            }
            let login = self::Login {
                client: c,
                label,
                id: start["session"].as_str().context("Missing session")?.into(),
            };
            match login.follow(bin, &stop, open) {
                Ok(result) if result["state"] == "failed" => {
                    bail!("{}", safe(text(&result["error"])))
                }
                Ok(result) => result,
                Err(error) => {
                    if let Err(cleanup) = login.cancel() {
                        eprintln!("Check sign-in status on {}. {cleanup}", c.place())
                    }
                    return Err(error);
                }
            }
        }
    };
    if !c.json && result["state"] == "done" {
        return write_line(format!("{label} sign-in complete on {}.", c.place()));
    }
    if !c.json && result == json!({}) {
        write_line(format!("{label} account updated on {}.", c.place()))
    } else {
        c.print(&result)
    }
}
