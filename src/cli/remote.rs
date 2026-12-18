use crate::{Library, Request};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    process::{Command, Stdio},
    thread,
    time::Duration,
};
use wait_timeout::ChildExt;

const MAX: usize = 16 * 1024 * 1024;
const PROTOCOL: u8 = 2;

#[derive(Serialize, Deserialize)]
struct Frame {
    protocol: u8,
    identity: Option<String>,
    request: Request,
}

fn alias_ok(alias: &str) -> bool {
    alias.len() <= 253
        && alias
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        && alias
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}

fn exchange(mut cmd: Command, input: Vec<u8>, timeout: Duration) -> Result<Value> {
    ensure!(input.len() <= MAX, "Request exceeds 16 MiB");
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut stdin = child.stdin.take().context("No input stream")?;
    let stdout = child.stdout.take().context("No output stream")?;
    let writer = thread::spawn(move || stdin.write_all(&input));
    let reader = thread::spawn(move || {
        let mut reply = Vec::new();
        stdout
            .take(MAX as u64 + 1)
            .read_to_end(&mut reply)
            .map(|_| reply)
    });
    let Some(status) = child.wait_timeout(timeout)? else {
        let _ = child.kill();
        let _ = child.wait();
        bail!("SSH timeout. A change may have completed. Refresh before retrying.")
    };
    ensure!(
        status.success(),
        "Connection failed. Verify the SSH alias, host key, login and remote RigRune installation. Refresh before retrying a change."
    );
    writer
        .join()
        .map_err(|_| anyhow::anyhow!("Could not send request"))??;
    let reply = reader
        .join()
        .map_err(|_| anyhow::anyhow!("Could not read response"))??;
    ensure!(reply.len() <= MAX, "Response exceeds 16 MiB");
    serde_json::from_slice(&reply).context("Invalid response from remote RigRune")
}

pub fn send(host: &str, identity: Option<String>, request: Request) -> Result<Value> {
    ensure!(
        alias_ok(host),
        "Use a hostname or SSH alias. Set user and port in OpenSSH configuration."
    );
    if !matches!(request, Request::Scan) {
        ensure!(
            identity.is_some(),
            "Inspect this host before making changes. Supply --identity from scan."
        )
    }
    let mut ssh = Command::new(crate::system::tool("ssh"));
    if let Some(config) = std::env::var_os("RIGRUNE_SSH_CONFIG") {
        ssh.arg("-F").arg(config);
    }
    ssh.args([
        "-T",
        "-a",
        "-x",
        "-S",
        "none",
        "-oBatchMode=yes",
        "-oStrictHostKeyChecking=yes",
        "-oUpdateHostKeys=no",
        "-oClearAllForwardings=yes",
        "-oPermitLocalCommand=no",
        "-oConnectTimeout=8",
        "-oRemoteCommand=none",
        "--",
        host,
        "rigrune serve-stdio",
    ]);
    let timeout = Duration::from_secs(if matches!(request, Request::Upgrade { .. }) {
        300
    } else {
        45
    });
    let mut reply = exchange(
        ssh,
        serde_json::to_vec(&Frame {
            protocol: PROTOCOL,
            identity: identity.clone(),
            request,
        })?,
        timeout,
    )?;
    ensure!(
        reply["protocol"] == PROTOCOL,
        "Remote protocol version mismatch"
    );
    if let Some(err) = reply["error"].as_str() {
        bail!(
            "Remote operation failed. {}",
            err.chars().take(800).collect::<String>()
        )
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
        Request::External { .. } => bail!("External editors require a local desktop"),
        Request::AccountAction { operation, .. }
            if !matches!(operation.as_str(), "identity" | "activate" | "recover") =>
        {
            bail!("Terminal actions require a local desktop")
        }
        _ => {}
    }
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
    let id = crate::inventory::read_text(&path)?;
    ensure!(
        frame.identity.as_ref() == Some(&id)
            || (frame.identity.is_none() && matches!(frame.request, Request::Scan)),
        "Installation identity mismatch. Verify the destination."
    );
    let result = library.execute(frame.request)?;
    Ok(json!({"protocol":PROTOCOL,"identity":id,"result":result}))
}

pub fn serve() -> Result<()> {
    let frame = serde_json::from_reader(std::io::stdin().take(MAX as u64))?;
    let response = respond(Library::local()?, frame)
        .unwrap_or_else(|e| json!({"protocol":PROTOCOL,"error":format!("{e:#}")}));
    println!("{response}");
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
