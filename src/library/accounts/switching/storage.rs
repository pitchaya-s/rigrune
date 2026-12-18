//! Local sign-in storage. Never transfer API keys, MCP sessions,
//! configuration directories, or the contents of a keyring secret.
use super::*;
use rustix::fs::{CWD, RenameFlags, renameat_with};
use std::os::unix::fs::MetadataExt;

pub(super) enum Storage {
    File {
        live: PathBuf,
        profile: Option<PathBuf>,
    },
    Keyring(keyring::Keyring),
}

fn regular(path: &Path) -> Result<Option<fs::Metadata>> {
    let meta = match path.symlink_metadata() {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    ensure!(
        meta.is_file()
            && meta.nlink() == 1
            && meta.uid() == rustix::process::getuid().as_raw()
            && meta.len() <= 16_000_000,
        "Unsupported linked, shared or oversized account file"
    );
    Ok(Some(meta))
}
/// The exact bytes of a private sign-in file, cleared from memory on drop.
pub(super) fn read_raw(path: &Path) -> Result<Option<zeroize::Zeroizing<Vec<u8>>>> {
    let Some(meta) = regular(path)? else {
        return Ok(None);
    };
    ensure!(
        meta.mode() & 0o077 == 0,
        "Sign-in file must be private to its owner"
    );
    Ok(Some(zeroize::Zeroizing::new(fs::read(path)?)))
}
pub(super) fn read(path: &Path) -> Result<Option<Value>> {
    if regular(path)?.is_none() {
        return Ok(None);
    }
    let raw = fs::read_to_string(path).context("Account data unavailable")?;
    crate::mcp::unique_json(&raw).map_err(|_| anyhow::anyhow!("Invalid account data"))?;
    let v: Value =
        serde_json::from_str(&raw).map_err(|_| anyhow::anyhow!("Invalid account data"))?;
    ensure!(v.is_object(), "Invalid account data");
    Ok(Some(v))
}
pub(super) fn write(path: &Path, data: &Value) -> Result<()> {
    let dir = path.parent().context("Missing parent")?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&mut tmp, data)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    fs::File::open(dir)?.sync_all()?;
    Ok(())
}
impl Storage {
    pub(super) fn new(home: &Path, tool: &str) -> Result<Self> {
        if tool == "agy" {
            return Ok(Self::Keyring(keyring::Keyring::new(home)));
        }
        let (key, folder, file) = match tool {
            "codex" => ("CODEX_HOME", ".codex", "auth.json"),
            "claude" => ("CLAUDE_CONFIG_DIR", ".claude", ".credentials.json"),
            _ => bail!("Unsupported harness"),
        };
        let base = home.join(folder);
        ensure!(
            std::env::var_os(key).is_none_or(|v| Path::new(&v) == base),
            "Custom configuration directory. Use native sign-in."
        );
        ensure!(
            base.canonicalize()? == base,
            "Linked configuration directory. Use native sign-in."
        );
        if tool == "codex" {
            let config = base.join("config.toml");
            if config.try_exists()? {
                let doc: toml::Value = toml::from_str(&fs::read_to_string(config)?)
                    .map_err(|_| anyhow::anyhow!("Unable to confirm Codex storage"))?;
                ensure!(
                    doc.get("cli_auth_credentials_store")
                        .is_none_or(|v| v.as_str() == Some("file")),
                    "Use native sign-in for this Codex storage mode"
                );
            }
        }
        Ok(Self::File {
            live: base.join(file),
            profile: (tool == "claude").then(|| home.join(".claude.json")),
        })
    }
    pub(super) fn stamp(&self, dir: &Path, slot: Option<&str>) -> Result<Option<String>> {
        match self {
            Self::Keyring(k) => k.stamp(slot),
            Self::File { live, profile } => {
                let path = slot.map(|s| dir.join(s)).unwrap_or_else(|| live.clone());
                let Some(m) = regular(&path)? else {
                    return Ok(None);
                };
                ensure!(
                    m.mode() & 0o077 == 0,
                    "Sign-in file must be private to its owner"
                );
                if profile.is_some() {
                    return claude::stamp(&path, slot.is_none());
                }
                let data = read(&path)?.context("Sign-in unavailable")?;
                ensure!(
                    data["tokens"].is_object()
                        && data["OPENAI_API_KEY"].is_null()
                        && data["auth_mode"].as_str().is_none_or(|m| m == "chatgpt"),
                    "Only file-based ChatGPT sign-ins are supported"
                );
                Ok(Some(format!("{}:{}", m.dev(), m.ino())))
            }
        }
    }
    pub(super) fn move_login(&self, dir: &Path, id: &str, park: bool, stamp: &str) -> Result<()> {
        let (from, to) = if park {
            (None, Some(id))
        } else {
            (Some(id), None)
        };
        let dest = self.stamp(dir, to)?;
        if let Self::File {
            live,
            profile: Some(_),
        } = self
        {
            ensure!(
                dest.as_deref().is_none_or(|s| s == stamp),
                "Claude sign-in changed"
            );
            return claude::transfer(live, &dir.join(id), park, stamp);
        }
        ensure!(
            self.stamp(dir, from)?.as_deref() == Some(stamp) && dest.is_none(),
            "Sign-in changed during switch. Close the harness and retry."
        );
        match self {
            Self::Keyring(k) => k.relabel(stamp, to),
            Self::File { live, .. } => {
                let saved = dir.join(id);
                let (a, b) = if park { (live, &saved) } else { (&saved, live) };
                renameat_with(CWD, a, CWD, b, RenameFlags::NOREPLACE)
                    .context("Cannot move this login. Storage must be on the same filesystem.")?;
                for path in [a, b] {
                    fs::File::open(path.parent().unwrap())?.sync_all()?;
                }
                Ok(())
            }
        }
    }
    pub(super) fn profile(&self) -> Result<Value> {
        if let Self::File {
            profile: Some(path),
            ..
        } = self
        {
            let v = read(path)?.context("Claude profile unavailable")?;
            return Ok(v["oauthAccount"].clone());
        }
        Ok(Value::Null)
    }
    pub(super) fn set_profile(&self, expected: &Value, next: &Value) -> Result<()> {
        let Self::File {
            profile: Some(path),
            ..
        } = self
        else {
            return Ok(());
        };
        let mut doc = read(path)?.context("Claude profile unavailable")?;
        if &doc["oauthAccount"] == next {
            return Ok(());
        }
        ensure!(
            &doc["oauthAccount"] == expected,
            "Claude profile changed concurrently"
        );
        let before = doc.clone();
        let map = doc.as_object_mut().unwrap();
        for key in [
            "oauthAccount",
            "cachedUsageUtilization",
            "modelAccessCache",
            "orgModelDefaultCache",
            "clientDataCache",
            "clientDataCacheSlots",
            "additionalModelOptionsCache",
        ] {
            map.remove(key);
        }
        if !next.is_null() {
            map.insert("oauthAccount".into(), next.clone());
        }
        ensure!(
            read(path)?.as_ref() == Some(&before),
            "Claude settings changed. Retry the switch."
        );
        write(path, &doc)
    }
}
