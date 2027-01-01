//! Start a harness with some resources for one run only. The deploy planner
//! fills a private folder as if it were an empty home, and each harness is told
//! to read that folder as well. Nothing in the user's own setup changes.
pub(crate) mod ask;
mod models;
mod overlay;
mod reading;
pub(crate) mod trial;
mod wiring;

use super::{Library, State, storage::LockedLibrary};
use crate::{
    Target,
    catalog::Labels,
    deploy::{self, Action, Options, recovery},
    inventory::{self, Resource},
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// The collection the planner sees. Nobody else does.
const GROUP: &str = "This run";
/// What the planner did, in the private folder.
const FILE: &str = "library-v1.json";

pub(crate) struct Run {
    program: PathBuf,
    /// Arguments that make the harness read the private folder.
    pub args: Vec<OsString>,
    /// Arguments for a harness that answers a prompt, such as those that take
    /// tools away.
    limits: Vec<OsString>,
    pub env: BTreeMap<&'static str, OsString>,
    /// What the harness gets, by kind, and what it had already.
    pub added: Vec<(&'static str, String)>,
    pub had: usize,
    /// Lines of the plan someone should know about.
    pub notes: Vec<String>,
    overlay: Option<overlay::Overlay>,
    /// Where the harness starts.
    cwd: PathBuf,
    /// Seconds until a harness that answers a prompt has to be done.
    limit: u64,
    // Fields drop in this order, so the folder goes before its lock.
    area: tempfile::TempDir,
    _lock: fs::File,
}

/// Arguments that make a harness answer one prompt and exit.
pub(crate) fn headless(harness: &str, args: Vec<OsString>, prompt: &str) -> Vec<OsString> {
    // A prompt that starts with a dash would look like an option.
    let dash = if prompt.starts_with('-') { " " } else { "" };
    let prompt = OsString::from(format!("{dash}{prompt}"));
    let (before, flag): (&[&str], Option<&str>) = match harness {
        "Codex" => (&["exec"], None),
        "Kiro" => (&["chat", "--no-interactive"], None),
        "OpenCode" | "Kilo Code" => (&["run"], None),
        _ => (&[], Some("-p")),
    };
    let mut all = before.iter().map(OsString::from).collect::<Vec<_>>();
    all.extend(args);
    all.extend(flag.map(OsString::from));
    all.push(prompt);
    all
}

impl Library {
    /// Prepare a run of `harness` with these resources. One that is `limited`
    /// starts in an empty folder and can only read.
    pub(crate) fn prepare(
        &self,
        harness: &'static str,
        ids: &BTreeSet<String>,
        name: &str,
        limited: bool,
    ) -> Result<Run> {
        let binary = super::accounts::TOOLS
            .iter()
            .find(|(tool, _)| *tool == harness)
            .map(|(_, binary)| *binary)
            .context("Unknown harness")?;
        let program = super::accounts::binary(&self.home, binary)
            .with_context(|| format!("{harness} isn't installed here. There is no {binary}"))?;
        let store = LockedLibrary::open(&self.root)?;
        ensure!(
            !store.state.journal.pending(),
            "An interrupted operation needs review in History."
        );
        let (area, lock) = private_folder(&self.root)?;
        let cwd = if limited {
            let empty = area.path().join(trial::FOLDER);
            overlay::folder(&empty)?;
            empty.canonicalize()?
        } else {
            std::env::current_dir()?
        };
        let inv = inventory::scan_state(&self.home, &store.state);
        let state = &store.state;
        let (had, new): (Vec<&Resource>, Vec<&Resource>) = inv
            .items
            .iter()
            .filter(|item| ids.contains(&item.id))
            .partition(|item| loaded(state, item, harness, &cwd));
        let base = area.path().join("home");
        let place = area.path().join("library");
        for folder in [&base, &place] {
            overlay::folder(folder)?;
        }
        let mut notes = vec![];
        let mut added = vec![];
        if !new.is_empty() {
            let mut private = State::default();
            // Plugin loaders skip links.
            private.catalog.copy_deployments = true;
            private.catalog.groups.insert(GROUP.into());
            private.sharing = state.sharing.clone();
            for item in &new {
                let labels = Labels {
                    groups: BTreeSet::from([GROUP.to_owned()]),
                    ..Default::default()
                };
                private.catalog.labels.insert(item.id.clone(), labels);
            }
            let target = Target {
                group: GROUP.into(),
                harness: harness.into(),
                project: None,
            };
            let mut plan = deploy::plan_among(
                &base,
                &private,
                &inv,
                &[],
                &[],
                target,
                Action::Enable,
                &Options::default(),
            )?;
            notes = std::mem::take(&mut plan.changes);
            notes.retain(|line| {
                ["Left out · ", "Not carried over · ", "Tool limits removed"]
                    .iter()
                    .any(|start| line.starts_with(start))
            });
            for note in &mut notes {
                *note = note.replacen(" · ", ": ", 2);
            }
            let claimed = plan.next.iter().flat_map(|a| a.claims.values().flatten());
            let claimed = claimed.cloned().collect::<BTreeSet<_>>();
            if claimed.is_empty() && !notes.is_empty() {
                // The plan only says that there is nothing to install.
                bail!("{harness} can't use any of this\n{}", notes.join("\n"));
            }
            ensure!(plan.blocked.is_empty(), "{}", plan.blocked.join("\n"));
            for item in &new {
                if claimed.contains(&item.id) {
                    added.push((item.kind, item.name.clone()));
                }
            }
            let review = plan.review.clone();
            let file = place.join(FILE);
            recovery::apply(&file, &mut private, plan, &review, GROUP.into())?;
        }
        let mut wiring = wiring::Wiring::new(&self.home, &state.catalog, area.path(), name);
        if limited {
            wiring.limit(harness, &cwd)?;
        }
        // Kiro reads its limits from the private folder.
        if !added.is_empty() || limited && harness == "Kiro" {
            wiring.connect(harness, &cwd)?;
        }
        notes.extend(wiring.notes);
        let left = wiring.left;
        added.retain(|(kind, name)| {
            let gone =
                |(k, n): &(_, Option<String>)| k == kind && n.as_ref().is_none_or(|n| n == name);
            !left.iter().any(gone)
        });
        Ok(Run {
            program,
            args: wiring.args,
            limits: wiring.limits,
            env: wiring.env,
            added,
            had: had.len(),
            notes,
            overlay: wiring.overlay,
            cwd,
            limit: trial::LIMIT,
            area,
            _lock: lock,
        })
    }
}

/// A folder only this user can read, which a later run removes if this one
/// can't. The library's own lock keeps two runs from doing this at once.
fn private_folder(root: &Path) -> Result<(tempfile::TempDir, fs::File)> {
    let runs = root.join("runs");
    overlay::folder(&runs)?;
    for left in fs::read_dir(&runs)?.flatten() {
        let lock = fs::File::open(left.path().join("lock"));
        if lock.is_ok_and(|lock| lock.try_lock().is_ok()) {
            let _ = fs::remove_dir_all(left.path());
        }
    }
    let area = tempfile::Builder::new().prefix("").tempdir_in(&runs)?;
    let lock = fs::File::create(area.path().join("lock"))?;
    lock.lock()?;
    Ok((area, lock))
}

/// Whether a run that is still going has a resource that `fits`.
pub(super) fn uses(root: &Path, fits: impl Fn(&String) -> bool) -> bool {
    let runs = fs::read_dir(root.join("runs"));
    runs.into_iter().flatten().flatten().any(|run| {
        let going = fs::File::open(run.path().join("lock"))
            .is_ok_and(|lock| matches!(lock.try_lock(), Err(fs::TryLockError::WouldBlock)));
        let text = fs::read(run.path().join("library").join(FILE));
        let state = text.ok().filter(|_| going);
        let state = state.and_then(|text| serde_json::from_slice::<State>(&text).ok());
        let mut assignments = state.iter().flat_map(|state| &state.assignments);
        assignments.any(|a| a.claims.values().flatten().any(&fits))
    })
}

/// Whether this harness reads the resource when it starts in `cwd`.
fn loaded(state: &State, item: &Resource, harness: &str, cwd: &Path) -> bool {
    let mut places = item.locations.iter();
    let mut deployed = state.assignments.iter();
    places.any(|(place, readers)| {
        readers.contains(&harness) && (place == "Home" || cwd.starts_with(place))
    }) || deployed.any(|assignment| {
        let target = &assignment.target;
        target.harness == harness
            && target.project.as_ref().is_none_or(|p| cwd.starts_with(p))
            && assignment.claims.values().any(|ids| ids.contains(&item.id))
    })
}

impl Run {
    /// Use this model. An empty one leaves it to the harness.
    fn model(&mut self, model: &str) -> Result<()> {
        let model = model.trim();
        let plain = model.len() <= 200 && !model.contains(char::is_control);
        ensure!(
            plain && !model.starts_with('-'),
            "This isn't the name of a model"
        );
        if !model.is_empty() {
            // Kiro only knows it after its subcommand.
            self.limits.extend(["--model", model].map(Into::into));
        }
        Ok(())
    }

    /// How much its model thinks. An empty one leaves it to the harness.
    fn effort(&mut self, harness: &str, effort: &str) -> Result<()> {
        let effort = effort.trim();
        if effort.is_empty() {
            return Ok(());
        }
        let option = models::effort(harness)
            .with_context(|| format!("{harness} has no option for the effort"))?;
        let word = |c: char| c.is_ascii_alphanumeric() || "-_".contains(c);
        ensure!(
            effort.len() <= 40 && effort.chars().all(word) && !effort.starts_with('-'),
            "This isn't an effort"
        );
        let args = match option {
            "-c" => [
                option.into(),
                format!("model_reasoning_effort=\"{effort}\""),
            ],
            _ => [option.into(), effort.to_owned()],
        };
        self.limits.extend(args.map(OsString::from));
        Ok(())
    }

    /// Run the harness in this terminal and return its exit code. Signals
    /// go to the harness, and this program stays to clean up after it.
    pub(crate) fn start(mut self, args: Vec<OsString>, input: Stdio) -> Result<i32> {
        use rustix::process::{Pid, Signal, kill_process};
        use signal_hook::consts::{SIGHUP, SIGINT, SIGQUIT, SIGTERM};
        use std::{os::unix::process::ExitStatusExt, sync::atomic, time::Duration};
        use wait_timeout::ChildExt;

        let mut stops = vec![];
        for (signal, pass) in [
            // The terminal sends these two to the harness by itself.
            (SIGINT, None),
            (SIGQUIT, None),
            (SIGTERM, Some(Signal::TERM)),
            (SIGHUP, Some(Signal::HUP)),
        ] {
            let flag = std::sync::Arc::new(atomic::AtomicBool::new(false));
            signal_hook::flag::register(signal, flag.clone())?;
            stops.push((flag, pass));
        }
        let mut command = Command::new(&self.program);
        command.args(args).envs(&self.env).stdin(input);
        let mut child = command
            .spawn()
            .with_context(|| format!("Could not start {}", self.program.display()))?;
        let status = loop {
            if let Some(status) = child.wait_timeout(Duration::from_millis(500))? {
                break status;
            }
            for (flag, pass) in &stops {
                if flag.swap(false, atomic::Ordering::Relaxed)
                    && let (Some(signal), Some(pid)) = (pass, Pid::from_raw(child.id() as i32))
                {
                    let _ = kill_process(pid, *signal);
                }
            }
            if let Some(overlay) = &mut self.overlay {
                overlay.keep_up();
            }
        };
        if let Some(overlay) = &mut self.overlay {
            overlay.finish();
        }
        Ok(status
            .code()
            .unwrap_or(128 + status.signal().unwrap_or_default()))
    }
}
