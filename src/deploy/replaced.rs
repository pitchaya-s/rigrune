//! What deployments took the place of. Removing one puts the earlier version
//! back, so turning something on and off again leaves a harness as it was.
use super::{Operation, Owned, matches_receipt, recovery::Journal};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Original {
    /// The backup that holds it. A deployment that took over an identical
    /// copy left it where it was.
    pub backup: Option<PathBuf>,
    pub content: Owned,
}

/// A settings file as it was before servers were taken out, with its digest.
pub type Backup = (PathBuf, String);

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Replaced {
    #[serde(default)]
    pub(super) files: BTreeMap<PathBuf, Original>,
    /// MCP servers by settings file and name.
    #[serde(default)]
    servers: BTreeMap<PathBuf, BTreeMap<String, Backup>>,
    /// Folders RigRune made for deployments.
    #[serde(default)]
    folders: BTreeSet<PathBuf>,
    /// Harnesses RigRune made skip another one's folder, with whether it
    /// made their settings file.
    #[serde(default)]
    pub restricted: BTreeMap<String, bool>,
}

impl Replaced {
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
            && self.servers.is_empty()
            && self.folders.is_empty()
            && self.restricted.is_empty()
    }

    pub fn servers(&self, path: &Path) -> Option<&BTreeMap<String, Backup>> {
        self.servers.get(path)
    }

    /// How to take a deployed file, link or skill away, with its review line.
    pub(super) fn removal(&self, path: &Path, journal: &Journal) -> (String, Operation) {
        let at = path.display();
        let original = self.files.get(path).cloned();
        match original.or_else(|| journal.original(path)) {
            Some(Original { backup: None, .. }) => (
                format!("Already there · {at} was there before this deployment and stays"),
                Operation::Forget(path.into()),
            ),
            Some(Original {
                backup: Some(backup),
                content,
            }) if matches_receipt(&backup, &content) => (
                format!("Put back · {at} as it was before this deployment"),
                Operation::PutBack(path.into()),
            ),
            _ => (
                format!("Remove · {at}. A backup stays in History"),
                Operation::Remove(path.into()),
            ),
        }
    }

    /// Record the servers a deployment took out of a file, unless they were
    /// RigRune's own.
    pub(super) fn take(
        &mut self,
        path: &Path,
        names: &BTreeSet<String>,
        before: Option<&Owned>,
        backup: &Backup,
    ) {
        let ours = before.map(deployed).unwrap_or_default();
        for name in names.iter().filter(|name| !ours.contains(name)) {
            self.servers
                .entry(path.into())
                .or_default()
                .insert(name.clone(), backup.clone());
        }
    }

    /// Forget the servers whose replacement is gone from a file.
    pub(super) fn settle(&mut self, path: &Path, after: Option<&Owned>) {
        let ours = after.map(deployed).unwrap_or_default();
        if let Some(servers) = self.servers.get_mut(path) {
            servers.retain(|name, _| ours.contains(name));
            if servers.is_empty() {
                self.servers.remove(path);
            }
        }
    }

    /// Record the folders that a new file at `path` needs.
    pub(super) fn make_way(&mut self, path: &Path) {
        let missing = path.ancestors().skip(1).take_while(|dir| !dir.exists());
        self.folders.extend(missing.map(Path::to_owned));
    }

    /// Keep track of folders an undone removal needed again.
    pub(super) fn reuse(&mut self, earlier: &Self) {
        self.folders.extend(earlier.folders.iter().cloned());
    }

    /// Remove the folders RigRune made that hold nothing any more.
    pub(super) fn tidy(&mut self) {
        // A folder sorts before what is in it.
        for dir in std::mem::take(&mut self.folders).into_iter().rev() {
            match fs::remove_dir(&dir) {
                Ok(()) => (),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                Err(_) => _ = self.folders.insert(dir),
            }
        }
    }
}

/// The names of the servers a deployment put in a file.
fn deployed(receipt: &Owned) -> BTreeSet<&String> {
    match receipt {
        Owned::Patch { entries, .. }
        | Owned::Native {
            imports: entries, ..
        } => entries.values().collect(),
        _ => BTreeSet::new(),
    }
}
