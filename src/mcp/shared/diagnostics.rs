//! A test uses a disposable process. Route its handshake through the same
//! tools-only session as a real client, without touching existing workers.
use super::{
    Mode, consolidate, eligible, hash,
    router::{Router, Send},
    runtime::{Server, environment, read, send},
};
use crate::{State, inventory::Inventory, secrets::Filter};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    env, fs,
    io::{BufReader, Read, Write},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

pub struct Probe {
    definition: Value,
    /// Without the values of variables.
    command: String,
    executable: PathBuf,
    cwd: PathBuf,
    vars: BTreeMap<String, String>,
    review: String,
    secrets: Filter,
}

impl Probe {
    pub fn prepare(
        inv: &Inventory,
        state: &State,
        id: &str,
        home: &Path,
        project: Option<&Path>,
    ) -> Result<Self> {
        let item = consolidate::source(inv, id)?;
        let address = |server: &serde_json::Value| Some(server["url"].as_str()?.to_owned());
        if let Some(url) = item.server.as_ref().and_then(address) {
            bail!(
                "{} runs at {url}, so there is nothing to start here",
                item.name
            );
        }
        let setting = consolidate::lookup(&state.sharing, id);
        // A shared server starts from its shared config.
        let mut definition = match setting {
            Some(s) => s.config()?,
            None => eligible(item)?,
        };
        let command = crate::mcp::command_line(&definition);
        let mut secrets = Filter::default();
        if setting.is_none() {
            crate::mcp::fill(item, &mut definition)?;
            for name in crate::mcp::reads(item) {
                secrets.learn(&name, &env::var(&name).unwrap_or_default());
            }
        }
        learn(&mut secrets, &definition);
        let cwd = project.unwrap_or(home);
        if let Some(project) = project {
            ensure!(
                setting.is_none_or(|s| s.mode != Mode::Global),
                "Global servers always run from home"
            );
            ensure!(
                state.catalog.projects.contains(project),
                "Choose a registered project"
            );
        }
        ensure!(
            cwd.is_dir() && cwd.canonicalize()? == cwd,
            "Working directory unavailable"
        );
        let vars = environment()?;
        let program = definition["command"].as_str().context("Missing command")?;
        let executable = which(program, &vars["PATH"]).with_context(|| {
            format!("Can't run `{program}`. Install it, or check that it's on your PATH.")
        })?;
        let meta = fs::metadata(&executable)?;
        let review = hash(serde_json::to_vec(&(
            "doctor",
            id,
            state.version,
            &definition,
            cwd,
            &vars,
            &executable,
            meta.dev(),
            meta.ino(),
            meta.ctime(),
            meta.ctime_nsec(),
        ))?);
        Ok(Self {
            definition,
            command,
            executable,
            cwd: cwd.to_owned(),
            vars,
            review,
            secrets,
        })
    }
    pub(super) fn review(&self) -> &str {
        &self.review
    }
    pub fn report(&self) -> Value {
        json!({
            "command": self.command,
            "executable": self.executable,
            "cwd": self.cwd,
            "review": self.review,
        })
    }
    /// Tell what the server wrote if it fails, without its secrets when
    /// `hide` is on.
    pub fn run(mut self, token: &str, hide: bool) -> Result<Value> {
        ensure!(
            token == self.review,
            "The config or program changed. Try the test again."
        );
        self.definition["command"] = json!(self.executable);
        let start = Instant::now();
        let mut server = Server::start(&self.definition, &self.vars, &self.cwd, Stdio::piped())?;
        let log = Log::new(server.0.stderr.take().context("Missing error pipe")?);
        let input = server.0.stdout.take().context("Missing output pipe")?;
        let output = server.0.stdin.take().context("Missing input pipe")?;
        let (tx, rx) = mpsc::sync_channel(1);
        thread::spawn(move || {
            let _ = tx.send(inspect(input, output));
        });
        let answer = rx.recv_timeout(Duration::from_secs(30)).context(
            "No answer within 30 seconds. A first run can take longer while its package downloads, so try again. If it still fails, check the command and whether it needs you to sign in.",
        );
        let error = match answer.flatten() {
            Ok(mut result) => {
                result["elapsedMs"] = json!(start.elapsed().as_millis());
                return Ok(result);
            }
            Err(error) => error,
        };
        let (what, answer) = match error.downcast_ref() {
            Some(Fault::Closed(when)) => (stopped(&server, when), ""),
            Some(Fault::Refused(_, answer)) => (error.to_string(), answer.as_str()),
            None => (error.to_string(), ""),
        };
        // Stopping it closes its output.
        drop(server);
        let text = format!("{}\n{}", plain(answer), log.end());
        let text = if hide { self.secrets.hide(&text) } else { text };
        let lines = last(&text);
        ensure!(
            !lines.is_empty(),
            "{what} It gave no reason. Run its command in a terminal to see more."
        );
        // The app shows what follows the blank line as the server's own words.
        bail!("{what}\n\n{lines}")
    }
}

/// The program that a search path finds.
pub(crate) fn which(program: &str, path: &str) -> Option<PathBuf> {
    env::split_paths(path)
        .map(|dir| dir.join(program))
        .find(|p| p.is_file() && rustix::fs::access(p, rustix::fs::Access::EXEC_OK).is_ok())
}

/// How a server failed, and what it was doing then.
#[derive(Debug)]
enum Fault {
    Closed(&'static str),
    /// It answered with an error, in its own words.
    Refused(&'static str, String),
}

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::Closed(when) => write!(f, "The server closed the connection {when}."),
            Self::Refused(when, _) => write!(f, "The server answered with an error {when}."),
        }
    }
}

/// When a request was sent, for someone who doesn't know the protocol.
fn when(method: &str) -> &'static str {
    match method {
        "initialize" => "while it was starting",
        _ => "while listing its tools",
    }
}

/// Values of a server's own settings that are secret.
fn learn(secrets: &mut Filter, definition: &Value) {
    for key in ["env", "headers"] {
        for (name, value) in definition[key].as_object().into_iter().flatten() {
            secrets.learn(name, value.as_str().unwrap_or_default());
        }
    }
    let args = definition["args"].as_array().into_iter().flatten();
    let args = args.filter_map(Value::as_str).collect::<Vec<_>>();
    for (i, arg) in args.iter().enumerate() {
        match arg.split_once(['=', ':']) {
            Some((name, value)) => secrets.learn(name, value),
            None if arg.starts_with('-') => {
                secrets.learn(arg, args.get(i + 1).unwrap_or(&""));
            }
            None => {}
        }
    }
}

/// The end of what a server writes to stderr. It's read all along, because a
/// full pipe would stop the server.
struct Log {
    text: Arc<Mutex<Vec<u8>>>,
    done: mpsc::Receiver<()>,
}

impl Log {
    const KEPT: usize = 64 * 1024;

    fn new(mut errors: impl Read + std::marker::Send + 'static) -> Self {
        let text = Arc::new(Mutex::new(vec![]));
        let (tx, done) = mpsc::channel();
        let kept = text.clone();
        thread::spawn(move || {
            let mut part = [0; 4096];
            while let Ok(n @ 1..) = errors.read(&mut part) {
                let Ok(mut kept) = kept.lock() else { break };
                kept.extend(&part[..n]);
                if kept.len() > 2 * Self::KEPT {
                    // Part of a line could hide where a secret starts.
                    let cut = kept.len() - Self::KEPT;
                    let line = kept[cut..].iter().position(|b| *b == b'\n');
                    kept.drain(..line.map_or(cut, |at| cut + at + 1));
                }
            }
            let _ = tx.send(());
        });
        Self { text, done }
    }

    fn end(self) -> String {
        // Something it started may keep the pipe open.
        let _ = self.done.recv_timeout(Duration::from_millis(500));
        let bytes = self.text.lock().map(|text| text.clone());
        plain(&String::from_utf8_lossy(&bytes.unwrap_or_default()))
    }
}

/// Text without colors and other terminal codes, which could also split a
/// secret in two.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => match chars.next() {
                Some('[') => _ = chars.find(|c| ('@'..='~').contains(c)),
                Some(']') => _ = chars.find(|c| *c == '\u{7}' || *c == '\\'),
                _ => {}
            },
            '\n' => out.push(c),
            '\t' => out.push_str("  "),
            c if !c.is_control() => out.push(c),
            _ => {}
        }
    }
    out
}

fn last(text: &str) -> String {
    let lines = text.lines().map(str::trim_end);
    let lines = lines.filter(|line| !line.is_empty()).collect::<Vec<_>>();
    let short = |line: &&str| match line.char_indices().nth(400) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => (*line).to_owned(),
    };
    let start = lines.len().saturating_sub(15);
    let lines = lines[start..].iter().map(short).collect::<Vec<_>>();
    lines.join("\n")
}

fn stopped(server: &Server, when: &str) -> String {
    // It may close its output a moment before it exits.
    let code = (0..25).find_map(|_| {
        let code = server.exit_code();
        if code.is_none() {
            thread::sleep(Duration::from_millis(20));
        }
        code
    });
    let what = match code {
        Some(code) => format!("stopped with exit code {code}"),
        None => "closed the connection".into(),
    };
    format!("The server {what} {when}.")
}

fn inspect(input: impl Read, mut output: impl Write) -> Result<Value> {
    let mut input = BufReader::new(input);
    let mut router = Router::default();
    let mut request = |id: u64, method: &str, params: Value| -> Result<Value> {
        // A server that quits early can fail the write before the read.
        let lost = |e: anyhow::Error| match e.is::<serde_json::Error>() {
            true => anyhow::anyhow!(
                "The server wrote something other than MCP to its output {}. Its logs have to go to stderr.",
                when(method)
            ),
            false => anyhow::Error::msg(Fault::Closed(when(method))),
        };
        let message = json!({"jsonrpc":"2.0","id":id,"method":method,"params":params});
        for action in router.client(1, message)? {
            if let Send::Server(v) = action {
                send(&mut output, &v).map_err(lost)?;
            }
        }
        for _ in 0..128 {
            let frame = read(&mut input).map_err(lost)?;
            for action in router.server(frame)? {
                match action {
                    Send::Server(v) => send(&mut output, &v).map_err(lost)?,
                    Send::Client(_, v) if v["id"] == id => {
                        if let Some(error) = v.get("error") {
                            let words = error["message"].as_str().unwrap_or_default();
                            bail!(Fault::Refused(when(method), words.into()));
                        }
                        if method == "initialize" {
                            router.client(
                                1,
                                json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
                            )?;
                        }
                        return Ok(v["result"].clone());
                    }
                    _ => {}
                }
            }
        }
        bail!("The server sent too many messages {}.", when(method))
    };
    let hello = request(0, "initialize", json!({"protocolVersion":"2025-11-25"}))?;
    let mut tools = Vec::new();
    let mut size = 0;
    let mut params = json!({});
    for page in 1..=32 {
        let result = request(page, "tools/list", params)?;
        for tool in result["tools"].as_array().context("Invalid tool list")? {
            let name = tool["name"].as_str().context("Missing tool name")?;
            ensure!(
                tools.len() < 1024 && !name.is_empty() && name.len() <= 256,
                "Invalid or oversized tool list"
            );
            // Harnesses pass on the name, description and input schema.
            size += ["name", "description", "inputSchema"]
                .iter()
                .filter_map(|key| tool.get(key))
                .map(|v| v.to_string().len())
                .sum::<usize>();
            tools.push(name.to_owned());
        }
        let Some(cursor) = result.get("nextCursor") else {
            tools.sort();
            return Ok(json!({
                "tools": tools,
                "tokens": size.div_ceil(4),
                "protocol": hello["protocolVersion"],
            }));
        };
        ensure!(cursor.is_string(), "Invalid tool cursor");
        params = json!({"cursor":cursor});
    }
    bail!("Too many pages of tools")
}
