//! The lock spans the entire request, including journal writes and the final scan.
use crate::{
    Catalog,
    deploy::{Assignment, Ids, Owned, recovery, replaced::Replaced},
    package,
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::{ErrorKind, Write},
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize, Default)]
pub(crate) struct State {
    pub(crate) version: u64,
    pub(crate) catalog: Catalog,
    #[serde(default)]
    pub(crate) sharing: crate::mcp::shared::Registry,
    pub(crate) assignments: Vec<Assignment>,
    pub(crate) owned: BTreeMap<PathBuf, Owned>,
    #[serde(default)]
    pub(crate) managed: BTreeMap<PathBuf, PathBuf>,
    #[serde(default)]
    pub(crate) journal: recovery::Journal,
    #[serde(default)]
    pub(crate) imported: BTreeMap<PathBuf, package::Imported>,
    #[serde(default, skip_serializing_if = "Replaced::is_empty")]
    pub(crate) replaced: Replaced,
    /// Harnesses whose deployment isolation switch the user turned off. Every other
    /// switch is on and follows each deployment.
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub(crate) skill_sharing_off: std::collections::BTreeSet<String>,
    /// Named sets of what is deployed in Home.
    #[serde(default, skip_serializing_if = "super::profiles::Profiles::is_empty")]
    pub(crate) profiles: super::profiles::Profiles,
    /// The collections that projects with an `apm.yml` were set up in.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) setups: BTreeMap<PathBuf, package::Setup>,
    /// Files that hide deployments from Git, and have lines from RigRune.
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub(crate) hidden: std::collections::BTreeSet<PathBuf>,
    /// Git repositories that collections sync with, by address.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) repositories: BTreeMap<String, super::sync::Repository>,
}

impl State {
    /// Keep deployments and History with resources whose ID changed. The
    /// catalog moves its own labels.
    pub(crate) fn rekey(&mut self, ids: &Ids) {
        for assignment in &mut self.assignments {
            assignment.rekey(ids);
        }
        for receipt in self.owned.values_mut() {
            receipt.rekey(ids);
        }
        crate::mcp::shared::rekey(&mut self.sharing, ids);
        self.journal.rekey(ids);
        self.profiles.rekey(ids);
        for repository in self.repositories.values_mut() {
            repository.rekey(ids);
        }
    }
}

pub(super) struct LockedLibrary {
    pub path: PathBuf,
    pub state: State,
    lock: Option<fs::File>,
}

impl LockedLibrary {
    /// Let others go on, before something that takes long.
    pub fn unlock(&mut self) {
        self.lock = None;
    }

    pub fn open(root: &Path) -> Result<Self> {
        let made = fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(root);
        let lock = made.and_then(|()| {
            let mut options = fs::File::options();
            options.write(true).create(true).truncate(false);
            options.open(root.join("lock"))
        });
        let lock = match lock {
            // The sandboxes of coding agents allow reading, and a lock doesn't
            // take more. Without the file there is no library to lock.
            Err(e) if e.kind() == ErrorKind::ReadOnlyFilesystem => {
                fs::File::open(root.join("lock")).ok()
            }
            lock => Some(lock?),
        };
        if let Some(lock) = &lock {
            ensure!(root.canonicalize()? == root, "Linked state directory");
            lock.lock()?;
        }
        let path = root.join("library-v1.json");
        let mut state: State = if path.try_exists()? {
            // Reading from the file itself would ask for one byte at a time.
            serde_json::from_slice(&fs::read(&path)?)?
        } else {
            State::default()
        };
        crate::mcp::shared::load_configs(root, &mut state.sharing);
        Ok(Self { path, state, lock })
    }
}

pub(crate) fn persist(path: &Path, state: &mut State) -> Result<()> {
    state.version += 1;
    crate::deploy::hidden::sync(state);
    save(path, state)
}

/// Save what no open window shows, so none of them has to refresh first.
pub(super) fn save(path: &Path, state: &mut State) -> Result<()> {
    let parent = path.parent().context("Invalid library path")?;
    // Shared server configs go to private files before state refers to them.
    let kept = state.journal.digests();
    crate::mcp::shared::save_configs(parent, &mut state.sharing, &kept)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(&serde_json::to_vec(&state)?)?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    fs::File::open(parent)?.sync_all()?;
    Ok(())
}
