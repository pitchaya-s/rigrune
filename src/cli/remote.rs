use super::pairing::{self, Admission, Handshake};
use crate::{Library, Request};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
    thread,
    time::Duration,
};
use wait_timeout::ChildExt;

const MAX: usize = 16 * 1024 * 1024;
/// A reply can hold a whole library: 17,000 resources take 25 MB.
const MAX_REPLY: usize = 256 * 1024 * 1024;
const PROTOCOL: u8 = 2;

#[derive(Serialize, Deserialize)]
struct Frame {
    protocol: u8,
    identity: Option<String>,
    request: Request,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pairing: Option<Handshake>,
}

pub(super) fn alias_ok(alias: &str) -> bool {
    alias.len() <= 253
        && alias
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        && alias
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}

/// A plain explanation of an OpenSSH error, when it is a common one.
pub(super) fn explain(stderr: &str, host: &str, paired: bool) -> Option<String> {
    let has = |s: &str| stderr.contains(s);
    Some(
        if has("IDENTIFICATION HAS CHANGED") || has("Host key verification failed") {
            format!(
                "{host}'s host key doesn't match the one saved earlier. If the machine was reinstalled, remove the old key with ssh-keygen -R and add it again."
            )
        } else if has("Permission denied") && paired {
            format!(
                "{host} no longer accepts this computer. The pairing may have ended, or its code was already used. Run rigrune pair on {host} and pair again."
            )
        } else if has("Permission denied") {
            format!(
                "{host} didn't accept the sign-in. Pair with a code instead, or add your SSH key to {host} with ssh-copy-id."
            )
        } else if has("Could not resolve hostname") {
            format!("Couldn't find {host}. Check the address.")
        } else if has("Connection refused") {
            format!(
                "{host} isn't accepting SSH connections. Check that its SSH server is running and the port is right."
            )
        } else if has("timed out") || has("No route to host") || has("Network is unreachable") {
            format!(
                "Couldn't reach {host}. Check that it's on and on a network this computer can reach."
            )
        } else {
            return None;
        },
    )
}

/// Versions before 0.1.0-beta.1 exit with this error instead of replying.
fn unknown_request(error: &str) -> bool {
    error.contains("unknown variant `")
}

fn outdated(host: &str) -> String {
    let fix = if super::machines::kind(host) == "address" {
        format!("Run `rigrune machine update {host}`")
    } else {
        format!("Update RigRune on {host}")
    };
    format!("{host} runs an older RigRune that can't do this. {fix}, then try again.")
}

/// OpenSSH set up to reach `alias`, ready for the remote command. Options in
/// `first` take precedence, because OpenSSH keeps the first value it reads.
pub(super) fn ssh(alias: &str, first: &[String]) -> Result<Command> {
    ensure!(
        alias_ok(alias),
        "Use a hostname or SSH alias. Set user and port in OpenSSH configuration."
    );
    let mut ssh = Command::new(crate::system::tool("ssh"));
    if let Some(config) = std::env::var_os("RIGRUNE_SSH_CONFIG") {
        ssh.arg("-F").arg(config);
    } else if let Some(profile) = super::machines::profile(alias)? {
        ssh.arg("-F").arg(profile.config);
    }
    ssh.args(first);
    ssh.args([
        "-T",
        "-a",
        "-x",
        "-S",
        "none",
        "-oBatchMode=yes",
        "-oStrictHostKeyChecking=yes",
        "-oUpdateHostKeys=no",
        "-oCompression=yes",
        "-oClearAllForwardings=yes",
        "-oPermitLocalCommand=no",
        "-oConnectTimeout=8",
        "-oRemoteCommand=none",
        "--",
        alias,
    ]);
    Ok(ssh)
}

fn exchange(
    host: &str,
    label: &str,
    mut cmd: Command,
    input: Vec<u8>,
    timeout: Duration,
) -> Result<Value> {
    ensure!(input.len() <= MAX, "Request exceeds 16 MiB");
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut stdin = child.stdin.take().context("No input stream")?;
    let stdout = child.stdout.take().context("No output stream")?;
    let stderr = child.stderr.take().context("No error stream")?;
    let writer = thread::spawn(move || stdin.write_all(&input));
    let received = Arc::new(AtomicUsize::new(0));
    let count = received.clone();
    let reader = thread::spawn(move || -> std::io::Result<Vec<u8>> {
        let mut stdout = stdout.take(MAX_REPLY as u64 + 1);
        let mut reply = Vec::new();
        while stdout.by_ref().take(64 * 1024).read_to_end(&mut reply)? > 0 {
            count.store(reply.len(), Relaxed);
        }
        Ok(reply)
    });
    let errors = thread::spawn(move || {
        let mut text = Vec::new();
        let _ = stderr.take(64 * 1024).read_to_end(&mut text);
        String::from_utf8_lossy(&text).into_owned()
    });
    let mut before = 0;
    let status = loop {
        if let Some(status) = child.wait_timeout(timeout)? {
            break status;
        }
        // A large library takes a while on a slow connection. Only stop when
        // nothing more arrives.
        let now = received.load(Relaxed);
        if now == before {
            let _ = child.kill();
            let _ = child.wait();
            bail!("SSH timeout. A change may have completed. Refresh before retrying.")
        }
        before = now;
    };
    let reply = reader
        .join()
        .map_err(|_| anyhow::anyhow!("Could not read response"))??;
    // OpenSSH fails too when nobody reads the rest, so check this first.
    ensure!(
        reply.len() <= MAX_REPLY,
        "The answer from {label} is over 256 MB, which is more than RigRune reads over SSH."
    );
    if !status.success() {
        let stderr = errors.join().unwrap_or_default();
        if unknown_request(&stderr) {
            bail!("{}", outdated(host))
        }

        if let Some(reason) = explain(&stderr, label, super::machines::kind(host) == "paired") {
            bail!("{reason}")
        }
        let detail = super::client::safe(&super::machines::last_lines(&stderr, 1));
        if detail.is_empty() {
            bail!(
                "{label} ended the connection without an answer. Check that RigRune runs there, and refresh before you retry a change."
            )
        }
        bail!(
            "{label} didn't answer: {}\nRefresh before you retry a change.",
            detail.chars().take(300).collect::<String>()
        )
    }
    writer
        .join()
        .map_err(|_| anyhow::anyhow!("Could not send request"))??;
    serde_json::from_slice(&reply).context("Invalid response from remote RigRune")
}

pub fn send(host: &str, identity: Option<String>, request: Request) -> Result<Value> {
    handshake(host, host, identity, request, None)
}

/// Send a request, along with a pairing step when one is due. `label`
/// names the machine in connection errors.
pub(super) fn handshake(
    host: &str,
    label: &str,
    identity: Option<String>,
    request: Request,
    pairing: Option<Handshake>,
) -> Result<Value> {
    if !matches!(request, Request::Scan) {
        ensure!(
            identity.is_some(),
            "Add this machine first, with rigrune machine add {label}. A script can pass --identity instead"
        )
    }
    let mut ssh = ssh(host, &[])?;
    let program = super::machines::profile(host)?
        .map(|p| p.program)
        .unwrap_or_else(|| "rigrune".into());
    ssh.arg(format!(
        "{} serve-stdio",
        super::machines::shell_word(&program)
    ));
    let timeout = Duration::from_secs(
        if matches!(
            request,
            Request::Upgrade { .. } | Request::Sync(_) | Request::Trial(_) | Request::Project(_)
        ) {
            300
        } else {
            45
        },
    );
    let mut reply = exchange(
        host,
        label,
        ssh,
        serde_json::to_vec(&Frame {
            protocol: PROTOCOL,
            identity: identity.clone(),
            request,
            pairing,
        })?,
        timeout,
    )?;
    ensure!(
        reply["protocol"] == PROTOCOL,
        "Remote protocol version mismatch"
    );
    if let Some(err) = reply["error"].as_str() {
        if unknown_request(err) {
            bail!("{}", outdated(host))
        }
        bail!("{}", err.chars().take(800).collect::<String>())
    }
    let id = reply["identity"]
        .as_str()
        .context("Missing identity")?
        .to_string();
    ensure!(
        id.len() == 64
            && id.bytes().all(|c| c.is_ascii_hexdigit())
            && identity.is_none_or(|v| v == id),
        "Remote installation changed. Verify the host before connecting."
    );
    let mut result = reply["result"].take();
    if result.is_object() {
        result["identity"] = json!(id)
    }
    Ok(result)
}

fn respond(library: Library, frame: Frame) -> Result<Value> {
    ensure!(frame.protocol == PROTOCOL, "Protocol mismatch");
    match &frame.request {
        Request::Preferences | Request::SetPreferences { .. } => bail!("Device settings are local"),
        Request::McpDoctor { test: Some(_), .. } => {
            bail!("Start connection tests locally on the destination")
        }
        Request::External { .. } => bail!("External editors require a local desktop"),
        Request::AccountAction { operation, .. }
            if !matches!(
                operation.as_str(),
                "identity" | "activate" | "recover" | "use-reset"
            ) =>
        {
            bail!("Terminal actions require a local desktop")
        }
        _ => {}
    }
    let id = installation(&library)?;
    ensure!(
        frame.identity.as_ref() == Some(&id)
            || (frame.identity.is_none() && matches!(frame.request, Request::Scan)),
        "Installation identity mismatch. Verify the destination."
    );
    let result = library.execute(frame.request)?;
    Ok(json!({"protocol":PROTOCOL,"identity":id,"result":result}))
}

fn installation(library: &Library) -> Result<String> {
    let root = &library.root;
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(root)?;
    ensure!(root.canonicalize()? == *root, "Linked data directory");
    let path = root.join("installation-id");
    if !path.try_exists()? {
        let bytes = getrandom::u64().map_err(|_| anyhow::anyhow!("No entropy"))?;
        let mut file = tempfile::NamedTempFile::new_in(root)?;
        write!(file, "{}", crate::deploy::hash(bytes.to_le_bytes()))?;
        file.as_file().sync_all()?;
        file.persist_noclobber(&path)?;
    }
    crate::inventory::read_text(&path)
}

/// Answer one request on stdin. `paired` names the pairing whose key the
/// connection used, when OpenSSH started this as a forced command.
pub fn serve(paired: Option<String>) -> Result<()> {
    let response = (|| {
        let frame: Frame = serde_json::from_reader(std::io::stdin().take(MAX as u64))?;

        let library = Library::local()?;
        if let Some(id) = &paired {
            let done = match pairing::admit(&library, id, frame.pairing.as_ref())? {
                Admission::Continue => None,
                // Pairing only needs the identity, not the whole library.
                Admission::Paired => Some("paired"),
                Admission::Forgotten => Some("forgotten"),
            };
            if let Some(done) = done {
                let id = installation(&library)?;
                return Ok(json!({"protocol":PROTOCOL,"identity":id,"result":{done:true}}));
            }
        }
        respond(library, frame)
    })()
    .unwrap_or_else(|e: anyhow::Error| json!({"protocol":PROTOCOL,"error":format!("{e:#}")}));
    println!("{response}");
    Ok(())
}

#[test]
fn a_whole_library_fits_in_a_reply() -> Result<()> {
    let ask = |script: &str| {
        let mut sh = Command::new("sh");
        sh.args(["-c", script]);
        exchange("lab", "lab", sh, Vec::new(), Duration::from_secs(20))
    };
    let reply = ask("printf '\"'; head -c 30000000 /dev/zero | tr '\\0' a; printf '\"'")?;
    assert_eq!(reply.as_str().map(str::len), Some(30_000_000));
    let error = ask("echo 'sh: rigrune: not found' >&2; exit 127").unwrap_err();
    assert!(error.to_string().contains("rigrune: not found"));
    Ok(())
}

#[test]
fn only_literal_ssh_aliases() {
    for alias in [
        "",
        "user@node",
        "-oProxyCommand=x",
        "a b",
        "lab\n",
        "$(date)",
    ] {
        assert!(!alias_ok(alias))
    }
    assert!(alias_ok("build-01.private.net"));
}
