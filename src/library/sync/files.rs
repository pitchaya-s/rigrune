//! The files of a resource by the ID Git gives their content. Two versions
//! compare without reading either, so a library of any size fits in memory.
use crate::{
    inventory::read_up_to,
    package::{contents::Contents, discovery::FILE_LIMIT},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
};

/// The files of one resource by path, as in [`Contents`].
pub(super) type Files = BTreeMap<String, Blob>;

pub(super) type Id = [u8; 20];

#[derive(Clone)]
enum Place {
    /// Everything but skills, which are small and get compared line by line.
    Memory(Arc<[u8]>),
    Disk(Arc<Path>),
    Repository,
}

#[derive(Clone)]
pub(super) struct Blob {
    pub id: Id,
    pub size: usize,
    place: Place,
}

impl PartialEq for Blob {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

fn id(bytes: &[u8]) -> Id {
    let mut hash = Sha1::new();
    hash.update(format!("blob {}\0", bytes.len()));
    hash.update(bytes);
    hash.finalize().into()
}

impl Blob {
    /// A file on this computer, and what is in it now.
    pub fn disk(path: &Path) -> Result<(Self, Vec<u8>)> {
        let bytes = read_up_to(path, FILE_LIMIT)?;
        let blob = Self {
            id: id(&bytes),
            size: bytes.len(),
            place: Place::Disk(path.into()),
        };
        Ok((blob, bytes))
    }

    /// One of the repository's files, from what `git ls-tree` says.
    pub fn repository(object: &str, size: usize) -> Option<Self> {
        let mut id = Id::default();
        for (at, byte) in id.iter_mut().enumerate() {
            *byte = u8::from_str_radix(object.get(at * 2..at * 2 + 2)?, 16).ok()?;
        }
        let place = Place::Repository;
        Some(Self { id, size, place })
    }

    pub fn object(&self) -> String {
        self.id.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    pub fn is_away(&self) -> bool {
        matches!(self.place, Place::Repository)
    }

    /// The content of one that isn't in the repository only.
    pub fn read(&self) -> Result<Vec<u8>> {
        match &self.place {
            Place::Memory(bytes) => Ok(bytes.to_vec()),
            Place::Disk(path) => {
                let (now, bytes) = Self::disk(path)?;
                ensure!(
                    now == *self,
                    "{} changed in the meantime. Sync again",
                    path.display()
                );
                Ok(bytes)
            }
            Place::Repository => anyhow::bail!("Git has to read this file"),
        }
    }
}

/// Where to find a file's content again, after the review was made.
#[derive(Serialize, Deserialize)]
pub(super) enum Kept {
    Text(String),
    Disk(PathBuf, Id, usize),
    Repository(Id, usize),
}

impl From<&Blob> for Kept {
    fn from(blob: &Blob) -> Self {
        match &blob.place {
            // Only text is ever shown, and this isn't any.
            Place::Memory(bytes) => {
                Self::Text(String::from_utf8(bytes.to_vec()).unwrap_or_else(|_| "\0".into()))
            }
            Place::Disk(path) => Self::Disk(path.to_path_buf(), blob.id, blob.size),
            Place::Repository => Self::Repository(blob.id, blob.size),
        }
    }
}

impl From<Kept> for Blob {
    fn from(kept: Kept) -> Self {
        let (id, size, place) = match kept {
            Kept::Text(text) => return text.into_bytes().into(),
            Kept::Disk(path, id, size) => (id, size, Place::Disk(path.into())),
            Kept::Repository(id, size) => (id, size, Place::Repository),
        };
        Self { id, size, place }
    }
}

impl From<Vec<u8>> for Blob {
    fn from(bytes: Vec<u8>) -> Self {
        Self {
            id: id(&bytes),
            size: bytes.len(),
            place: Place::Memory(bytes.into()),
        }
    }
}

/// Files whose content is at hand.
pub(super) fn held(contents: Contents) -> Files {
    let files = contents.into_iter();
    files.map(|(path, bytes)| (path, bytes.into())).collect()
}

/// The content of files that are in memory, as those of a note always are.
pub(super) fn plain(files: &Files) -> Contents {
    let read = |(path, blob): (&String, &Blob)| Some((path.clone(), blob.read().ok()?));
    files.iter().filter_map(read).collect()
}

/// The content of the file a resource is made of, unless it's a skill.
pub(super) fn only(files: &Files) -> Result<Vec<u8>> {
    files.get("").context("It has no content")?.read()
}
