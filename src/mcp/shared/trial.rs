//! Try the servers that a deployment adds before it goes ahead, so a broken
//! one shows here and not in the next session of every harness.
use super::{Mode, Probe, consolidate, lookup};
use crate::{State, inventory::Inventory};
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    env,
    ffi::{OsStr, OsString},
    fs,
    io::Write,
    os::unix::ffi::OsStringExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// A server, and the project it's added to.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Added {
    pub id: String,
    pub name: String,
    pub project: Option<PathBuf>,
}

/// One that doesn't work, and why.
#[derive(Serialize, Deserialize)]
pub struct Failed {
    #[serde(flatten)]
    server: Added,
    reason: String,
}

enum Attempt {
    Start(Box<Probe>),
    Reach(String),
    /// Only a harness can fill in its address.
    Skip,
}

pub struct Trial(Vec<(Added, Result<Attempt>)>);

fn attempt(inv: &Inventory, state: &State, home: &Path, server: &Added) -> Result<Attempt> {
    let item = consolidate::source(inv, &server.id)?;
    let definition = item.server.as_ref();
    if definition.is_some_and(|server| server["command"].is_null()) {
        let url = crate::mcp::canonical(item)?["url"]
            .as_str()
            .map(str::to_owned);
        let plain = url.filter(|url| !url.contains(['{', '$']));
        return Ok(plain.map_or(Attempt::Skip, Attempt::Reach));
    }
    let global = lookup(&state.sharing, &server.id).is_some_and(|s| s.mode == Mode::Global);
    let project = server.project.as_deref().filter(|_| !global);
    let probe = Probe::prepare(inv, state, &server.id, home, project)?;
    Ok(Attempt::Start(Box::new(probe)))
}

impl Trial {
    pub fn prepare(inv: &Inventory, state: &State, home: &Path, servers: Vec<Added>) -> Self {
        let servers = servers.into_iter().map(|server| {
            let attempt = attempt(inv, state, home, &server);
            (server, attempt)
        });
        Self(servers.collect())
    }

    /// Say which ones don't work. They start side by side.
    pub fn run(self, hide: bool) -> Vec<Failed> {
        let tried = self.0.into_iter().map(|(server, attempt)| {
            let attempt = std::sync::Mutex::new(Some(attempt));
            (server, attempt)
        });
        let tried = tried.collect::<Vec<_>>();
        let failed = crate::system::each(&tried, |(server, attempt)| {
            let attempt = attempt.lock().ok()?.take()?;
            let error = attempt.and_then(|attempt| match attempt {
                Attempt::Skip => Ok(()),
                Attempt::Reach(url) => reach(&url),
                Attempt::Start(probe) => {
                    let review = probe.review().to_owned();
                    probe.run(&review, hide).map(|_| ())
                }
            });
            let reason = error.err()?.to_string();
            let server = server.clone();
            Some(Failed { server, reason })
        });
        failed.into_iter().flatten().collect()
    }
}

/// Try the servers that failed once more as a terminal would start them. The
/// app and a connection from another machine can lack its PATH and keys.
pub fn retry(failed: Vec<Failed>) -> Vec<Failed> {
    if failed.is_empty() {
        return failed;
    }
    let again = || -> Option<Vec<Failed>> {
        let servers = failed.iter().map(|f| &f.server).collect::<Vec<_>>();
        let request = json!({"action": "mcptry", "servers": servers, "again": true});
        let mut child = Command::new(crate::system::program().ok()?)
            .arg("request")
            .env_clear()
            .envs(terminal()?)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let sent = child
            .stdin
            .take()?
            .write_all(request.to_string().as_bytes());
        let out = child.wait_with_output().ok()?;
        sent.ok()?;
        let mut answer: Value = serde_json::from_slice(&out.stdout).ok()?;
        serde_json::from_value(answer["failed"].take()).ok()
    };
    again().unwrap_or(failed)
}

/// The variables of a new terminal, unless this runs in one.
fn terminal() -> Option<BTreeMap<OsString, OsString>> {
    const MARK: &[u8] = b"rigrune-variables\n";
    let shell = PathBuf::from(env::var_os("SHELL")?);
    if !shell.is_absolute() || fs::File::open("/dev/tty").is_ok() {
        return None;
    }
    let out = crate::system::limited(&shell, 1, 10)
        .args(["-l", "-i", "-c", "echo rigrune-variables; /usr/bin/env -0"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    // Start-up files can print something first.
    let start = out.stdout.windows(MARK.len()).position(|w| w == MARK)?;
    let mut vars = out.stdout[start + MARK.len()..]
        .split(|&byte| byte == 0)
        .filter_map(|line| {
            let end = line.iter().position(|&byte| byte == b'=')?;
            let text = |bytes: &[u8]| OsString::from_vec(bytes.to_vec());
            Some((text(&line[..end]), text(&line[end + 1..])))
        })
        .collect::<BTreeMap<_, _>>();
    // It has to be the same library.
    for name in ["HOME", "XDG_DATA_HOME", "XDG_CONFIG_HOME"] {
        vars.remove(OsStr::new(name));
        vars.extend(env::var_os(name).map(|value| (name.into(), value)));
    }
    Some(vars)
}

/// Whether a remote server answers. One that wants a sign-in does, and the
/// harness takes care of that.
fn reach(url: &str) -> Result<()> {
    // Without a name and password that the address may carry.
    let host = url.split('/').nth(2).unwrap_or(url);
    let host = host.rsplit('@').next().unwrap_or(host);
    let hello = json!({
        "jsonrpc": "2.0",
        "id": 0,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-11-25",
            "capabilities": {},
            "clientInfo": {"name": "RigRune", "version": env!("CARGO_PKG_VERSION")},
        },
    });
    let ask = |more: &[&str]| -> Result<(u16, Option<i32>)> {
        let out = Command::new(crate::system::tool("curl"))
            .args(["-q", "--silent", "--location"])
            .args(["--proto", "=http,https", "--proto-redir", "=https"])
            .args(["--connect-timeout", "8", "--max-time", "15"])
            .args(["--user-agent", "RigRune", "--output", "/dev/null"])
            .args(["--write-out", "%{http_code}"])
            .args(more)
            .args(["--", url])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()?;
        let code = String::from_utf8_lossy(&out.stdout).trim().parse();
        Ok((code.unwrap_or(0), out.status.code()))
    };
    let (mut code, exit) = ask(&[
        "--header",
        "Content-Type: application/json",
        "--header",
        "Accept: application/json, text/event-stream",
        "--data",
        &hello.to_string(),
    ])?;
    if code == 404 {
        // Older servers only answer when a client listens.
        code = ask(&["--header", "Accept: text/event-stream"])?.0;
    }
    match (code, exit) {
        (0, Some(6)) => bail!("Can't find {host}. Check the address and your connection."),
        (0, Some(28)) => bail!("{host} doesn't answer. Check the address and your connection."),
        (0, Some(35 | 51 | 58 | 60)) => bail!("{host} has no valid certificate."),
        (0, _) => bail!("Can't connect to {host}. Check the address and your connection."),
        (404 | 410, _) => bail!("{host} has nothing at this address ({code})."),
        (500.., _) => bail!("{host} answered with an error ({code})."),
        _ => Ok(()),
    }
}
