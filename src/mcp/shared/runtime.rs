//! One detached worker per reviewed definition, working directory,
//! environment and program. The only IPC endpoints live in a private directory.
use super::{
    Shared, hash,
    router::{Router, Send},
};
use crate::{Library, system::MACOS};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, BufRead, BufReader, Read, Write},
    net::Shutdown,
    os::{
        fd::AsRawFd,
        unix::{
            fs::{DirBuilderExt, MetadataExt},
            net::{UnixListener, UnixStream},
            process::CommandExt,
        },
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, SyncSender},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const LIMIT: u64 = 4 * 1024 * 1024;
const SECOND: Duration = Duration::from_secs(1);
const ENV: &[&str] = &[
    "HOME",
    "PATH",
    "LANG",
    "LC_ALL",
    "XDG_DATA_HOME",
    "XDG_CONFIG_HOME",
    "XDG_CACHE_HOME",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
];

/// How much of a worker's name its socket has. macOS has no short path to an
/// open folder, and allows only 104 bytes for a socket's path.
const SOCKET_NAME: usize = if MACOS { 16 } else { 64 };

struct Directory {
    file: fs::File,
    path: PathBuf,
}
impl Directory {
    fn open(root: &Path) -> Result<Self> {
        let dir = root.join("mcp");
        fs::DirBuilder::new()
            .mode(0o700)
            .recursive(true)
            .create(&dir)?;
        ensure!(dir.canonicalize()? == dir, "Linked runtime directory");
        let file = fs::File::open(&dir)?;
        let meta = file.metadata()?;
        ensure!(
            meta.uid() == rustix::process::geteuid().as_raw() && meta.mode() & 0o077 == 0,
            "Expected private MCP directory"
        );
        Ok(Self { file, path: dir })
    }
    fn path(&self) -> PathBuf {
        if MACOS {
            return self.path.clone();
        }
        // Keep sockaddr_un short even under a long XDG_DATA_HOME.
        PathBuf::from(format!("/proc/self/fd/{}", self.file.as_raw_fd()))
    }
    fn socket(&self, name: &str) -> PathBuf {
        self.path().join(format!("{}.sock", &name[..SOCKET_NAME]))
    }
}

fn identity(cwd: &Path, s: &Shared) -> Result<(String, BTreeMap<String, String>)> {
    let vars = environment()?;
    let config = s.config()?;
    let path = config["env"]["PATH"].as_str().unwrap_or(&vars["PATH"]);
    let mut compared = vars.clone();
    // Codex and some terminals put folders of their own in PATH. Only what it
    // finds matters.
    if let Some(found) = programs(config["command"].as_str().unwrap_or_default(), path) {
        compared.insert("PATH".into(), serde_json::to_string(&found)?);
    }
    let name = hash(serde_json::to_vec(&(&s.key, &cwd, &compared))?);
    Ok((name, vars))
}

/// The program a command runs, and the one that its first line asks for. A
/// folder is compared by its real path. The file keeps its name there, because
/// the `python` of a virtual environment is a link to the system's.
fn programs(command: &str, path: &str) -> Option<Vec<PathBuf>> {
    let find = |name: &str| {
        let file = super::diagnostics::which(name, path)?;
        Some(file.parent()?.canonicalize().ok()?.join(file.file_name()?))
    };
    let program = find(command)?;
    let mut start = [0; 256];
    let read = fs::File::open(&program).ok()?.read(&mut start).ok()?;
    let first = String::from_utf8_lossy(&start[..read]);
    let first = first.lines().next().unwrap_or_default();
    let asked = first
        .strip_prefix("#!")
        .and_then(|line| line.trim().strip_prefix("/usr/bin/env"))
        .and_then(|rest| {
            let mut words = rest.split_whitespace();
            words.find(|word| !word.starts_with('-') && !word.contains('='))
        });
    Some(match asked {
        Some(name) => vec![find(name)?, program],
        None => vec![program],
    })
}

pub(super) fn environment() -> Result<BTreeMap<String, String>> {
    let mut vars = ENV
        .iter()
        .filter_map(|&name| env::var(name).ok().map(|v| (name.to_owned(), v)))
        .collect::<BTreeMap<_, _>>();
    // Relative PATH entries could resolve a different executable per caller.
    let path = vars.get("PATH").context("PATH is unset")?;
    let absolute = env::join_paths(env::split_paths(path).filter(|p| p.is_absolute()))?;
    ensure!(!absolute.is_empty(), "Expected an absolute search path");
    vars.insert(
        "PATH".into(),
        absolute
            .into_string()
            .map_err(|_| anyhow::anyhow!("Invalid PATH"))?,
    );
    Ok(vars)
}

pub(super) fn send(mut out: impl Write, value: &Value) -> Result<()> {
    let mut bytes = serde_json::to_vec(value)?;
    bytes.push(b'\n');
    out.write_all(&bytes)?;
    out.flush()?;
    Ok(())
}
pub(super) fn read(input: &mut impl BufRead) -> Result<Value> {
    let mut line = vec![];
    let n = input.take(LIMIT + 1).read_until(b'\n', &mut line)? as u64;
    ensure!(
        n > 0 && n <= LIMIT && line.last() == Some(&b'\n'),
        "Missing or oversized message"
    );
    Ok(serde_json::from_slice(&line)?)
}

pub fn connect(key: &str, client: &str) -> Result<()> {
    let library = Library::local()?;
    let (_, s, cwd) = library.shared_server(key)?;
    let (name, vars) = identity(&cwd, &s)?;
    let dir = Directory::open(&library.root)?;
    let path = dir.socket(&name);
    let mut stream = if let Ok(stream) = UnixStream::connect(&path) {
        stream
    } else {
        let mut child = Command::new(crate::system::program()?)
            .args(["mcp", "worker", key])
            .env_clear()
            .envs(vars)
            // The desktop binary may need a non-system WebKit installation.
            // This setting belongs to RigRune alone, never the tool server.
            .envs(env::vars_os().filter(|(k, _)| k == "LD_LIBRARY_PATH"))
            .current_dir(cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let start = Instant::now();
        loop {
            if let Ok(stream) = UnixStream::connect(&path) {
                // A second concurrent starter may have lost the worker lock.
                thread::spawn(move || child.wait());
                break stream;
            }
            if start.elapsed() > 5 * SECOND
                || child.try_wait()?.is_some_and(|status| !status.success())
            {
                bail!("Could not start the shared server. Check MCP servers for details.")
            }
            thread::sleep(Duration::from_millis(20));
        }
    };
    stream.set_read_timeout(Some(5 * SECOND))?;
    send(&stream, &json!({"client":client}))?;
    let mut ok = [0];
    stream.read_exact(&mut ok)?;
    ensure!(ok == [1], "Worker rejected connection");
    stream.set_read_timeout(None)?;
    let mut upstream = stream.try_clone()?;
    thread::spawn(move || {
        let _ = io::copy(&mut io::stdin().lock(), &mut upstream);
        let _ = upstream.shutdown(Shutdown::Write);
    });
    // Flush even a tiny reply while the peer keeps its end open.
    let mut output = io::stdout().lock();
    let mut buf = [0; 8192];
    loop {
        let n = stream.read(&mut buf)?;
        if n == 0 {
            break;
        }
        output.write_all(&buf[..n])?;
        output.flush()?;
    }
    Ok(())
}

fn valid_name(name: &str) -> bool {
    name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit())
}

fn control(socket: &Path, action: &str) -> Result<Value> {
    let stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(SECOND))?;
    stream.set_write_timeout(Some(SECOND))?;
    send(&stream, &json!({"action":action}))?;
    read(&mut BufReader::new(stream))
}

pub fn instances(root: &Path) -> Result<Value> {
    let dir = Directory::open(root)?;
    let mut rows = vec![];
    for f in fs::read_dir(dir.path())? {
        let file = f?.file_name();
        let file = file.to_string_lossy();
        if file.ends_with(".sock")
            && let Ok(row) = control(&dir.path().join(file.as_ref()), "status")
        {
            rows.push(row);
        } else if let Some(name) = file.strip_suffix(".error")
            && valid_name(name)
            && let Ok(text) = crate::inventory::read_text(&dir.path().join(file.as_ref()))
            && let Ok(row) = serde_json::from_str::<Value>(&text)
        {
            rows.push(row);
        }
    }
    Ok(json!(rows))
}

pub fn restart(root: &Path, name: &str) -> Result<Value> {
    ensure!(valid_name(name), "Invalid worker ID");
    let reply = control(&Directory::open(root)?.socket(name), "restart")?;
    if let Some(msg) = reply["error"].as_str() {
        bail!("{msg}")
    }
    Ok(reply)
}

pub(super) struct Server(pub(super) Child);
impl Server {
    pub(super) fn start(
        definition: &Value,
        environment: &BTreeMap<String, String>,
        cwd: &Path,
        errors: Stdio,
    ) -> Result<Self> {
        let program = definition["command"].as_str().context("Missing program")?;
        let args = definition["args"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str);
        // The shared config adds its own variables and may set a folder.
        // A relative folder starts from where the server would run.
        let vars = definition["env"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(k, v)| Some((k, v.as_str()?)));
        let cwd = cwd.join(definition["cwd"].as_str().unwrap_or("."));
        Ok(Server(
            Command::new(program)
                .env_clear()
                .envs(environment)
                .envs(vars)
                .current_dir(cwd)
                .args(args)
                .process_group(0)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(errors)
                .spawn()
                .context("Could not start the server command. Check PATH and permissions.")?,
        ))
    }
    /// Leaves it unreaped, because `drop` still has to stop its group.
    pub(super) fn exit_code(&self) -> Option<i32> {
        use rustix::process::{Pid, WaitId, WaitIdOptions, waitid};
        let pid = Pid::from_raw(self.0.id() as i32)?;
        let flags = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
        waitid(WaitId::Pid(pid), flags).ok()??.exit_status()
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        use rustix::process::{Pid, Signal, WaitIdOptions, kill_process_group, waitid};
        if let Some(pid) = Pid::from_raw(self.0.id() as i32) {
            // Dropping the writer closes stdin. Allow a clean shutdown before
            // escalating. Keep the leader unreaped until its group is gone.
            let flags = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
            for attempt in 0..40 {
                if !matches!(waitid(rustix::process::WaitId::Pid(pid), flags), Ok(None)) {
                    break;
                }
                if attempt == 20 {
                    let _ = kill_process_group(pid, Signal::TERM);
                }
                thread::sleep(Duration::from_millis(10));
            }
            let _ = kill_process_group(pid, Signal::KILL);
        }
        let _ = self.0.wait();
    }
}

enum Event {
    Client(u64, Value),
    Gone(u64),
    Server(Value),
    Failed,
}
fn reader(
    source: impl Read + std::marker::Send + 'static,
    client: Option<u64>,
    tx: SyncSender<Event>,
) {
    thread::spawn(move || {
        let mut input = BufReader::new(source);
        while let Ok(v) = read(&mut input) {
            let event = match client {
                Some(id) => Event::Client(id, v),
                None => Event::Server(v),
            };
            if tx.send(event).is_err() {
                return;
            }
        }
        let _ = tx.send(client.map_or(Event::Failed, Event::Gone));
    });
}

#[derive(Default)]
struct Clients {
    active: BTreeMap<u64, (String, UnixStream)>,
    router: Router,
    next: u64,
}
impl Clients {
    fn remove(&mut self, id: u64) -> Vec<Send> {
        if let Some((_, s)) = self.active.remove(&id) {
            let _ = s.shutdown(Shutdown::Both);
        }
        self.router.disconnect(id)
    }
    fn route(&mut self, sends: Vec<Send>, upstream: &SyncSender<Value>) -> Result<()> {
        for dest in sends {
            match dest {
                Send::Server(mut v) => {
                    // A disconnect can cancel many requests in one turn.
                    // Give the writer time to drain a burst, but bound a stall.
                    let start = Instant::now();
                    loop {
                        match upstream.try_send(v) {
                            Ok(()) => break,
                            Err(mpsc::TrySendError::Full(msg)) if start.elapsed() < SECOND => {
                                v = msg;
                                thread::sleep(Duration::from_millis(1));
                            }
                            Err(_) => bail!("Server input unavailable"),
                        }
                    }
                }
                Send::Client(id, v) => {
                    if let Some((_, s)) = self.active.get(&id)
                        && send(s, &v).is_err()
                    {
                        let cancel = self.remove(id);
                        self.route(cancel, upstream)?;
                    }
                }
            }
        }
        Ok(())
    }
}
impl Drop for Clients {
    fn drop(&mut self) {
        for (_, s) in self.active.values() {
            let _ = s.shutdown(Shutdown::Both);
        }
    }
}

fn rss(pid: u32) -> Option<u64> {
    if MACOS {
        let out = Command::new(crate::system::tool("ps"))
            .args(["-o", "rss=", "-p", &pid.to_string()])
            .output()
            .ok()?;
        return String::from_utf8(out.stdout).ok()?.trim().parse().ok();
    }
    fs::read_to_string(format!("/proc/{pid}/status"))
        .ok()?
        .lines()
        .find_map(|line| {
            line.strip_prefix("VmRSS:")?
                .split_whitespace()
                .next()?
                .parse()
                .ok()
        })
}

struct Worker<'a> {
    name: &'a str,
    id: &'a str,
    cwd: &'a Path,
    setting: &'a Shared,
    environment: &'a BTreeMap<String, String>,
    listener: UnixListener,
}

impl Worker<'_> {
    fn serve(&self) -> Result<bool> {
        let mut server = Server::start(
            &self.setting.config()?,
            self.environment,
            self.cwd,
            Stdio::null(),
        )?;
        let (tx, rx) = mpsc::sync_channel(32);
        let (out, writes) = mpsc::sync_channel(32);
        reader(server.0.stdout.take().unwrap(), None, tx.clone());
        let mut pipe = server.0.stdin.take().unwrap();
        let failed = tx.clone();
        thread::spawn(move || {
            for msg in writes {
                if send(&mut pipe, &msg).is_err() {
                    let _ = failed.send(Event::Failed);
                    break;
                }
            }
        });
        let mut clients = Clients::default();
        let start = Instant::now();
        let mut last = start;
        let mut initializing = None;
        loop {
            if let Ok((mut socket, _)) = self.listener.accept() {
                // On macOS it doesn't wait either, like the listener, and
                // can't be set up once its client has left.
                let ready = socket
                    .set_nonblocking(false)
                    .and_then(|()| socket.set_read_timeout(Some(SECOND)))
                    .and_then(|()| socket.set_write_timeout(Some(SECOND)));
                if ready.is_err() {
                    continue;
                }
                let Ok(hello) = read(&mut BufReader::new(&socket)) else {
                    continue;
                };
                match hello["action"].as_str() {
                    Some("status") => {
                        let pid = server.0.id();
                        let _ = send(
                            &socket,
                            &json!({"id":self.id,"instance":self.name,"pid":pid,"memoryKiB":rss(pid),
                            "mode":self.setting.mode,"cwd":self.cwd,"uptime":start.elapsed().as_secs(),
                            "clients":clients.active.values().map(|(c,_)|c).collect::<Vec<_>>()}),
                        );
                    }
                    Some("restart") => {
                        if Library::local()?.shared_server(&self.setting.key).is_err() {
                            let _ = send(
                                &socket,
                                &json!({"error":"This deployment has retired. Reconnect with the current configuration."}),
                            );
                            continue;
                        }
                        let _ = send(&socket, &json!({"restarting":true}));
                        return Ok(true);
                    }
                    _ => {
                        let Some(client) = hello["client"].as_str().filter(|s| s.len() <= 128)
                        else {
                            continue;
                        };
                        if clients.active.len() >= 64
                            || socket.write_all(&[1]).is_err()
                            || socket.set_read_timeout(None).is_err()
                        {
                            continue;
                        }
                        clients.next += 1;
                        reader(socket.try_clone()?, Some(clients.next), tx.clone());
                        clients.active.insert(clients.next, (client.into(), socket));
                    }
                }
            }
            if !clients.active.is_empty() {
                last = Instant::now();
            } else if last.elapsed().as_secs() >= self.setting.idle {
                return Ok(false);
            }
            if clients.router.starting()
                && initializing.get_or_insert_with(Instant::now).elapsed() > 30 * SECOND
            {
                bail!("Server initialization timed out.")
            }
            let Ok(event) = rx.recv_timeout(Duration::from_millis(20)) else {
                continue;
            };
            let sends = match event {
                Event::Client(id, v) if clients.active.contains_key(&id) => clients
                    .router
                    .client(id, v)
                    .unwrap_or_else(|_| clients.remove(id)),
                Event::Client(..) => continue,
                Event::Gone(id) => clients.remove(id),
                Event::Server(v) => clients.router.server(v)?,
                Event::Failed => bail!(
                    "Server exited or returned invalid or oversized output. Reconnect to start a fresh session."
                ),
            };
            clients.route(sends, &out)?;
        }
    }
}

pub fn worker(key: &str) -> Result<()> {
    rustix::process::setsid()?;
    let library = Library::local()?;
    let (id, setting, cwd) = library.shared_server(key)?;
    let (name, vars) = identity(&cwd, &setting)?;
    ensure!(
        env::current_dir()? == cwd,
        "Use mcp connect to launch workers"
    );
    let dir = Directory::open(&library.root)?;
    let path = dir.socket(&name);
    let error = dir.path().join(format!("{name}.error"));
    let lock = fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.path().join(format!("{name}.lock")))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(fs::TryLockError::WouldBlock) => return Ok(()),
        Err(e) => return Err(e.into()),
    }
    let _ = fs::remove_file(&path);
    let listener = UnixListener::bind(&path)?;
    listener.set_nonblocking(true)?;
    let worker = Worker {
        name: &name,
        id: &id,
        cwd: &cwd,
        setting: &setting,
        environment: &vars,
        listener,
    };
    let _ = fs::remove_file(&error);
    let result = loop {
        match worker.serve() {
            Ok(true) => continue,
            Ok(false) => break Ok(()),
            Err(e) => {
                let time = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
                let message =
                    json!({"id":id,"instance":name,"error":e.to_string(),"time":time,"cwd":cwd});
                let mut temp = tempfile::NamedTempFile::new_in(dir.path())?;
                send(temp.as_file_mut(), &message)?;
                temp.persist(&error)?;
                break Err(e);
            }
        }
    };
    let _ = fs::remove_file(path);
    result
}
