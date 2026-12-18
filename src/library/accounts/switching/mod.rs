//! Machine-local account selection. The current login stays in the harness's
//! default location. Only inactive sign-ins belong to the local index.
mod claude;
mod keyring;
mod storage;
use super::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    os::unix::fs::{DirBuilderExt, MetadataExt},
};
use storage::{Storage, read, write};

#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    name: String,
    plan: Option<String>,
    stamp: String,
    profile: Value,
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
                .map(|a| json!({"name":a.name,"plan":a.plan}))
                .collect::<Vec<_>>()
        );
        if self.pending.is_some() {
            info["recoveryRequired"] = json!(true);
        }
    }
}
pub(super) fn supported(tool: &str) -> bool {
    matches!(tool, "codex" | "claude" | "agy")
}
fn directory(root: &Path, tool: &str) -> Result<PathBuf> {
    ensure!(supported(tool), "Unsupported harness");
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
            Storage::Keyring(_) => Path::new("/usr/bin/busctl").is_file(),
            _ => store.stamp(&dir, None)?.is_some(),
        });
    }
    Ok(())
}

struct Session {
    dir: PathBuf,
    store: Storage,
    index: Index,
    _lock: fs::File,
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
            store,
            _lock: lock,
        })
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
    let mut session = Session::open(root, tool, Storage::new(home, tool)?)?;
    let identity = || status(bin, home, tool, false);
    match op {
        "recover" => session.recover()?,
        "activate" => session.change(Some(email.context("Choose a saved account")?), identity)?,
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
    result
}

#[cfg(test)]
mod tests;
