//! Each shared server's config lives in its own private file, named by its
//! digest. Library state and History keep only the digest, so environment
//! values such as API keys never reach them.
use super::{Registry, Shared};
use crate::deploy::hash;
use anyhow::{Result, ensure};
use std::{
    collections::BTreeSet,
    fs,
    io::Write,
    os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
};

pub fn folder(root: &Path) -> PathBuf {
    root.join("mcp").join("servers")
}

fn private(dir: &Path) -> Result<()> {
    fs::DirBuilder::new()
        .mode(0o700)
        .recursive(true)
        .create(dir)?;
    for d in [dir.parent().unwrap_or(dir), dir] {
        let meta = fs::symlink_metadata(d)?;
        ensure!(
            meta.is_dir()
                && meta.uid() == rustix::process::geteuid().as_raw()
                && meta.mode() & 0o077 == 0,
            "Expected a private folder · {}",
            d.display()
        );
    }
    Ok(())
}

impl Shared {
    /// Move a config from older library state into memory. It is written to
    /// its private file on the next save.
    fn migrate(&mut self) {
        if self.digest.is_empty() && !self.definition.is_null() {
            let text = serde_json::to_string_pretty(&self.definition).unwrap_or_default() + "\n";
            self.digest = hash(&text);
            self.text = Some(text);
            self.definition = serde_json::Value::Null;
        }
    }
}

/// Read every config the registry refers to. A missing or changed file
/// leaves the server without a config, which stops it from starting.
pub fn load(root: &Path, registry: &mut Registry) {
    for s in registry.values_mut() {
        s.migrate();
        if s.text.is_some() || s.digest.is_empty() {
            continue;
        }
        let path = folder(root).join(format!("{}.json", s.digest));
        s.text = fs::read_to_string(path)
            .ok()
            .filter(|text| hash(text) == s.digest);
    }
}

/// Write configs that are new, then remove those nothing refers to.
/// `kept` lists digests that History can still restore.
pub fn save(root: &Path, registry: &mut Registry, kept: &BTreeSet<String>) -> Result<()> {
    load(root, registry);
    let dir = folder(root);
    if registry.is_empty() && kept.is_empty() && !dir.exists() {
        return Ok(());
    }
    private(&dir)?;
    for s in registry.values() {
        let Some(text) = &s.text else { continue };
        let path = dir.join(format!("{}.json", s.digest));
        if path.exists() {
            continue;
        }
        let mut temp = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o600))
            .tempfile_in(&dir)?;
        temp.write_all(text.as_bytes())?;
        temp.as_file().sync_all()?;
        temp.persist(&path)?;
    }
    let used: BTreeSet<_> = registry
        .values()
        .map(|s| s.digest.clone())
        .chain(kept.iter().cloned())
        .collect();
    for entry in fs::read_dir(&dir)?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some(digest) = name.strip_suffix(".json")
            && !used.contains(digest)
        {
            let _ = fs::remove_file(entry.path());
        }
    }
    fs::File::open(&dir)?.sync_all()?;
    Ok(())
}

/// A config written by hand, checked and ready to store.
pub fn parse(text: &str) -> Result<serde_json::Value> {
    ensure!(text.len() <= 256 * 1024, "Expected a config under 256 KB");
    let value: serde_json::Value = serde_json::from_str(text).map_err(|e| {
        anyhow::anyhow!(
            "Invalid JSON at line {}, column {}. Use plain JSON without comments",
            e.line(),
            e.column()
        )
    })?;
    crate::mcp::definition::validate(&value)?;
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::shared::{Mode, runtime::Server};
    use serde_json::json;
    use std::io::Read;

    #[test]
    fn older_state_moves_to_a_private_file() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().canonicalize()?;
        let mut registry: Registry = serde_json::from_value(json!({"mcp:x#docs": {
            "mode": "global", "idle": 30, "key": "k", "definition": {"command": "docs"}
        }}))?;
        load(&root, &mut registry);
        save(&root, &mut registry, &BTreeSet::new())?;
        let s = &registry["mcp:x#docs"];
        assert_eq!(s.config()?, json!({"command": "docs"}));
        let saved = serde_json::to_string(&registry)?;
        assert!(!saved.contains("definition") && saved.contains(&s.digest));
        let file = folder(&root).join(format!("{}.json", s.digest));
        assert_eq!(fs::metadata(&file)?.mode() & 0o777, 0o600);
        // A file changed outside RigRune stops the server from starting.
        fs::write(&file, "{\"command\":\"other\"}")?;
        let mut reread: Registry = serde_json::from_str(&saved)?;
        load(&root, &mut reread);
        assert!(reread["mcp:x#docs"].config().is_err());
        assert_eq!(reread["mcp:x#docs"].mode, Mode::Global);
        Ok(())
    }

    #[test]
    fn servers_start_with_the_config_environment_and_folder() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path().canonicalize()?;
        fs::create_dir(dir.join("work"))?;
        let config = json!({"command":"/bin/sh","args":["-c","echo $TOKEN $(pwd)"],
            "env":{"TOKEN":"set"},"cwd":"work"});
        let vars = [("PATH".to_owned(), "/usr/bin:/bin".to_owned())].into();
        let mut server = Server::start(&config, &vars, &dir, std::process::Stdio::null())?;
        let mut out = String::new();
        server.0.stdout.take().unwrap().read_to_string(&mut out)?;
        assert_eq!(out.trim(), format!("set {}", dir.join("work").display()));
        Ok(())
    }
}
