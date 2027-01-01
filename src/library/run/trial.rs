//! Try a prompt in a harness and see whether it opens a skill. The harness
//! starts in an empty folder where it can only read, and stops as soon as the
//! skill is open.
use super::{Run, headless};
use crate::{
    Catalog,
    inventory::{self, Resource},
    library::{Library, accounts, activity::logs, storage::LockedLibrary},
    secrets, system,
};
use anyhow::{Context, Result, ensure};
use rustix::process::{Pid, Signal, kill_process};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    io::Read,
    path::Path,
    process::Stdio,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant, SystemTime},
};
use wait_timeout::ChildExt;

/// The folder each trial runs in. Harnesses file its session under this name.
pub(super) const FOLDER: &str = "rigrune-skill-test";
/// Seconds until a harness has to be done.
pub(super) const LIMIT: u64 = 180;
/// The most to keep of what a harness prints.
const KEEP: usize = 1 << 20;

#[derive(Clone, Deserialize, Serialize)]
#[serde(tag = "operation", rename_all = "lowercase")]
pub(crate) enum Request {
    /// The harnesses that are installed, and which of them have the skill.
    Harnesses {
        id: String,
    },
    /// Start one session with this prompt.
    Start {
        /// The skill.
        id: String,
        harness: String,
        /// The one it usually has, when left out.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        model: Option<String>,
        /// How much the model thinks, also the usual when left out.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        effort: Option<String>,
        prompt: String,
        /// What to stop them all by.
        batch: String,
    },
    Stop {
        batch: String,
    },
}

const NAMES_ONLY: &str = "Codex goes by the name of a skill, because it no longer reads \
descriptions up front. Choose a name that says what the skill does, or set \
omit_skill_descriptions = false under [features] in ~/.codex/config.toml.";

/// Whether a session or its log is from a trial.
pub(crate) fn is_trial(path: &Path) -> bool {
    // Some harnesses make one name out of a whole path.
    path.to_string_lossy().contains(FOLDER)
}

impl Library {
    pub(crate) fn trial(&self, request: Request) -> Result<Value> {
        let (id, harness, model, effort, prompt, batch) = match request {
            Request::Harnesses { id } => {
                let (skill, _) = self.skill(&id)?;
                let home = skill.locations.get("Home");
                let mut found = self.harnesses()?;
                for harness in &mut found {
                    let name = harness["name"].as_str();
                    let has = home.is_some_and(|names| names.iter().any(|n| Some(*n) == name));
                    harness["has"] = has.into();
                }
                // Versions without this one start every test with the usual one.
                return Ok(json!({"harnesses": found, "models": true}));
            }
            Request::Stop { batch } => return self.stop_sessions(&batch),
            Request::Start {
                id,
                harness,
                model,
                effort,
                prompt,
                batch,
            } => (id, harness, model, effort, prompt, batch),
        };
        ensure!(!prompt.trim().is_empty(), "The prompt is empty");
        let harness = accounts::TOOLS
            .iter()
            .find_map(|(name, _)| (*name == harness).then_some(*name))
            .context("Unknown harness")?;
        let (skill, catalog) = self.skill(&id)?;
        let folder = skill.path.file_name().unwrap_or_default();
        let names = [skill.name.clone(), folder.to_string_lossy().into_owned()];
        let mut run = self.prepare(harness, &[id].into(), &skill.name, true)?;
        run.model(&model.unwrap_or_default())?;
        run.effort(harness, &effort.unwrap_or_default())?;
        fs::write(run.area.path().join("batch"), batch)?;
        let program = run.program.clone();
        let mut result = run.attempt(harness, prompt.trim(), |run, start, printed| {
            opened(self, &catalog, harness, run, start, printed)
                .iter()
                // A plugin's skill comes with the name of the plugin.
                .any(|name| names.iter().any(|n| name.rsplit(':').next() == Some(n)))
        })?;
        if harness == "Codex" && result["opened"] == false && names_only(&program) {
            result["note"] = NAMES_ONLY.into();
        }
        if let Some(said) = result["said"].as_str() {
            result["said"] = short(said).into();
        }
        Ok(result)
    }

    fn skill(&self, id: &str) -> Result<(Resource, Catalog)> {
        let state = LockedLibrary::open(&self.root)?.state;
        let inv = inventory::scan_state(&self.home, &state);
        let item = inv.items.into_iter().find(|item| item.id == id);
        let item = item.context("This skill is gone. Refresh and try again")?;
        ensure!(item.kind == "Skill", "Only skills can be tested");
        Ok((item, state.catalog))
    }

    fn stop_sessions(&self, batch: &str) -> Result<Value> {
        for run in fs::read_dir(self.root.join("runs")).into_iter().flatten() {
            let run = run?.path();
            if fs::read_to_string(run.join("batch")).is_ok_and(|text| text == batch) {
                fs::write(run.join("stop"), "").ok();
            }
        }
        Ok(json!({}))
    }
}

/// Whether this Codex lists skills without their descriptions, which it does
/// since 0.176 unless someone turned that off.
fn names_only(codex: &Path) -> bool {
    let features = system::limited(codex, 1, 10)
        .args(["features", "list"])
        .stdin(Stdio::null())
        .output();
    let features = features.map(|out| String::from_utf8_lossy(&out.stdout).into_owned());
    features.is_ok_and(|text| {
        text.lines().any(|line| {
            let mut words = line.split_whitespace();
            words.next() == Some("omit_skill_descriptions") && words.next_back() == Some("true")
        })
    })
}

/// The skills it has opened so far.
fn opened(
    library: &Library,
    catalog: &Catalog,
    harness: &str,
    run: &Run,
    start: SystemTime,
    printed: &str,
) -> Vec<String> {
    if harness != "Cursor" {
        let found = logs::opened_in(&library.home, catalog, harness, &run.cwd, start);
        return found.into_iter().collect();
    }
    // Its log leaves out how skills are read, but it prints every tool call.
    let events = printed.lines().filter(|line| line.contains("SKILL.md"));
    let events = events.filter_map(|line| serde_json::from_str::<Value>(line).ok());
    let calls = events.filter(|event| event["type"] == "tool_call");
    let mut names = vec![];
    for call in calls {
        let tools = call["tool_call"].as_object().into_iter().flatten();
        for (_, tool) in tools {
            for key in ["path", "command"] {
                let text = tool["args"][key].as_str().unwrap_or_default();
                names.extend(logs::opened(text).into_iter().map(str::to_owned));
            }
        }
    }
    names
}

impl Run {
    pub(super) fn attempt(
        mut self,
        harness: &str,
        prompt: &str,
        opened: impl Fn(&Self, SystemTime, &str) -> bool,
    ) -> Result<Value> {
        let mut args = self.args.clone();
        args.extend(headless(harness, std::mem::take(&mut self.limits), prompt));
        let start = (SystemTime::now(), Instant::now());
        let mut child = system::limited(&self.program, 2, self.limit)
            .args(args)
            .envs(&self.env)
            .current_dir(&self.cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .with_context(|| format!("Could not start {}", self.program.display()))?;
        let mut printed = Tail::of(child.stdout.take());
        let mut complaints = Tail::of(child.stderr.take());
        let mut found = false;
        let mut stopped = false;
        let status = loop {
            if let Some(status) = child.wait_timeout(Duration::from_millis(700))? {
                break status;
            }
            if let Some(overlay) = &mut self.overlay {
                overlay.keep_up();
            }
            stopped = self.area.path().join("stop").exists();
            found = !stopped && opened(&self, start.0, &printed.text());
            if (found || stopped)
                && let Some(pid) = Pid::from_raw(child.id() as i32)
            {
                // It passes this on to everything the harness started.
                let _ = kill_process(pid, Signal::TERM);
                break child.wait()?;
            }
        };
        if let Some(overlay) = &mut self.overlay {
            overlay.finish();
        }
        let seconds = start.1.elapsed().as_secs();
        printed.finish();
        complaints.finish();
        if stopped {
            return Ok(json!({"stopped": true, "seconds": seconds}));
        }
        // Some write their log at the end.
        found = found || opened(&self, start.0, &printed.text());
        let said = match harness {
            "Cursor" => printed
                .text()
                .lines()
                .rev()
                .filter_map(|line| serde_json::from_str::<Value>(line).ok())
                .find_map(|event| Some(event["result"].as_str()?.to_owned()))
                .unwrap_or_default(),
            _ => printed.text(),
        };
        let said = plain(&said);
        if !found && (!status.success() || said.is_empty()) {
            let why = plain(&complaints.text());
            let why = if why.is_empty() { &said } else { &why };
            // Codex says the prompt again first.
            let asked = plain(prompt);
            let why = why
                .rfind(&asked)
                .map_or(&why[..], |at| &why[at + asked.len()..]);
            let last = reason(why);
            let problem = match status.code() {
                Some(124) => format!("{harness} wasn't done after {} minutes", self.limit / 60),
                _ if last.is_empty() => format!("{harness} stopped without an answer"),
                _ => last.join("\n"),
            };
            return Ok(json!({"problem": problem, "seconds": seconds}));
        }
        let mut result = json!({"opened": found, "seconds": seconds});
        if !found {
            result["said"] = said.into();
        }
        Ok(result)
    }
}

/// The lines that most likely say why something failed: the last error and
/// what follows, or else the end.
fn reason(printed: &str) -> Vec<String> {
    let lines = printed.lines().map(str::trim);
    let mut lines = lines.filter(|line| !line.is_empty()).collect::<Vec<_>>();
    lines.dedup();
    let error = |line: &&str| line.to_lowercase().starts_with("error");
    let from = lines.iter().rposition(error);
    let from = from.unwrap_or(lines.len().saturating_sub(6));
    let start = |line: &str| line.chars().take(300).collect();
    lines.into_iter().skip(from).take(6).map(start).collect()
}

/// Without colors and secrets.
fn plain(text: &str) -> String {
    let text = system::uncolored(text);
    secrets::take_out(text.trim()).0
}

/// Not longer than someone would read here.
pub(super) fn short(text: &str) -> String {
    match text.char_indices().nth(2000) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.into(),
    }
}

/// What a program prints, read while it runs so that it never has to wait.
#[derive(Default)]
struct Tail {
    kept: Arc<Mutex<Vec<u8>>>,
    reader: Option<thread::JoinHandle<()>>,
}

impl Tail {
    fn of(pipe: Option<impl Read + Send + 'static>) -> Self {
        let mut tail = Self::default();
        let Some(mut pipe) = pipe else {
            return tail;
        };
        let into = tail.kept.clone();
        tail.reader = Some(thread::spawn(move || {
            let mut part = [0; 8192];
            while let Ok(n @ 1..) = pipe.read(&mut part) {
                let Ok(mut all) = into.lock() else { return };
                all.extend(&part[..n]);
                let over = all.len().saturating_sub(KEEP);
                all.drain(..over);
            }
        }));
        tail
    }

    /// Wait for the rest. Something the program left running can keep the
    /// pipe open, so don't wait long.
    fn finish(&mut self) {
        for _ in 0..20 {
            if self.reader.as_ref().is_none_or(|r| r.is_finished()) {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
    }

    fn text(&self) -> String {
        let all = self.kept.lock().map(|all| all.clone()).unwrap_or_default();
        String::from_utf8_lossy(&all).into_owned()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_the_reason() {
        for (printed, expected) in [
            // Codex repeats itself, Antigravity adds every model.
            (
                "hook: Done\n\nERROR: No quota\nERROR: No quota\n",
                "ERROR: No quota",
            ),
            (
                "error: no such model\nModels:\n1\n2\n3\n4\n5\n",
                "error: no such model Models: 1 2 3 4",
            ),
            ("1\n2\n3\n4\n5\n6\nSign in first", "2 3 4 5 6 Sign in first"),
        ] {
            assert_eq!(super::reason(printed).join(" "), expected);
        }
    }
}
