//! Machine-local account selection. The current login stays in the harness's
//! default location. Only inactive sign-ins belong to the local index.
mod claude;
mod keyring;
mod storage;
mod vault;
use super::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    os::unix::fs::{DirBuilderExt, MetadataExt},
};
use storage::{Storage, read, read_raw, write};
use vault::{Vault, digest};

#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    name: String,
    plan: Option<String>,
    stamp: String,
    profile: Value,
    /// Digest of the sign-in while it is stored in the desktop keyring.
    /// None while it is in the private file beside the index.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sealed: Option<String>,
}
fn id(name: &str) -> String {
    format!("{:x}", Sha256::digest(name.trim().to_lowercase()))
}
#[derive(Clone, Serialize, Deserialize)]
struct Change {
    outgoing: Option<Entry>,
    incoming: Option<Entry>,
}
#[derive(Default, Serialize, Deserialize)]
struct Index {
    saved: Vec<Entry>,
    pending: Option<Change>,
}
impl Index {
    fn load(dir: &Path) -> Result<Self> {
        match read(&dir.join("index.json"))? {
            Some(data) => serde_json::from_value(data).context("Account index unavailable"),
            None => Ok(Self::default()),
        }
    }
    fn save(&self, dir: &Path) -> Result<()> {
        write(&dir.join("index.json"), &serde_json::to_value(self)?)
    }
    fn attach(&self, info: &mut Value) {
        info["savedAccounts"] = json!(
            self.saved
                .iter()
                .map(|a| json!({
                    "name": a.name,
                    "plan": a.plan,
                    "storage": if a.sealed.is_some() { "keyring" } else { "file" },
                }))
                .collect::<Vec<_>>()
        );
        if self.pending.is_some() {
            info["recoveryRequired"] = json!(true);
        }
    }
}
pub(super) fn supported(tool: &str) -> bool {
    match tool {
        "codex" => true,
        // On macOS these keep their sign-in in the Keychain, which RigRune
        // doesn't change.
        "claude" | "agy" => !crate::system::MACOS,
        _ => false,
    }
}
pub(super) fn check_supported(tool: &str) -> Result<()> {
    ensure!(
        supported(tool),
        if matches!(tool, "claude" | "agy") {
            "On macOS this harness stores its login in the Keychain, so RigRune can't save or switch it"
        } else {
            "RigRune can't save or switch this harness's sign-in"
        }
    );
    Ok(())
}
fn directory(root: &Path, tool: &str) -> Result<PathBuf> {
    check_supported(tool)?;
    let dir = root.join("sign-ins").join(tool);
    if dir.try_exists()? {
        let meta = dir.symlink_metadata()?;
        ensure!(
            meta.is_dir()
                && meta.uid() == rustix::process::getuid().as_raw()
                && meta.mode() & 0o077 == 0
                && dir.canonicalize()? == dir,
            "Account directory must be private and unlinked"
        );
    }
    Ok(dir)
}
pub(super) fn attach(root: &Path, home: &Path, tool: &str, info: &mut Value) -> Result<()> {
    let dir = directory(root, tool)?;
    let index = Index::load(&dir)?;
    index.attach(info);
    if info["connected"] == true && info["name"].is_string() && index.pending.is_none() {
        // Check layout only. Keyring access requires an explicit user action.
        let store = Storage::new(home, tool)?;
        info["canPark"] = json!(match store {
            Storage::Keyring(_) => crate::system::has("busctl"),
            _ => store.stamp(&dir, None)?.is_some(),
        });
    }
    Ok(())
}

struct Session {
    dir: PathBuf,
    tool: String,
    store: Storage,
    index: Index,
    lock: fs::File,
}
impl Drop for Session {
    /// Closing the file is not enough. A command started by another thread
    /// has a copy of it until it runs, which would keep the lock.
    fn drop(&mut self) {
        let _ = self.lock.unlock();
    }
}
impl Session {
    fn open(root: &Path, tool: &str, store: Storage) -> Result<Self> {
        let dir = directory(root, tool)?;
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)?;
        directory(root, tool)?;
        let lock = fs::File::open(&dir)?;
        lock.try_lock()
            .context("Another account switch is in progress")?;
        Ok(Self {
            index: Index::load(&dir)?,
            dir,
            tool: tool.into(),
            store,
            lock,
        })
    }
    // Antigravity sign-ins already live in the keyring, so only file-based
    // harnesses are sealed.
    fn sealable(&self) -> bool {
        matches!(self.store, Storage::File { .. })
    }
    /// Move every saved sign-in that is still in a private file into the
    /// keyring. Best effort: without an unlocked keyring the files stay.
    /// Each step is safe to repeat after an interruption, because a file is
    /// removed only once the index records an identical keyring copy.
    fn seal(&mut self) {
        if !self.sealable() || self.index.pending.is_some() {
            return;
        }
        let waiting = |s: &Self| {
            s.index
                .saved
                .iter()
                .any(|a| a.sealed.is_none() || s.dir.join(id(&a.name)).exists())
        };
        if !waiting(self) {
            return;
        }
        let Some(vault) = Vault::open() else { return };
        for i in 0..self.index.saved.len() {
            let _ = self.seal_one(&vault, i);
        }
    }
    fn seal_one(&mut self, vault: &Vault, i: usize) -> Result<()> {
        let entry = self.index.saved[i].clone();
        let slot = id(&entry.name);
        let path = self.dir.join(&slot);
        let Some(bytes) = read_raw(&path)? else {
            return Ok(());
        };
        let hash = digest(&bytes);
        if entry.sealed.is_none() {
            ensure!(
                self.store.stamp(&self.dir, Some(&slot))?.as_ref() == Some(&entry.stamp),
                "Saved sign-in changed"
            );
            let label = format!("{} · {}", self.tool, entry.name);
            vault.store(&self.tool, &slot, &label, &bytes)?;
            ensure!(
                vault.load(&self.tool, &slot)?.as_deref() == Some(&*bytes),
                "Keyring did not keep the saved sign-in"
            );
            self.index.saved[i].sealed = Some(hash.clone());
            self.index.save(&self.dir)?;
        }
        // Remove the file only when it matches the recorded keyring copy.
        if self.index.saved[i].sealed.as_ref() == Some(&hash) {
            fs::remove_file(&path)?;
            fs::File::open(&self.dir)?.sync_all()?;
        }
        Ok(())
    }
    /// Bring a saved sign-in back from the keyring into its private file so
    /// the switch below can move it into place.
    fn unseal(&mut self, name: &str) -> Result<()> {
        let Some(i) = self
            .index
            .saved
            .iter()
            .position(|a| id(&a.name) == id(name))
        else {
            return Ok(());
        };
        let Some(expected) = self.index.saved[i].sealed.clone() else {
            return Ok(());
        };
        let slot = id(name);
        let path = self.dir.join(&slot);
        let vault = Vault::open();
        match read_raw(&path)? {
            Some(bytes) => ensure!(digest(&bytes) == expected, "Saved sign-in changed"),
            None => {
                let vault = vault.as_ref().context(
                    "This saved sign-in is in your keyring. Unlock the keyring and retry.",
                )?;
                let secret = vault
                    .load(&self.tool, &slot)?
                    .context("Saved sign-in is missing from the keyring")?;
                ensure!(
                    digest(&secret) == expected,
                    "Saved sign-in in the keyring changed"
                );
                let mut file = tempfile::NamedTempFile::new_in(&self.dir)?;
                file.write_all(&secret)?;
                file.as_file().sync_all()?;
                file.persist_noclobber(&path)?;
                fs::File::open(&self.dir)?.sync_all()?;
            }
        }
        let stamp = self
            .store
            .stamp(&self.dir, Some(&slot))?
            .context("Saved sign-in unavailable")?;
        if matches!(
            self.store,
            Storage::File {
                profile: Some(_),
                ..
            }
        ) {
            // Claude stamps are content fingerprints and must not change.
            ensure!(stamp == self.index.saved[i].stamp, "Saved sign-in changed");
        }
        self.index.saved[i].stamp = stamp;
        self.index.saved[i].sealed = None;
        self.index.save(&self.dir)?;
        if let Some(vault) = vault {
            let _ = vault.delete(&self.tool, &slot);
        }
        Ok(())
    }
    // The index is still the pre-switch list until commit. Identify moves by
    // a file identity, account fingerprint or keyring path.
    fn recover(&mut self) -> Result<()> {
        let Some(change) = self.index.pending.clone() else {
            return Ok(());
        };
        let mut live = self.store.stamp(&self.dir, None)?;
        if let Some(next) = &change.incoming {
            if live.as_ref() == Some(&next.stamp) {
                self.store
                    .move_login(&self.dir, &id(&next.name), true, &next.stamp)?;
                live = None;
            }
            ensure!(
                self.store.stamp(&self.dir, Some(&id(&next.name)))?.as_ref() == Some(&next.stamp),
                "Saved account changed during recovery"
            );
        }
        if let Some(old) = &change.outgoing {
            if live.is_none()
                || (live.as_ref() == Some(&old.stamp)
                    && self.store.stamp(&self.dir, Some(&id(&old.name)))?.as_ref()
                        == Some(&old.stamp))
            {
                self.store
                    .move_login(&self.dir, &id(&old.name), false, &old.stamp)?;
            } else {
                ensure!(
                    live.as_ref() == Some(&old.stamp),
                    "Default account changed. Recovery stopped to preserve it."
                );
            }
        } else {
            ensure!(live.is_none(), "Another login appeared. Recovery stopped.");
        }
        self.store
            .set_profile(profile(&change.incoming), profile(&change.outgoing))?;
        self.index.pending = None;
        self.index.save(&self.dir)
    }
    fn change(
        &mut self,
        target: Option<&str>,
        identity: impl FnMut() -> Result<Value>,
    ) -> Result<()> {
        self.apply_change(target, identity, true)
    }
    fn apply_change(
        &mut self,
        target: Option<&str>,
        mut identity: impl FnMut() -> Result<Value>,
        allow_outgoing: bool,
    ) -> Result<()> {
        ensure!(
            self.index.pending.is_none(),
            "Recover the interrupted switch first"
        );
        let stamp = self.store.stamp(&self.dir, None)?;
        ensure!(
            allow_outgoing || stamp.is_none(),
            "Another login appeared during cancellation"
        );
        let incoming = target
            .map(|name| {
                self.index
                    .saved
                    .iter()
                    .find(|a| id(&a.name) == id(name))
                    .cloned()
                    .context("Saved account unavailable. Refresh accounts.")
            })
            .transpose()?;
        let outgoing = if let Some(stamp) = stamp {
            let live = identity()?;
            let name = live["name"]
                .as_str()
                .filter(|n| !n.trim().is_empty())
                .context("Unable to identify the current sign-in")?;
            ensure!(
                live["connected"] == true,
                "Cannot confirm the current account"
            );
            ensure!(
                !self.index.saved.iter().any(|s| id(&s.name) == id(name)),
                "A login for this identity is already saved. Resolve the duplicate before switching."
            );
            let profile = self.store.profile()?;
            if matches!(
                self.store,
                Storage::File {
                    profile: Some(_),
                    ..
                }
            ) {
                ensure!(
                    profile["emailAddress"]
                        .as_str()
                        .is_some_and(|s| s.eq_ignore_ascii_case(name)),
                    "Cannot confirm the active Claude profile"
                );
            }
            Some(Entry {
                name: name.into(),
                plan: live["plan"].as_str().map(str::to_owned),
                profile,
                stamp,
                sealed: None,
            })
        } else {
            ensure!(
                incoming.is_some(),
                "There is no current login to save. Refresh accounts."
            );
            ensure!(
                self.store.profile()?.is_null(),
                "An unverified Claude profile is present"
            );
            None
        };
        if let Some(next) = &incoming {
            ensure!(
                self.store.stamp(&self.dir, Some(&id(&next.name)))?.as_ref() == Some(&next.stamp),
                "Saved login changed or unavailable"
            );
        }
        self.index.pending = Some(Change {
            outgoing: outgoing.clone(),
            incoming: incoming.clone(),
        });
        self.index.save(&self.dir)?;
        let result = (|| -> Result<()> {
            if let Some(old) = &outgoing {
                self.store
                    .move_login(&self.dir, &id(&old.name), true, &old.stamp)?;
            }
            if let Some(next) = &incoming {
                self.store
                    .move_login(&self.dir, &id(&next.name), false, &next.stamp)?;
            }
            self.store
                .set_profile(profile(&outgoing), profile(&incoming))?;
            if let Some(next) = &incoming {
                let live = identity()?;
                ensure!(
                    live["connected"] == true
                        && live["name"]
                            .as_str()
                            .is_some_and(|s| s.eq_ignore_ascii_case(&next.name)),
                    "The harness did not confirm the selected account"
                );
            }
            let mut saved = self.index.saved.clone();
            if let Some(next) = &incoming {
                saved.retain(|a| a.stamp != next.stamp);
            }
            saved.extend(outgoing);
            let committed = Index {
                saved,
                pending: None,
            };
            committed.save(&self.dir)?;
            self.index = committed;
            Ok(())
        })();
        if let Err(err) = result {
            self.recover()
                .context("Switch interrupted. Close the harness, refresh and choose Recover.")?;
            return Err(err);
        }
        Ok(())
    }
}
fn profile(entry: &Option<Entry>) -> &Value {
    entry.as_ref().map(|a| &a.profile).unwrap_or(&Value::Null)
}

pub(super) fn perform(
    root: &Path,
    home: &Path,
    tool: &str,
    bin: &Path,
    op: &str,
    email: Option<&str>,
) -> Result<Value> {
    check_supported(tool)?;
    let mut session = Session::open(root, tool, Storage::new(home, tool)?)?;
    let result = run(&mut session, home, tool, bin, op, email);
    session.seal();
    result
}
fn run(
    session: &mut Session,
    home: &Path,
    tool: &str,
    bin: &Path,
    op: &str,
    email: Option<&str>,
) -> Result<Value> {
    let identity = || status(bin, home, tool, false);
    match op {
        "recover" => session.recover()?,
        "activate" => {
            let name = email.context("Choose a saved account")?;
            session.unseal(name)?;
            session.change(Some(name), identity)?
        }
        "park-login" => {
            let terminal = launcher::Launcher::detect()?;
            let before = identity()?;
            let current = before["name"].as_str().context("No current account")?;
            ensure!(
                email == Some(current),
                "Account changed. Refresh before signing in."
            );
            session.change(None, || {
                let now = identity()?;
                ensure!(now["name"] == before["name"], "Sign-in changed");
                Ok(now)
            })?;
            if let Err(err) = terminal.launch(
                bin,
                home,
                arguments(tool, "login").context("Sign-in unavailable")?,
            ) {
                session.change(Some(current), identity)?;
                return Err(err);
            }
        }
        _ => bail!("Unsupported operation"),
    }
    Ok(json!({}))
}
pub(super) fn check_ready(root: &Path, tool: &str) -> Result<()> {
    ensure!(
        Index::load(&directory(root, tool)?)?.pending.is_none(),
        "Recover the interrupted switch first"
    );
    Ok(())
}

// Hold the same lock as saved-account activation for the lifetime of a login.
// On cancellation only restore into an empty slot, never over a new sign-in.
pub(super) fn during_login(
    root: &Path,
    home: &Path,
    tool: &str,
    bin: &Path,
    name: &str,
    run: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let mut session = Session::open(root, tool, Storage::new(home, tool)?)?;
    ensure!(
        session.index.pending.is_none(),
        "Recover the interrupted switch first"
    );

    session.change(None, || {
        let info = status(bin, home, tool, false)?;
        ensure!(
            info["name"] == name,
            "Account changed. Refresh before signing in."
        );
        Ok(info)
    })?;
    let result = run();
    if result.is_err() && session.store.stamp(&session.dir, None)?.is_none() {
        session.apply_change(Some(name), || status(bin,home,tool,false),false)
            .context("Unable to restore the previous sign-in. Refresh accounts and select the saved sign-in.")?;
    }
    session.seal();
    result
}

#[cfg(test)]
mod tests;
