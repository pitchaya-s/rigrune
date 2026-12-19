//! The lock spans the entire request, including journal writes and the final scan.
use crate::{
    Catalog,
    deploy::{Assignment, Owned, recovery},
    package,
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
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
}

pub(super) struct LockedLibrary {
    pub path: PathBuf,
    pub state: State,
    _lock: fs::File,
}

impl LockedLibrary {
    pub fn open(root: &Path) -> Result<Self> {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(root)?;
        ensure!(root.canonicalize()? == root, "Linked state directory");
        let lock = fs::File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(root.join("lock"))?;
        lock.lock()?;
        let path = root.join("library-v1.json");
        let state: State = if path.try_exists()? {
            serde_json::from_reader(fs::File::open(&path)?)?
        } else {
            State::default()
        };
        Ok(Self {
            path,
            state,
            _lock: lock,
        })
    }
}

pub(crate) fn persist(path: &Path, state: &mut State) -> Result<()> {
    state.version += 1;
    let parent = path.parent().context("Invalid library path")?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer_pretty(&mut temp, &state)?;
    temp.flush()?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    fs::File::open(parent)?.sync_all()?;
    Ok(())
}
