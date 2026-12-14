use super::{Owned, hash};
use crate::inventory::read_text;
use anyhow::{Result, bail, ensure};
use rustix::fs::{Mode, OFlags, mkdirat, open, openat};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    os::fd::OwnedFd,
    path::{Component, Path},
};
pub fn matches_receipt(path: &Path, owned: &Owned) -> bool {
    match owned {
        Owned::Folder(expected) => folder_hash(path).is_ok_and(|actual| &actual == expected),
        Owned::Link(src) => fs::read_link(path).is_ok_and(|p| p == *src),
        Owned::Native { digest, .. } | Owned::Patch { digest, .. } | Owned::Document(digest) => {
            read_text(path).is_ok_and(|s| hash(s) == *digest)
        }
    }
}

// The harness will see the whole directory, including scripts and binary assets.
pub(super) fn skill_fingerprint(root: &Path) -> Result<String> {
    use std::io::Read;
    use std::os::unix::fs::MetadataExt;
    ensure!(root.canonicalize()? == root, "Skill source changed");
    let mut pending = vec![root.to_owned()];
    let mut entries = BTreeMap::new();
    let mut remaining = 64 * 1024 * 1024;
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let rel = path.strip_prefix(root)?;
            ensure!(
                entries.len() < 4096 && rel.components().count() <= 32,
                "Too many skill files or nested folders"
            );
            let meta = fs::symlink_metadata(&path)?;
            let content = if meta.is_dir() {
                pending.push(path.clone());
                None
            } else {
                ensure!(
                    meta.is_file(),
                    "Review linked or special files before activation"
                );
                let fd = open(
                    &path,
                    OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK,
                    Mode::empty(),
                )?;
                let f = fs::File::from(fd);
                ensure!(f.metadata()?.is_file(), "Skill file changed");
                let mut digest = Sha256::new();
                let bytes = std::io::copy(&mut f.take(remaining + 1), &mut digest)?;
                ensure!(bytes <= remaining, "Skill exceeds the 64 MiB review limit");
                remaining -= bytes;
                Some(format!("{:x}", digest.finalize()))
            };
            entries.insert(rel.to_owned(), (meta.mode(), content));
        }
    }
    ensure!(
        entries.contains_key(Path::new("SKILL.md")),
        "Missing SKILL.md"
    );
    Ok(hash(serde_json::to_vec(&entries)?))
}

pub(super) fn folder_hash(path: &Path) -> Result<String> {
    ensure!(
        path.canonicalize()? == path && path.join("SKILL.md").is_file(),
        "Use an unlinked skill directory"
    );
    let mut files = BTreeMap::new();
    let mut remaining = 6 * 1024 * 1024;
    crate::package::collect(path, Path::new(""), &mut files, &mut remaining)?;
    Ok(hash(serde_json::to_vec(&files)?))
}
pub fn directory(path: &Path) -> Result<OwnedFd> {
    let flags = OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::RDONLY;
    let mut dir = open("/", flags, Mode::empty())?;
    for part in path.components() {
        match part {
            Component::RootDir => continue,
            Component::Normal(name) => {
                if let Err(e) = mkdirat(&dir, name, Mode::from_raw_mode(0o700))
                    && e != rustix::io::Errno::EXIST
                {
                    return Err(e.into());
                }
                dir = openat(&dir, name, flags, Mode::empty())?;
            }
            _ => bail!("Invalid parent path"),
        }
    }
    Ok(dir)
}
