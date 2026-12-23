//! A test uses a disposable process. Route its handshake through the same
//! tools-only session as a real client, without touching existing workers.
use super::{
    Mode, consolidate, eligible, hash,
    router::{Router, Send},
    runtime::{Server, environment, read, send},
};
use crate::{State, inventory::Inventory};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    env, fs,
    io::{BufReader, Read, Write},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::mpsc,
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
        let setting = consolidate::lookup(&state.sharing, id);
        // A shared server starts from its shared config.
        let mut definition = match setting {
            Some(s) => s.config()?,
            None => eligible(item)?,
        };
        let command = crate::mcp::command_line(&definition);
        if setting.is_none() {
            crate::mcp::fill(item, &mut definition)?;
        }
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
        let executable = env::split_paths(&vars["PATH"])
            .map(|dir| dir.join(program))
            .find(|p| p.is_file() && rustix::fs::access(p, rustix::fs::Access::EXEC_OK).is_ok())
            .with_context(|| {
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
        })
    }
    pub fn report(&self) -> Value {
        json!({
            "command": self.command,
            "executable": self.executable,
            "cwd": self.cwd,
            "review": self.review,
        })
    }
    pub fn run(mut self, token: &str) -> Result<Value> {
        ensure!(
            token == self.review,
            "The config or program changed. Try the test again."
        );
        self.definition["command"] = json!(self.executable);
        let start = Instant::now();
        let mut server = Server::start(&self.definition, &self.vars, &self.cwd)?;
        let input = server.0.stdout.take().context("Missing output pipe")?;
        let output = server.0.stdin.take().context("Missing input pipe")?;
        let (tx, rx) = mpsc::sync_channel(1);
        thread::spawn(move || {
            let _ = tx.send(inspect(input, output));
        });
        let answer = rx.recv_timeout(Duration::from_secs(30)).context(
            "No answer within 30 seconds. A first run can take longer while its package downloads, so try again. If it still fails, check the command and whether it needs you to sign in.",
        )?;
        let mut result = answer.map_err(|e| match e.downcast_ref() {
            Some(Closed(method)) => stopped(&server, method),
            None => e,
        })?;
        result["elapsedMs"] = json!(start.elapsed().as_millis());
        Ok(result)
    }
}

/// The method that was waiting when a server closed the connection.
#[derive(Debug)]
struct Closed(String);

impl std::fmt::Display for Closed {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "The server closed the connection during {}", self.0)
    }
}

/// Never includes what the server wrote to stderr, which can hold secrets.
fn stopped(server: &Server, method: &str) -> anyhow::Error {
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
    anyhow::anyhow!("The server {what} during {method}. Run its command in a terminal to see why.")
}

fn inspect(input: impl Read, mut output: impl Write) -> Result<Value> {
    let mut input = BufReader::new(input);
    let mut router = Router::default();
    let mut request = |id: u64, method: &str, params: Value| -> Result<Value> {
        // A server that quits early can fail the write before the read.
        let lost = |e: anyhow::Error| match e.is::<serde_json::Error>() {
            true => anyhow::anyhow!(
                "The server wrote something other than MCP to its output during {method}. Its logs have to go to stderr."
            ),
            false => anyhow::Error::msg(Closed(method.into())),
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
                        ensure!(v.get("error").is_none(), "Server rejected {method}");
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
        bail!("Too many messages while waiting for {method}")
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
