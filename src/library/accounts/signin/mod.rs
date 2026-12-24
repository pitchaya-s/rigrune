//! A short-lived process owns each interactive CLI across independent SSH
//! requests. Only the same OS user can reach its private Unix socket.
mod process;
pub(crate) mod prompt;
use super::*;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Read,
    os::unix::{
        fs::{DirBuilderExt, MetadataExt},
        net::{UnixListener, UnixStream},
        process::CommandExt,
    },
    time::{Duration, Instant},
};
#[derive(Serialize, Deserialize)]
pub(crate) struct Request {
    pub(crate) provider: String,
    pub(crate) operation: String,
    pub(crate) session: Option<String>,
    pub(crate) code: Option<String>,
    pub(crate) email: Option<String>,
}
impl Request {
    fn tool(&self) -> Result<&'static str> {
        TOOLS
            .iter()
            .find(|(label, name)| *label == self.provider && supported(name))
            .map(|(_, name)| *name)
            .context("Browser sign-in is unavailable")
    }
}
pub(crate) fn supported(tool: &str) -> bool {
    matches!(tool, "claude" | "codex" | "agy" | "kiro-cli" | "copilot")
}

const PREFIX: &str = "rigrune-login-";
const TIMEOUT: Duration = Duration::from_secs(6);
pub(crate) fn request(req: Request) -> Result<Value> {
    req.tool()?;
    if matches!(req.operation.as_str(), "start" | "park") {
        ensure!(
            req.code.is_none() && req.session.is_none(),
            "Invalid login request"
        );
        let mut worker = Command::new(std::env::current_exe()?)
            .arg("login-worker")
            .process_group(0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut output = BufReader::new(worker.stdout.take().unwrap());
        let input = worker.stdin.take().unwrap();
        thread::spawn(move || {
            let _ = worker.wait();
        });
        serde_json::to_writer(input, &req)?;
        let mut line = String::new();
        output.read_line(&mut line)?;
        let result: Value = serde_json::from_str(&line).context("Sign-in worker unavailable")?;
        if let Some(error) = result["error"].as_str() {
            bail!("{error}")
        }
        return Ok(result);
    }
    ensure!(
        matches!(req.operation.as_str(), "poll" | "cancel" | "submit"),
        "Unknown sign-in operation"
    );
    let id = req.session.as_deref().context("Missing sign-in session")?;
    ensure!(
        id.len() == 32 && id.bytes().all(|b| b.is_ascii_alphanumeric()),
        "Invalid sign-in session"
    );
    let dir = Path::new("/tmp").join(format!("{PREFIX}{id}"));
    let meta = dir
        .symlink_metadata()
        .context("Sign-in expired. Refresh accounts and retry.")?;
    ensure!(
        meta.is_dir()
            && meta.uid() == rustix::process::getuid().as_raw()
            && meta.mode() & 0o077 == 0,
        "Invalid sign-in directory"
    );
    let stream = UnixStream::connect(dir.join("control"))?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    serde_json::to_writer(&stream, &req)?;
    stream.shutdown(std::net::Shutdown::Write)?;
    Ok(serde_json::from_reader(stream.take(16384))?)
}

pub(crate) fn worker() -> Result<()> {
    let req: Request = serde_json::from_reader(std::io::stdin().take(16384))?;
    let library = crate::Library::local()?;
    let tool = req.tool()?;
    let dir = tempfile::Builder::new()
        .prefix(PREFIX)
        .rand_bytes(32)
        .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
        .tempdir_in("/tmp")?;
    let id = dir
        .path()
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .trim_start_matches(PREFIX);
    let listener = UnixListener::bind(dir.path().join("control"))?;
    listener.set_nonblocking(true)?;
    let mut started = false;
    let result = (|| {
        let home = &library.home;
        let bin = binary(home, tool).context("Harness unavailable")?;
        let park = match req.operation.as_str() {
            "park" => {
                switching::check_supported(tool)?;
                Some(req.email.as_deref().context("Missing current sign-in")?)
            }
            "start" => None,
            _ => bail!("Unsupported sign-in"),
        };
        let args = process::arguments(
            tool,
            if park.is_none() {
                req.email.as_deref()
            } else {
                None
            },
        )?;
        let mut run = || {
            process::run(&listener, &bin, home, tool, &args, || {
                println!("{}", json!({"session":id}));
                started = true;
            })
        };
        if let Some(name) = park {
            switching::during_login(&library.root, home, tool, &bin, name, run)
        } else {
            let path = library.root.join("sign-ins").join(tool);
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(&path)?;
            let lock = fs::File::open(path)?;
            lock.try_lock().context("A sign-in is already running")?;
            if switching::supported(tool) {
                switching::check_ready(&library.root, tool)?;
            }
            run()
        }
    })();
    let reply = match result {
        Ok(()) => json!({"state":"done"}),
        Err(e) => json!({"state":"failed","error":e.to_string()}),
    };
    if !started {
        println!("{reply}");
        return Ok(());
    }
    let until = Instant::now() + Duration::from_secs(30);
    while Instant::now() < until {
        if let Some((stream, _)) = receive(&listener, tool)?
            && serde_json::to_writer(stream, &reply).is_ok()
        {
            break;
        }
        thread::sleep(Duration::from_millis(80));
    }
    Ok(())
}

fn receive(listener: &UnixListener, tool: &str) -> Result<Option<(UnixStream, Request)>> {
    let stream = match listener.accept() {
        Ok((s, _)) => s,
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    // On macOS it doesn't wait either, like the listener, and can't be set up
    // once the other side has left.
    let ready = stream
        .set_nonblocking(false)
        .and_then(|()| stream.set_read_timeout(Some(TIMEOUT)))
        .and_then(|()| stream.set_write_timeout(Some(TIMEOUT)));
    if ready.is_err() {
        return Ok(None);
    }
    if let Ok(req) = serde_json::from_reader::<_, Request>((&stream).take(16384))
        && req.tool().ok() == Some(tool)
    {
        return Ok(Some((stream, req)));
    }
    Ok(None)
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub(crate) fn open_login(provider: String, url: String) -> std::result::Result<(), String> {
    if url.len() > 8192
        || url.chars().any(|c| c.is_control() || c.is_whitespace())
        || !TOOLS
            .iter()
            .any(|(label, tool)| *label == provider && prompt::allowed(tool, &url))
    {
        return Err("Unexpected authorization URL".into());
    }
    let mut child = Command::new(crate::system::opener())
        .arg(url)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Copy the link into your browser.")?;
    thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}
