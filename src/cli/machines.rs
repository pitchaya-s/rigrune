//! Connection settings RigRune keeps for each machine it adds, so adding one
//! needs no changes to ~/.ssh/config.
//!
//! A machine added by address signs in with your own SSH keys. RigRune keeps
//! its host key and address in `machines/<name>/` and still reads your SSH
//! configuration for everything else. A paired machine uses only the key and
//! host key that pairing set up.

use super::{
    client::{preferences, set, text},
    pairing::{self, Code, Handshake},
    remote,
};
use crate::{Library, Request, library::MachineSetup};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    fs,
    io::Read,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::Duration,
};
use wait_timeout::ChildExt;

/// Prints where RigRune is, `desktop` if Cargo built it with the window, then
/// its version. Non-interactive SSH sessions often leave ~/.cargo/bin and
/// ~/.local/bin off PATH, so try those too.
const FIND_SCRIPT: &str = "sh -c 'for p in rigrune ~/.cargo/bin/rigrune ~/.local/bin/rigrune; do if command -v \"$p\" >/dev/null 2>&1; then echo \"$p\"; grep -qs \"rigrune [^}]*features.:\\[[^]]*desktop\" \"${CARGO_HOME:-$HOME/.cargo}/.crates2.json\" && echo desktop; exec \"$p\" --version; fi; done; exit 127'";

/// RigRune as it is on another machine.
struct Found {
    program: String,
    version: String,
    desktop: bool,
}

/// How RigRune is installed or updated on a machine added by address: with the
/// release this computer runs, because both should have the same one.
fn command(found: Option<&Found>) -> String {
    let desktop = found.is_some_and(|f| f.desktop);
    format!(
        "cargo install --locked --version {}{} rigrune",
        env!("CARGO_PKG_VERSION"),
        if desktop { " --features desktop" } else { "" }
    )
}

/// Whether another machine is ahead of this computer.
fn newer(version: &str) -> bool {
    let parse = semver::Version::parse;
    parse(version)
        .is_ok_and(|v| parse(env!("CARGO_PKG_VERSION")).is_ok_and(|c| v.cmp_precedence(&c).is_gt()))
}

pub(super) struct Profile {
    pub config: PathBuf,
    /// How to start RigRune there: `rigrune`, or a full path.
    pub program: String,
}

fn folder(alias: &str) -> Result<PathBuf> {
    ensure!(remote::alias_ok(alias), "Invalid machine name");
    Ok(Library::local()?.root.join("machines").join(alias))
}

pub(super) fn profile(alias: &str) -> Result<Option<Profile>> {
    let dir = folder(alias)?;
    let config = dir.join("config");
    if !config.is_file() {
        return Ok(None);
    }
    let program = fs::read_to_string(dir.join("program"))
        .map(|s| s.trim().to_owned())
        .ok()
        .filter(|p| p.starts_with('/') && safe_word(p))
        .unwrap_or_else(|| "rigrune".into());
    Ok(Some(Profile { config, program }))
}

fn safe_word(word: &str) -> bool {
    !word.is_empty()
        && word
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"/._-+".contains(&c))
}

/// `word` as one argument for the remote shell.
pub(super) fn shell_word(word: &str) -> String {
    if safe_word(word) {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

/// A path for an OpenSSH configuration file.
fn quote(path: &Path) -> Result<String> {
    let text = path
        .to_str()
        .context("RigRune's data folder isn't valid UTF-8")?;
    ensure!(
        !text.contains(['"', '\n']),
        "RigRune's data folder has quotes in its path"
    );
    Ok(format!("\"{}\"", text.replace('%', "%%")))
}

#[derive(Debug, PartialEq)]
pub(super) struct Address {
    user: Option<String>,
    host: String,
    port: Option<u16>,
}

impl Address {
    /// `host`, `user@host`, `host:port`, `user@[v6]:port` and so on.
    pub fn parse(text: &str) -> Result<Self> {
        let text = text.trim();
        let hint = "Enter an address like build-server, dev@10.0.0.5 or dev@build-server:2222";
        let (user, rest) = match text.split_once('@') {
            Some((user, rest)) => (Some(user), rest),
            None => (None, text),
        };
        let (host, port) = if let Some(rest) = rest.strip_prefix('[') {
            let (host, tail) = rest.split_once(']').context(hint)?;
            let port = match tail {
                "" => None,
                tail => Some(tail.strip_prefix(':').context(hint)?),
            };
            (host, port)
        } else if rest.matches(':').count() == 1 {
            let (host, port) = rest.split_once(':').context(hint)?;
            (host, Some(port))
        } else {
            (rest, None)
        };
        let port = port
            .map(|p| p.parse::<u16>().ok().filter(|p| *p > 0).context(hint))
            .transpose()?;
        ensure!(
            user.is_none_or(pairing::valid_user),
            "Invalid user name in {text}"
        );
        ensure!(pairing::valid_host(host), "{hint}");
        Ok(Self {
            user: user.map(str::to_owned),
            host: host.to_owned(),
            port,
        })
    }

    fn display(&self) -> String {
        let host = if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        let user = self
            .user
            .as_ref()
            .map(|u| format!("{u}@"))
            .unwrap_or_default();
        let port = self.port.map(|p| format!(":{p}")).unwrap_or_default();
        format!("{user}{host}{port}")
    }
}

fn registered() -> Result<Vec<String>> {
    Ok(preferences()?["machines"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|m| text(&m["alias"]).to_owned())
        .collect())
}

fn register(alias: &str, identity: &str) -> Result<()> {
    let prefs = preferences()?;
    let mut machines = prefs["machines"].as_array().cloned().unwrap_or_default();
    ensure!(
        !machines.iter().any(|m| m["alias"] == alias),
        "Machine already registered"
    );
    machines.push(json!({"alias":alias,"identity":identity}));
    set("machines", json!(machines))
}

/// The name a new machine gets, which must not be in use.
fn choose(name: Option<&str>, fallback: &str) -> Result<String> {
    let alias = match name.map(str::trim).filter(|n| !n.is_empty()) {
        Some(name) => name.to_owned(),
        None if remote::alias_ok(fallback) => fallback.to_owned(),
        None => "machine".into(),
    };
    ensure!(
        remote::alias_ok(&alias),
        "Use letters, numbers, dots, dashes or underscores in the name"
    );
    ensure!(
        !registered()?.contains(&alias),
        "A machine called {alias} is already added. Choose another name."
    );
    Ok(alias)
}

/// An empty settings folder for a machine that isn't registered yet.
fn fresh(alias: &str) -> Result<PathBuf> {
    let dir = folder(alias)?;
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)?;
    Ok(dir)
}

fn write(path: &Path, text: &str) -> Result<()> {
    pairing::write_private(path, text)
}

/// Run a command over SSH and collect what it printed.
fn run(mut cmd: Command, timeout: Duration) -> Result<(Option<i32>, String, String)> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("OpenSSH isn't installed")?;
    let read = |mut pipe: Box<dyn Read + Send>| {
        thread::spawn(move || {
            let mut data = Vec::new();
            let _ = pipe.read_to_end(&mut data);
            String::from_utf8_lossy(&data).into_owned()
        })
    };
    let out = read(Box::new(child.stdout.take().context("No output")?));
    let err = read(Box::new(child.stderr.take().context("No output")?));
    let Some(status) = child.wait_timeout(timeout)? else {
        let _ = child.kill();
        let _ = child.wait();
        bail!("The machine stopped responding")
    };
    Ok((
        status.code(),
        out.join().unwrap_or_default(),
        err.join().unwrap_or_default(),
    ))
}

pub(super) fn last_lines(text: &str, count: usize) -> String {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(count)..].join("\n")
}

fn failure(alias: &str, stderr: &str) -> anyhow::Error {
    anyhow::anyhow!(
        "{}",
        remote::explain(stderr, alias, false).unwrap_or_else(|| {
            let detail = last_lines(stderr, 1);
            if detail.is_empty() {
                format!("Couldn't connect to {alias}")
            } else {
                format!("Couldn't connect to {alias}: {detail}")
            }
        })
    )
}

/// RigRune on the machine, if it's there. `label` names the machine in error
/// messages.
fn find(alias: &str, label: &str, first: &[String]) -> Result<Option<Found>> {
    let mut ssh = remote::ssh(alias, first)?;
    ssh.arg(FIND_SCRIPT);
    let (status, out, err) = run(ssh, Duration::from_secs(40))?;
    match status {
        Some(0) => {
            let mut lines = out.lines().map(str::trim).filter(|l| !l.is_empty());
            let program = lines.next().unwrap_or("rigrune").to_owned();
            let mut found = Found {
                program,
                version: String::new(),
                desktop: false,
            };
            for line in lines {
                if line == "desktop" {
                    found.desktop = true;
                } else if let Some(version) = line.strip_prefix("rigrune ") {
                    found.version = version.to_owned();
                }
            }
            Ok(Some(found))
        }
        Some(127) => Ok(None),
        _ => Err(failure(label, &err)),
    }
}

fn remember_program(dir: &Path, program: &str) -> Result<()> {
    let path = dir.join("program");
    if program.starts_with('/') && safe_word(program) {
        write(&path, program)
    } else {
        match fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }
}

/// The fingerprint and key type OpenSSH prints for a known_hosts file.
fn fingerprint(path: &Path) -> Result<(String, String)> {
    let out = Command::new(crate::system::tool("ssh-keygen"))
        .arg("-l")
        .arg("-f")
        .arg(path)
        .output()
        .context("ssh-keygen isn't installed")?;
    ensure!(out.status.success(), "Couldn't read the host key");
    let line = String::from_utf8(out.stdout)?;
    let line = line.lines().next().unwrap_or_default();
    let mut parts = line.split_whitespace();
    let print = parts
        .nth(1)
        .context("Couldn't read the host key")?
        .to_owned();
    let kind = line
        .rsplit_once('(')
        .map(|(_, k)| k.trim_end_matches(')').to_owned())
        .unwrap_or_default();
    Ok((print, kind))
}

/// Keep the host key a check saw, once the person has confirmed it.
fn trust(dir: &Path, confirmed: Option<&str>) -> Result<()> {
    let pending = dir.join("new_host");
    let Ok(lines) = fs::read_to_string(&pending) else {
        return Ok(());
    };
    if !lines.trim().is_empty() {
        let (seen, _) = fingerprint(&pending)?;
        ensure!(
            confirmed == Some(seen.as_str()),
            "Confirm the host key fingerprint {seen} before connecting"
        );
        let known = dir.join("known_hosts");
        let mut text = fs::read_to_string(&known).unwrap_or_default();
        text.push_str(&lines);
        write(&known, &text)?;
    }
    fs::remove_file(&pending)?;
    Ok(())
}

/// Look up an address before trusting it: its host key, if new, and
/// whether RigRune is installed there.
pub(super) fn probe(address: &str, name: Option<&str>) -> Result<Value> {
    let address = Address::parse(address)?;
    let alias = choose(name, &address.host)?;
    let dir = fresh(&alias)?;
    let known = dir.join("known_hosts");
    let mut config = format!("Host {alias}\n");
    if alias != address.host {
        config += &format!("    HostName {}\n", address.host);
    }
    if let Some(user) = &address.user {
        config += &format!("    User {user}\n");
    }
    if let Some(port) = address.port {
        config += &format!("    Port {port}\n");
    }
    config += &format!(
        "    UserKnownHostsFile {} ~/.ssh/known_hosts ~/.ssh/known_hosts2\nMatch all\n    Include ~/.ssh/config /etc/ssh/ssh_config\n",
        quote(&known)?
    );
    write(&dir.join("config"), &config)?;
    write(&known, "")?;
    // OpenSSH adds a host key it hasn't seen to the first file. Keep it
    // apart until the person confirms it.
    let pending = dir.join("new_host");
    let first = [
        "-oStrictHostKeyChecking=accept-new".to_owned(),
        format!(
            "-oUserKnownHostsFile={} {} ~/.ssh/known_hosts ~/.ssh/known_hosts2",
            quote(&pending)?,
            quote(&known)?
        ),
    ];
    let found = find(&alias, &address.display(), &first).inspect_err(|_| {
        let _ = fs::remove_dir_all(&dir);
    })?;
    let new_key = fs::read_to_string(&pending)
        .map(|t| !t.trim().is_empty())
        .unwrap_or(false);
    let (print, kind) = if new_key {
        let (print, kind) = fingerprint(&pending)?;
        (Some(print), Some(kind))
    } else {
        (None, None)
    };
    if let Some(found) = &found {
        remember_program(&dir, &found.program)?;
    }
    Ok(json!({
        "alias": alias,
        "address": address.display(),
        "fingerprint": print,
        "keyType": kind,
        "installed": found.is_some(),
        "version": found.as_ref().map(|f| &f.version),
        "newer": found.as_ref().is_some_and(|f| newer(&f.version)),
        "current": env!("CARGO_PKG_VERSION"),
        "install": command(found.as_ref()),
    }))
}

fn checked(alias: &str) -> Result<PathBuf> {
    let dir = folder(alias)?;
    ensure!(
        dir.join("config").is_file(),
        "Check the address of {alias} first"
    );
    Ok(dir)
}

/// Install RigRune with Cargo over SSH, or update it to the release this
/// computer runs.
pub(super) fn install(alias: &str, confirmed: Option<&str>) -> Result<Value> {
    let current = env!("CARGO_PKG_VERSION");
    let dir = checked(alias)?;
    ensure!(
        !dir.join("key").exists(),
        "{alias} was paired with a code, so RigRune can only run itself there. Update RigRune on {alias}, then reconnect."
    );
    trust(&dir, confirmed)?;
    let found = find(alias, alias, &[])?;
    if let Some(Found { version, .. }) = &found {
        ensure!(
            !newer(version),
            "{alias} runs RigRune {version}, which is newer than {current} on this computer. Update RigRune here with rigrune self-update."
        );
    }
    let command = command(found.as_ref());
    eprintln!("Running {command} on {alias}. This can take several minutes.");
    let mut ssh = remote::ssh(alias, &[])?;
    ssh.arg(format!(
        "sh -c 'PATH=\"$HOME/.cargo/bin:$PATH\"; command -v cargo >/dev/null 2>&1 || exit 127; exec {command}'"
    ));
    let (status, _, err) = run(ssh, Duration::from_secs(45 * 60))?;
    match status {
        Some(0) => {}
        Some(127) => bail!(
            "Cargo isn't installed on {alias}. Install Rust from https://rustup.rs, or install RigRune there another way, then try again."
        ),
        Some(255) => return Err(failure(alias, &err)),
        _ => bail!(
            "Installing RigRune on {alias} failed:\n{}",
            last_lines(&err, 12)
        ),
    }
    let Found {
        program, version, ..
    } = find(alias, alias, &[])?
        .with_context(|| format!("RigRune was installed, but {alias} can't find it"))?;
    ensure!(
        version == current,
        "Cargo installed RigRune {current} on {alias}, but {alias} still starts {version}, which was installed another way. Update that one there."
    );
    remember_program(&dir, &program)?;
    Ok(json!({"alias":alias,"version":version}))
}

/// Trust the host key the check saw, then add the machine.
pub(super) fn connect(alias: &str, confirmed: Option<&str>) -> Result<Value> {
    let dir = checked(alias)?;
    trust(&dir, confirmed)?;
    remote::hang_up(alias);
    let scan = remote::send(alias, None, Request::Scan)?;
    let identity = text(&scan["identity"]).to_owned();
    register(alias, &identity)?;
    Ok(json!({"alias":alias,"identity":identity}))
}

/// Connect with a code from `rigrune pair` on the other machine.
pub(super) fn pair(code: &str, name: Option<&str>) -> Result<Value> {
    let code = Code::decode(code)?;
    let alias = choose(name, &code.name)?;
    let dir = fresh(&alias)?;
    let address = format!("{}@{}:{}", code.user, code.host, code.port);
    let result = (|| -> Result<Value> {
        let key = dir.join("key");
        write(&key, &pairing::private_key(&code.key, "rigrune-pairing")?)?;
        write(
            &dir.join("known_hosts"),
            &format!("{alias} {}\n", code.host_key),
        )?;
        write(
            &dir.join("config"),
            &format!(
                "Host {alias}\n    HostName {}\n    User {}\n    Port {}\n    HostKeyAlias {alias}\n    UserKnownHostsFile {}\n    GlobalKnownHostsFile /dev/null\n    IdentityFile {}\n    IdentitiesOnly yes\n    IdentityAgent none\n    PreferredAuthentications publickey\n",
                code.host,
                code.user,
                code.port,
                quote(&dir.join("known_hosts"))?,
                quote(&key)?
            ),
        )?;
        // One from an earlier pairing would still sign in as that.
        remote::hang_up(&alias);
        // Replace the key from the code with one that never leaves here.
        let name = pairing::local_name();
        let next = dir.join("next");
        pairing::generate(&next, &format!("rigrune@{name}"))?;
        let public = pairing::ed25519_line(&fs::read_to_string(dir.join("next.pub"))?)?;
        let promote = || -> Result<()> {
            fs::rename(&next, &key)?;
            fs::rename(dir.join("next.pub"), dir.join("key.pub"))?;
            Ok(())
        };
        let step = Handshake::Accept { key: public, name };
        let reply = match remote::handshake(&alias, &address, None, Request::Scan, Some(step)) {
            Ok(reply) => {
                promote()?;
                reply
            }
            Err(error) => {
                // The swap may have happened before the reply was lost.
                promote()?;
                remote::send(&alias, None, Request::Scan).map_err(|_| error)?
            }
        };
        let identity = text(&reply["identity"]).to_owned();
        register(&alias, &identity)?;
        Ok(json!({"alias":alias,"identity":identity,"address":address}))
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&dir);
    }
    result
}

/// Delete RigRune's settings for a machine and end its pairing, if any.
/// `revoked` is false when a paired machine couldn't be reached.
pub(super) fn forget(alias: &str, identity: Option<String>) -> Result<Value> {
    let dir = folder(alias)?;
    super::replies::forget(alias);
    if !dir.exists() {
        remote::hang_up(alias);
        return Ok(json!({"alias":alias,"revoked":null}));
    }
    let revoked = dir.join("key").exists().then(|| {
        remote::handshake(
            alias,
            alias,
            identity,
            Request::Scan,
            Some(Handshake::Forget),
        )
        .is_ok()
    });
    remote::hang_up(alias);
    fs::remove_dir_all(&dir)?;
    Ok(json!({"alias":alias,"revoked":revoked}))
}

/// How a registered machine connects: "paired", "address" or "ssh".
pub(super) fn kind(alias: &str) -> &'static str {
    match folder(alias) {
        Ok(dir) if dir.join("key").exists() => "paired",
        Ok(dir) if dir.join("config").exists() => "address",
        _ => "ssh",
    }
}

pub(super) fn setup(op: MachineSetup) -> Result<Value> {
    match op {
        MachineSetup::Probe { address, name } => probe(&address, name.as_deref()),
        MachineSetup::Install { alias, fingerprint } => install(&alias, fingerprint.as_deref()),
        MachineSetup::Connect { alias, fingerprint } => connect(&alias, fingerprint.as_deref()),
        MachineSetup::Pair { code, name } => pair(&code, name.as_deref()),
        MachineSetup::Forget { alias, identity } => forget(&alias, identity),
    }
}

#[test]
fn addresses_take_a_user_and_port() {
    let parse = |s| Address::parse(s).unwrap();
    assert_eq!(
        parse(" dev@build-01.lan:2222 "),
        Address {
            user: Some("dev".into()),
            host: "build-01.lan".into(),
            port: Some(2222)
        }
    );
    assert_eq!(parse("staging").display(), "staging");
    assert_eq!(parse("[fe80::1]:22").display(), "[fe80::1]:22");
    assert_eq!(parse("fe80::1").port, None);
    for bad in [
        "",
        "dev@",
        "-oProxyCommand=x",
        "host:0",
        "host:http",
        "a b",
        "-l@host",
    ] {
        assert!(Address::parse(bad).is_err(), "{bad}");
    }
    assert_eq!(shell_word("rigrune"), "rigrune");
    assert_eq!(shell_word("/opt/my apps/rigrune"), "'/opt/my apps/rigrune'");
}
