//! A harness home made of links to the user's own, with a few resources more.
//! For harnesses that can only be told where their whole home is.
use anyhow::{Context, Result};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    ffi::OsString,
    fs,
    io::Write,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, symlink},
    path::{Path, PathBuf},
};

/// Make a folder that only this user can read.
pub(super) fn folder(path: &Path) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true).mode(0o700).create(path)?;
    Ok(())
}

/// Write a file that only this user can read.
pub(super) fn write(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        folder(parent)?;
    }
    let mut options = fs::File::options();
    let options = options.write(true).create(true).truncate(true).mode(0o600);
    let mut file = options
        .open(path)
        .with_context(|| format!("Could not write {}", path.display()))?;
    Ok(file.write_all(text.as_bytes())?)
}

#[derive(Default)]
pub(super) struct Overlay {
    /// Links to the user's files, with the file each leads to.
    files: Vec<(PathBuf, PathBuf)>,
    /// Folders that are part ours, with the user's folder and what was in
    /// them at the start.
    folders: Vec<(PathBuf, PathBuf, BTreeSet<OsString>)>,
}

impl Overlay {
    /// Put everything from `own` and `extra` into `out`. What both have, `out`
    /// gets from `extra`, and settings and instructions are joined.
    pub fn lay(&mut self, own: &Path, extra: &Path, out: &Path) -> Result<()> {
        folder(out)?;
        let names = |path: &Path| -> Result<BTreeSet<OsString>> {
            if !path.is_dir() {
                return Ok(BTreeSet::new());
            }
            fs::read_dir(path)?.map(|e| Ok(e?.file_name())).collect()
        };
        let (ours, theirs) = (names(own)?, names(extra)?);
        for name in ours.union(&theirs) {
            let (from, add, to) = (own.join(name), extra.join(name), out.join(name));
            // A link into the library counts as what it leads to.
            let real = from.canonicalize();
            let Ok(kind) = fs::symlink_metadata(&add) else {
                // One that leads nowhere has nothing to read.
                let Ok(real) = real else { continue };
                symlink(&real, &to)?;
                if real.is_file() {
                    self.files.push((to, real));
                }
                continue;
            };
            let Ok(real) = real else {
                fs::rename(&add, &to)?;
                continue;
            };
            if kind.is_dir() && real.is_dir() && !add.join("SKILL.md").exists() {
                self.lay(&real, &add, &to)?;
            } else if let Some(text) = joined(&real, &add)? {
                write(&to, &text)?;
            } else {
                fs::rename(&add, &to)?;
            }
        }
        if own.is_dir() {
            let known = ours.union(&theirs).cloned().collect();
            self.folders
                .push((out.to_owned(), own.canonicalize()?, known));
        }
        Ok(())
    }

    /// Programs often save a file by putting a new one in its place, which
    /// takes the place of our link. Hand it on, so that a refreshed sign-in
    /// reaches the user's own home while other sessions still need it.
    pub fn keep_up(&mut self) {
        for (link, real) in &self.files {
            let replaced = fs::symlink_metadata(link).is_ok_and(|m| m.is_file());
            if !replaced {
                continue;
            }
            // Copy it first. The harness always finds one of the two.
            let (Some(near), Some(here)) = (real.parent(), link.parent()) else {
                continue;
            };
            let hand_on = || -> Result<()> {
                let mut copy = tempfile::NamedTempFile::new_in(near)?;
                std::io::copy(&mut fs::File::open(link)?, &mut copy)?;
                copy.as_file().sync_all()?;
                copy.persist(real)?;
                let spare = tempfile::Builder::new().tempdir_in(here)?;
                let next = spare.path().join("link");
                symlink(real, &next)?;
                Ok(fs::rename(next, link)?)
            };
            let _ = hand_on();
        }
    }

    /// Keep what the harness made in its home, such as a first sign-in.
    pub fn finish(&mut self) {
        self.keep_up();
        for (folder, own, known) in &self.folders {
            for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
                let (name, to) = (entry.file_name(), own.join(entry.file_name()));
                let socket = entry
                    .file_type()
                    .is_ok_and(|kind| !kind.is_file() && !kind.is_dir());
                if !known.contains(&name) && !socket && fs::symlink_metadata(&to).is_err() {
                    let _ = fs::rename(entry.path(), to);
                }
            }
        }
    }
}

/// Two files as one, for files that hold a list of independent things.
fn joined(own: &Path, extra: &Path) -> Result<Option<String>> {
    if !own.is_file() || !extra.is_file() {
        return Ok(None);
    }
    let name = extra.file_name().unwrap_or_default().to_string_lossy();
    let read = |path: &Path| {
        fs::read_to_string(path).with_context(|| format!("Could not read {}", path.display()))
    };
    Ok(match name.rsplit('.').next() {
        Some("md") if matches!(&*name, "AGENTS.md" | "GEMINI.md") => {
            Some(format!("{}\n\n{}", read(own)?.trim_end(), read(extra)?))
        }
        Some("json" | "jsonc") => {
            let mut all = settings(own)?;
            join(&mut all, settings(extra)?, "");
            Some(serde_json::to_string_pretty(&all)?)
        }
        Some("toml") => {
            let mut all = settings(own)?;
            join(&mut all, settings(extra)?, "");
            Some(toml::to_string(&all)?)
        }
        _ => None,
    })
}

pub(super) fn settings(path: &Path) -> Result<Value> {
    if !path.is_file() {
        return Ok(Value::Object(Default::default()));
    }
    crate::inventory::parse_config(path)
        .with_context(|| format!("Could not read {}", path.display()))
}

/// Add `more` to `all`. A server comes from one of them, never from both.
fn join(all: &mut Value, more: Value, key: &str) {
    match (all, more) {
        (Value::Object(all), Value::Object(more)) => {
            for (name, value) in more {
                match all.get_mut(&name) {
                    Some(there) if !matches!(key, "mcpServers" | "mcp_servers") => {
                        join(there, value, &name);
                    }
                    _ => {
                        all.insert(name, value);
                    }
                }
            }
        }
        (Value::Array(all), Value::Array(more)) => all.extend(more),
        (all, more) => *all = more,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_users_own_home_stays_and_gets_a_refreshed_sign_in() -> Result<()> {
        let area = tempfile::tempdir()?;
        let root = area.path().canonicalize()?;
        let (own, extra, out) = (root.join("own"), root.join("extra"), root.join("out"));
        write(&own.join("auth.json"), "old")?;
        write(&own.join("skills/mine/SKILL.md"), "mine")?;
        write(&own.join("skills/both/notes.md"), "mine")?;
        let settings = r#"{"theme":"dark","mcpServers":{"a":{"url":"x"},"b":{"command":"b"}}}"#;
        write(&own.join("settings.json"), settings)?;
        write(&extra.join("skills/both/SKILL.md"), "theirs")?;
        let more = r#"{"mcpServers":{"a":{"command":"a"}}}"#;
        write(&extra.join("settings.json"), more)?;

        let mut overlay = Overlay::default();
        overlay.lay(&own, &extra, &out)?;
        let read = |path: &str| fs::read_to_string(root.join(path));
        assert_eq!(read("out/skills/mine/SKILL.md")?, "mine");
        // One skill never gets files from another.
        assert!(!out.join("skills/both/notes.md").exists());
        assert_eq!(
            serde_json::from_str::<Value>(&read("out/settings.json")?)?,
            serde_json::json!({
                "theme": "dark",
                "mcpServers": {"a": {"command": "a"}, "b": {"command": "b"}},
            })
        );
        assert_eq!(read("own/settings.json")?, settings);
        assert!(!own.join("skills/both/SKILL.md").exists());

        // The harness saves a new sign-in in place of the link.
        write(&root.join("new"), "new")?;
        fs::rename(root.join("new"), out.join("auth.json"))?;
        overlay.keep_up();
        assert_eq!(read("own/auth.json")?, "new");
        assert!(out.join("auth.json").is_symlink());
        write(&out.join("made.json"), "made")?;
        overlay.finish();
        assert_eq!(read("own/made.json")?, "made");
        fs::remove_dir_all(&out)?;
        assert_eq!(read("own/skills/mine/SKILL.md")?, "mine");
        Ok(())
    }
}
