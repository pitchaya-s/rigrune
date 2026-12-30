use super::{
    pairing::{self, Admission, Handshake},
    replies,
};
use crate::{Library, Request};
use anyhow::{Context, Result, bail, ensure};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    io::{BufRead, BufReader, BufWriter, Read, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, MetadataExt},
        net::UnixListener,
    },
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicUsize, Ordering::Relaxed},
        mpsc,
    },
    thread,
    time::{Duration, SystemTime},
};
use wait_timeout::ChildExt;

const MAX: usize = 16 * 1024 * 1024;
/// A reply can hold a whole library: 17,000 resources take 25 MB.
const MAX_REPLY: usize = 256 * 1024 * 1024;
const PROTOCOL: u8 = 2;
const GZIP: [u8; 2] = [0x1f, 0x8b];
const TIMEOUT: &str = "SSH timeout. A change may have completed. Refresh before retrying.";
/// How long nobody asks for anything before there is time to write files.
pub(super) const PAUSE: Duration = Duration::from_secs(2);
/// How long RigRune on another computer waits for the next request. This one
/// stops using it sooner, so that no request arrives when it is just leaving.
const STAY: Duration = Duration::from_secs(600);
const USE: Duration = Duration::from_secs(480);

#[derive(Serialize, Deserialize)]
struct Frame {
    protocol: u8,
    identity: Option<String>,
    request: Request,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pairing: Option<Handshake>,
    /// The number of the library that the other computer has a copy of, for
    /// [`replies`]. The answer can then be compressed, too. Older versions
    /// ignore this and answer in full.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    base: Option<String>,
    /// Whether more requests follow, each on a line of its own. Only for a
    /// RigRune that said it `stays`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    more: bool,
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
        "-oControlPath=none",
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

/// The socket of the connection that stays open to `alias`, because signing
/// in takes longer than most requests. None if OpenSSH can't use the path.
fn link(alias: &str) -> Result<Option<PathBuf>> {
    let config = match std::env::var_os("RIGRUNE_SSH_CONFIG") {
        None => super::machines::profile(alias)?.map(|p| p.config),
        config => config.map(PathBuf::from),
    };
    let settings = config.map(fs::read).transpose()?.unwrap_or_default();
    let name = crate::deploy::hash([alias.as_bytes(), b"\0", &settings].concat());
    let dir = Library::local()?.root.join("links");
    let path = dir.join(&name[..12]);
    let plain = |c: &u8| c.is_ascii_alphanumeric() || b"/._-".contains(c);
    // The path of a socket has room for about 100 characters, and OpenSSH
    // adds 17 while it connects.
    let bytes = path.as_os_str().as_bytes();
    if bytes.len() > 85 || !bytes.iter().all(plain) {
        return Ok(None);
    }
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)?;
    // OpenSSH gives up on a disk that can't hold sockets.
    let trial = dir.join("trial");
    let _ = fs::remove_file(&trial);
    let works = path.exists() || UnixListener::bind(&trial).is_ok();
    let _ = fs::remove_file(&trial);
    Ok(works.then_some(path))
}

fn sharing(link: &Path) -> Vec<String> {
    vec![
        "-oControlMaster=auto".into(),
        format!("-oControlPath={}", link.display()),
        "-oControlPersist=10m".into(),
        // Notice within 15 seconds that the other end is gone.
        "-oServerAliveInterval=5".into(),
        "-oServerAliveCountMax=3".into(),
    ]
}

/// End every connection to `alias`.
pub(super) fn hang_up(alias: &str) {
    if let Some(all) = workers().as_mut() {
        all.remove(alias);
    }
    close(alias);
}

/// End the connection that others go through.
fn close(alias: &str) {
    let stop = || -> Result<()> {
        let Some(link) = link(alias)?.filter(|link| link.exists()) else {
            return Ok(());
        };
        let mut child = ssh(alias, &[sharing(&link), vec!["-Oexit".into()]].concat())?
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        if child.wait_timeout(Duration::from_secs(3))?.is_none() {
            child.kill()?;
            child.wait()?;
        }
        Ok(fs::remove_file(link)?)
    };
    let _ = stop();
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
    let (send, errors) = mpsc::channel();
    thread::spawn(move || {
        let mut text = Vec::new();
        let _ = stderr.take(64 * 1024).read_to_end(&mut text);
        send.send(String::from_utf8_lossy(&text).into_owned())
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
            bail!("{TIMEOUT}")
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
        // An older OpenSSH leaves this open with the connection.
        let stderr = errors.recv_timeout(Duration::from_secs(5));
        let stderr = stderr.unwrap_or_default();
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
    unpack(reply)
}

fn unpack(mut reply: Vec<u8>) -> Result<Value> {
    if reply.starts_with(&GZIP) {
        let mut text = Vec::new();
        GzDecoder::new(&*reply)
            .take(MAX_REPLY as u64)
            .read_to_end(&mut text)?;
        reply = text;
    }
    serde_json::from_slice(&reply).context("Invalid response from remote RigRune")
}

/// RigRune on another computer, waiting for the next request. It still knows
/// what it found there, and answers a small change right away.
struct Worker {
    child: Child,
    input: ChildStdin,
    replies: mpsc::Receiver<Vec<u8>>,
    /// How much arrived so far.
    received: Arc<AtomicUsize>,
    used: SystemTime,
}

/// The computers that can have one. Only the app uses them, because other
/// processes end after a request or two.
type Workers = HashMap<String, Arc<Mutex<Option<Worker>>>>;
static WORKERS: Mutex<Option<Workers>> = Mutex::new(None);

fn workers() -> MutexGuard<'static, Option<Workers>> {
    WORKERS.lock().unwrap_or_else(|last| last.into_inner())
}

impl Worker {
    fn start(mut ssh: Command) -> Result<Self> {
        let mut child = ssh
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let input = child.stdin.take().context("No input stream")?;
        let mut output = child.stdout.take().context("No output stream")?;
        let received = Arc::new(AtomicUsize::new(0));
        let count = received.clone();
        let (send, replies) = mpsc::channel();
        thread::spawn(move || -> Result<()> {
            loop {
                let mut size = [0; 8];
                output.read_exact(&mut size)?;
                let size = usize::try_from(u64::from_be_bytes(size))?;
                ensure!(size <= MAX_REPLY, "Too large");
                let mut reply = Vec::new();
                while reply.len() < size {
                    let next = (size - reply.len()).min(64 * 1024) as u64;
                    ensure!(output.by_ref().take(next).read_to_end(&mut reply)? > 0);
                    count.fetch_add(1, Relaxed);
                }
                send.send(reply)?;
            }
        });
        Ok(Self {
            child,
            input,
            replies,
            received,
            used: SystemTime::now(),
        })
    }

    fn ready(&mut self) -> bool {
        self.used.elapsed().is_ok_and(|time| time < USE)
            && matches!(self.child.try_wait(), Ok(None))
    }

    /// None when the connection ended without an answer.
    fn ask(&mut self, input: &[u8], timeout: Duration) -> Result<Option<Value>> {
        if self.input.write_all(input).is_err() {
            return Ok(None);
        }
        let mut before = self.received.load(Relaxed);
        let reply = loop {
            match self.replies.recv_timeout(timeout) {
                Ok(reply) => break reply,
                Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(None),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    let now = self.received.load(Relaxed);
                    ensure!(now != before, "{TIMEOUT}");
                    before = now;
                }
            }
        };
        self.used = SystemTime::now();
        unpack(reply).map(Some)
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Whether the answer takes about as long as the way there. The others would
/// make these wait.
fn quick(request: &Request) -> bool {
    request.small()
        || matches!(
            request,
            Request::Scan
                | Request::Batch { .. }
                | Request::Refresh { .. }
                | Request::Restore { .. }
                | Request::Outcome { .. }
                | Request::Switch { .. }
                | Request::Expire
                | Request::Inspect { .. }
                | Request::Edit { .. }
                | Request::Configure { .. }
                | Request::DeleteResources { .. }
                | Request::Create { .. }
                | Request::Suggest { .. }
                | Request::Weigh { .. }
                | Request::Profile(_)
                | Request::CopyToLibrary { .. }
        )
}

pub fn send(host: &str, identity: Option<String>, request: Request) -> Result<Value> {
    handshake(host, host, identity, request, None)
}

/// The answer to the window, which holds the library `base` of the computer.
#[cfg(feature = "desktop")]
pub(super) fn show(
    host: &str,
    identity: Option<String>,
    request: Request,
    base: &str,
) -> Result<String> {
    let known = workers().get_or_insert_default().contains_key(host);
    let text = replies::there(host, base, |number| {
        converse(host, host, identity.clone(), request, None, number)
    })?;
    if !known && workers().as_ref().is_some_and(|all| all.contains_key(host)) {
        // The next answer is fast when the one that stays has looked already.
        let host = host.to_owned();
        thread::spawn(move || {
            replies::prepare(&host, |number| {
                converse(&host, &host, identity, Request::Scan, None, number)
            })
        });
    }
    Ok(text)
}

/// Whether a second try does no harm when the answer to the first got lost.
/// Changes to the library name the version they expect.
fn repeatable(request: &Request) -> bool {
    matches!(
        request,
        Request::Scan
            | Request::Inspect { .. }
            | Request::McpList
            | Request::McpStatus
            | Request::Activity { .. }
            | Request::Usage { .. }
            | Request::Suggest { .. }
            | Request::Save { .. }
            | Request::Change { .. }
    )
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
    let mut copy = replies::Copy::of(host)?;
    let request = copy.shorten(request)?;
    let mut result = converse(host, label, identity, request, pairing, &copy.number)?;
    let id = result.get("identity").cloned();
    let library = result
        .as_object_mut()
        .filter(|all| all.contains_key("reply"));
    if let Some(fields) = library {
        fields.remove("identity");
        result = copy.complete(result)?;
        result["identity"] = json!(id);
    }
    Ok(result)
}

/// Ask another computer, which compares a library with the one numbered `base`.
fn converse(
    host: &str,
    label: &str,
    identity: Option<String>,
    request: Request,
    pairing: Option<Handshake>,
    base: &str,
) -> Result<Value> {
    if !matches!(request, Request::Scan) {
        ensure!(
            identity.is_some(),
            "Add this machine first, with rigrune machine add {label}. A script can pass --identity instead"
        )
    }
    let program = super::machines::profile(host)?
        .map(|p| p.program)
        .unwrap_or_else(|| "rigrune".into());
    let command = |link: Option<&Path>| -> Result<Command> {
        let mut ssh = ssh(host, &link.map(sharing).unwrap_or_default())?;
        ssh.arg(format!(
            "{} serve-stdio",
            super::machines::shell_word(&program)
        ));
        Ok(ssh)
    };
    let timeout = Duration::from_secs(
        if matches!(
            request,
            Request::Upgrade { .. }
                | Request::Sync(_)
                | Request::Trial(_)
                | Request::Project(_)
                | Request::Suggest { .. }
                | Request::McpTry { .. }
        ) {
            300
        } else {
            45
        },
    );
    let repeatable = repeatable(&request);
    let quick = pairing.is_none() && quick(&request);
    // A pairing step changes the key that signs in.
    let link = match pairing {
        None => link(host).unwrap_or_default(),
        Some(_) => None,
    };
    let mut frame = Frame {
        protocol: PROTOCOL,
        identity: identity.clone(),
        request,
        base: pairing.is_none().then(|| base.to_owned()),
        pairing,
        more: false,
    };
    let input = serde_json::to_vec(&frame)?;
    let open = link.as_ref().is_some_and(|link| link.exists());
    let send = |input| exchange(host, label, command(link.as_deref())?, input, timeout);
    let worker = workers().as_ref().and_then(|all| all.get(host).cloned());
    let answer = match worker.filter(|_| quick) {
        Some(worker) => {
            frame.more = true;
            let mut line = serde_json::to_vec(&frame)?;
            ensure!(line.len() < MAX, "Request exceeds 16 MiB");
            line.push(b'\n');
            let mut worker = worker.lock().unwrap_or_else(|last| last.into_inner());
            if !worker.as_mut().is_some_and(Worker::ready) {
                *worker = Some(Worker::start(command(link.as_deref())?)?);
            }
            let asked = worker.as_mut().context("No connection")?;
            let reply = asked.ask(&line, timeout);
            if !matches!(&reply, Ok(Some(reply)) if reply["again"].is_null()) {
                *worker = None;
            }
            match reply? {
                Some(reply) if reply["again"].is_null() => Some(reply),
                // It was updated since, and the new one has to do this.
                Some(_) => None,
                None => {
                    close(host);
                    ensure!(
                        repeatable,
                        "{label} ended the connection without an answer. Refresh before you retry a change."
                    );
                    None
                }
            }
        }
        None => None,
    };
    let answer = match answer {
        Some(reply) => Ok(reply),
        None => send(input.clone()),
    };
    let mut reply = match answer {
        // The connection may be from before this computer went to sleep.
        Err(error) if open => {
            close(host);
            if !repeatable {
                return Err(error);
            }
            send(input)?
        }
        reply => reply?,
    };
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
    if reply["stays"] == true
        && let Some(all) = workers().as_mut()
    {
        all.entry(host.to_owned()).or_default();
    }
    let mut result = reply["result"].take();
    if result.is_object() {
        result["identity"] = json!(id)
    }
    Ok(result)
}

/// The answer as JSON.
fn respond(library: Library, frame: Frame) -> Result<String> {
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
    let result = match &frame.base {
        Some(base) if frame.more => replies::here(library, frame.request, base)?,
        Some(base) => replies::once(&library, frame.request, base)?,
        None => serde_json::to_string(&library.execute(frame.request)?)?,
    };
    let id = json!(id);
    Ok(format!(
        r#"{{"protocol":{PROTOCOL},"stays":true,"identity":{id},"result":{result}}}"#
    ))
}

fn installation(library: &Library) -> Result<String> {
    let root = &library.root;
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

/// Answer one request on stdin, or as long as more of them come. `paired`
/// names the pairing whose key the connection used, when OpenSSH started this
/// as a forced command.
pub fn serve(paired: Option<String>) -> Result<()> {
    let program = std::env::current_exe()?;
    let version = || {
        let file = fs::metadata(&program).ok()?;
        Some((file.dev(), file.ino()))
    };
    let started = version();
    let (send, lines) = mpsc::channel();
    thread::spawn(move || -> Result<()> {
        let mut input = BufReader::new(std::io::stdin());
        loop {
            let mut line = Vec::new();
            let read = input.by_ref().take(MAX as u64).read_until(b'\n', &mut line);
            if read? == 0 {
                return Ok(());
            }
            send.send(line)?;
        }
    });
    let mut out = BufWriter::with_capacity(64 * 1024, std::io::stdout().lock());
    let mut next = lines.recv().ok();
    while let Some(line) = next {
        let frame = serde_json::from_slice::<Frame>(&line);
        let frame = frame.map_err(anyhow::Error::from);
        let (more, compress) = match &frame {
            Ok(frame) => (frame.more, frame.base.is_some()),
            Err(_) => (false, false),
        };
        if more && version() != started {
            // Someone updated RigRune, and this is still the old one.
            replies::save(&Library::local()?.root);
            reply_with(&mut out, r#"{"again":true}"#)?;
            return Ok(());
        }
        let text = frame.and_then(|frame| admit(frame, paired.as_deref()));
        let text = text
            .unwrap_or_else(|e| json!({"protocol":PROTOCOL,"error":format!("{e:#}")}).to_string());
        if !more {
            if compress {
                let mut zip = GzEncoder::new(&mut out, Compression::new(6));
                zip.write_all(text.as_bytes())?;
                zip.finish()?;
            } else {
                out.write_all(text.as_bytes())?;
                out.write_all(b"\n")?;
            }
            return Ok(out.flush()?);
        }
        reply_with(&mut out, &text)?;
        drop(text);
        next = match lines.recv_timeout(PAUSE) {
            Err(mpsc::RecvTimeoutError::Timeout) => {
                replies::save(&Library::local()?.root);
                lines.recv_timeout(STAY).ok()
            }
            line => line.ok(),
        };
    }
    replies::save(&Library::local()?.root);
    Ok(())
}

/// One of several answers, with its size in front.
fn reply_with(out: &mut impl Write, text: &str) -> Result<()> {
    let mut zip = GzEncoder::new(Vec::new(), Compression::new(6));
    zip.write_all(text.as_bytes())?;
    let text = zip.finish()?;
    out.write_all(&(text.len() as u64).to_be_bytes())?;
    out.write_all(&text)?;
    Ok(out.flush()?)
}

fn admit(frame: Frame, paired: Option<&str>) -> Result<String> {
    let library = Library::local()?;
    if let Some(id) = paired {
        let done = match pairing::admit(&library, id, frame.pairing.as_ref())? {
            Admission::Continue => None,
            // Pairing only needs the identity, not the whole library.
            Admission::Paired => Some("paired"),
            Admission::Forgotten => Some("forgotten"),
        };
        if let Some(done) = done {
            let id = installation(&library)?;
            let reply = json!({"protocol":PROTOCOL,"identity":id,"result":{done:true}});
            return Ok(reply.to_string());
        }
    }
    respond(library, frame)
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
