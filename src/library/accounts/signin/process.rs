use super::*;
use std::{
    process::Child,
    sync::mpsc::{self, SyncSender},
};

pub(super) fn arguments<'a>(tool: &str, email: Option<&'a str>) -> Result<Vec<&'a str>> {
    Ok(match tool {
        "agy" => vec!["login", "--no-browser"],
        "claude" => action_args(tool, "login", email, None)?,
        "codex" => vec!["login", "--device-auth"],
        "kiro-cli" => vec!["login", "--use-device-flow"],
        "copilot" => vec!["login", "--device-code"],
        _ => bail!("Unsupported sign-in"),
    })
}

struct Login(Child);
impl Drop for Login {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn read(mut pipe: impl Read + Send + 'static, tx: SyncSender<Value>, tool: &'static str) {
    thread::spawn(move || {
        let mut buf = [0; 4096];
        let mut transcript = Vec::new();
        while let Ok(n) = pipe.read(&mut buf) {
            if n == 0 {
                break;
            }
            if transcript.len() >= 65536 {
                continue;
            }
            transcript.extend_from_slice(&buf[..n]);
            if let Some(prompt) = prompt::parse(tool, &transcript) {
                let _ = tx.send(prompt);
                let _ = std::io::copy(&mut pipe, &mut std::io::sink());
                break;
            }
        }
    });
}

pub(super) fn run(
    listener: &UnixListener,
    bin: &Path,
    home: &Path,
    tool: &'static str,
    args: &[&str],
    ready: impl FnOnce(),
) -> Result<()> {
    let mut child = Login(
        Command::new(bin)
            .args(args)
            .current_dir(home)
            .env("BROWSER", crate::system::tool("true"))
            .env("NO_COLOR", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("Unable to start sign-in")?,
    );
    let (tx, rx) = mpsc::sync_channel(2);
    read(child.0.stdout.take().unwrap(), tx.clone(), tool);
    read(child.0.stderr.take().unwrap(), tx, tool);
    let start = Instant::now();
    let mut last = start;
    let mut state = json!({"state":"starting"});
    ready();
    loop {
        if let Some(status) = child.0.try_wait()? {
            ensure!(
                status.success(),
                "Sign-in failed. Check the CLI version and try again."
            );
            return Ok(());
        }
        ensure!(
            last.elapsed().as_secs() < 75 && start.elapsed().as_secs() < 900,
            "Sign-in expired"
        );
        if state["state"] == "starting" {
            ensure!(
                start.elapsed().as_secs() < 45,
                "No supported sign-in link received. Update the CLI or use the terminal."
            );
            if let Ok(prompt) = rx.try_recv() {
                state = prompt;
            }
        }
        if let Some((stream, req)) = receive(listener, tool)? {
            last = Instant::now();
            match req.operation.as_str() {
                "cancel" => {
                    let _ = serde_json::to_writer(stream, &json!({"state":"cancelling"}));
                    bail!("Sign-in cancelled");
                }
                "submit" if state["manual"] == true => {
                    let code = req.code.as_deref().unwrap_or("").trim();
                    if code.is_empty()
                        || code.len() > 4096
                        || !code.bytes().all(|c| c.is_ascii_graphic())
                    {
                        let _ = serde_json::to_writer(stream, &json!({"state":"invalid"}));
                        continue;
                    }
                    let mut input = child.0.stdin.take().context("Code already submitted")?;
                    writeln!(input, "{code}").context("The harness stopped accepting codes")?;
                    state = json!({"state":"waiting"});
                }
                _ => {}
            }
            let _ = serde_json::to_writer(stream, &state);
        }
        thread::sleep(Duration::from_millis(80));
    }
}
