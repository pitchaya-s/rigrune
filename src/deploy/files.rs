use super::{Operation, Owned, hash};
use crate::inventory::{links, read_bytes, read_settings, read_text};
use anyhow::{Result, bail, ensure};
use rustix::fs::{Mode, OFlags, mkdirat, open, openat};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    os::fd::OwnedFd,
    path::{Component, Path, PathBuf},
};

/// The most that one skill or import can have.
pub(crate) const MAX_FILES: usize = 16_384;
pub(crate) const MAX_BYTES: usize = 256_000_000;

pub fn matches_receipt(path: &Path, owned: &Owned) -> bool {
    match owned {
        Owned::Copy { digest, skill } => {
            copy_digest(path, *skill).is_ok_and(|actual| &actual == digest)
        }
        Owned::Folder(expected) => folder_hash(path).is_ok_and(|actual| &actual == expected),
        Owned::Link(src) => fs::read_link(path).is_ok_and(|p| p == *src),
        Owned::Patch { .. } | Owned::Native { .. } => {
            read_settings(path).is_ok_and(|text| crate::mcp::intact(path, &text, owned))
        }
        Owned::Document(digest) => read_bytes(path).is_ok_and(|s| hash(s) == *digest),
        Owned::Hooks { entries, .. } => read_settings(path).is_ok_and(|text| {
            crate::hooks::contains(
                &text,
                &entries.values().flatten().cloned().collect::<Vec<_>>(),
            )
        }),
    }
}

/// The folder an operation would have to change but can't.
pub(crate) fn read_only(operation: &Operation) -> Option<PathBuf> {
    use rustix::fs::{Access, access};
    if matches!(operation, Operation::Remember(..) | Operation::Forget(_)) {
        return None;
    }
    let path = match operation {
        // It may sit behind a link.
        Operation::Write { path, .. } => links::resolve(path).ok()?,
        operation => operation.destination().clone(),
    };
    let folder = path.ancestors().skip(1).find(|folder| folder.is_dir())?;
    access(folder, Access::WRITE_OK | Access::EXEC_OK)
        .is_err()
        .then(|| folder.to_owned())
}

pub fn copy_digest(path: &Path, skill: bool) -> Result<String> {
    if skill {
        skill_fingerprint(path)
    } else {
        Ok(hash(read_text(path)?))
    }
}

// Stage privately. Recovery verifies the staged digest against the reviewed
// source before publishing it, just as it verifies the old destination.
pub(super) fn stage_copy(source: &Path, slot: &Path, skill: bool, expected: &str) -> Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    if skill {
        ensure!(
            !slot.starts_with(source),
            "Cannot stage a copy inside its source"
        );
        fs::create_dir(slot)?;
        ensure!(
            walk_skill(source, Some(slot))? == expected,
            "Skill changed since review"
        );
    } else {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(slot)?;
        file.write_all(read_text(source)?.as_bytes())?;
        file.sync_all()?;
    }
    Ok(())
}

/// Write new files out to the disk. All at once, because a disk's journal takes
/// as long for one file as for many.
pub(crate) fn flush(files: &[impl AsRef<Path> + Sync]) -> std::io::Result<()> {
    std::thread::scope(|scope| {
        let parts = files.chunks(files.len().div_ceil(32).max(1)).map(|part| {
            scope.spawn(|| {
                part.iter()
                    .try_for_each(|file| fs::File::open(file)?.sync_all())
            })
        });
        let threads: Vec<_> = parts.collect();
        threads
            .into_iter()
            .try_for_each(|thread| thread.join().expect("a thread that only syncs"))
    })
}

// The harness will see the whole directory, including scripts and binary assets.
pub(super) fn skill_fingerprint(root: &Path) -> Result<String> {
    walk_skill(root, None)
}

fn walk_skill(root: &Path, destination: Option<&Path>) -> Result<String> {
    use std::io::{Read, Write};
    use std::os::unix::fs::MetadataExt;
    ensure!(root.canonicalize()? == root, "Skill source changed");
    let mut buffer = [0u8; 16384];
    let mut pending = vec![root.to_owned()];
    let mut directories = vec![];
    let mut copies = vec![];
    let mut entries = BTreeMap::new();
    let mut remaining = MAX_BYTES;
    while let Some(dir) = pending.pop() {
        ensure!(dir.canonicalize()? == dir, "Skill directory changed");
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            let rel = path.strip_prefix(root)?;
            ensure!(
                entries.len() < MAX_FILES && rel.components().count() <= 32,
                "Too many skill files or nested folders"
            );
            let meta = fs::symlink_metadata(&path)?;
            let output = destination.map(|base| base.join(rel));
            if output.is_some() {
                ensure!(
                    meta.mode() & 0o7000 == 0,
                    "Unsupported special permissions in skill"
                );
            }
            let content = if meta.is_dir() {
                if let Some(path) = output {
                    fs::create_dir(&path)?;
                    directories.push((path, meta.permissions()));
                }
                pending.push(path.clone());
                None
            } else {
                ensure!(
                    meta.is_file(),
                    "Contains links or special files, which RigRune doesn't deploy"
                );
                let fd = open(
                    &path,
                    OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK,
                    Mode::empty(),
                )?;
                let mut f = fs::File::from(fd);
                ensure!(f.metadata()?.is_file(), "Skill file changed");
                let mut digest = Sha256::new();
                let mut copy = output.as_ref().map(fs::File::create_new).transpose()?;
                loop {
                    let n = f.read(&mut buffer)?;
                    if n == 0 {
                        break;
                    }
                    ensure!(n <= remaining, "Skill exceeds the 256 MB review limit");
                    remaining -= n;
                    digest.update(&buffer[..n]);
                    if let Some(file) = &mut copy {
                        file.write_all(&buffer[..n])?;
                    }
                }
                if let Some(file) = copy {
                    file.set_permissions(meta.permissions())?;
                    copies.extend(output);
                }
                Some(format!("{:x}", digest.finalize()))
            };
            entries.insert(rel.to_owned(), (meta.mode(), content));
        }
    }
    ensure!(
        entries.contains_key(Path::new("SKILL.md")),
        "Missing SKILL.md"
    );
    if let Some(root) = destination {
        flush(&copies)?;
        for (dir, permissions) in directories.into_iter().rev() {
            let file = fs::File::open(dir)?;
            file.set_permissions(permissions)?;
            file.sync_all()?;
        }
        fs::File::open(root)?.sync_all()?;
    }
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
