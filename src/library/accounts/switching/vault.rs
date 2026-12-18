//! At-rest storage for inactive Codex and Claude Code sign-ins.
//!
//! Like `gh auth` and Codex's `auto` credential store, saved sign-ins go to the
//! desktop keyring (the freedesktop Secret Service, such as GNOME Keyring or
//! KWallet), which encrypts them with the login password. Secrets travel over
//! an encrypted Secret Service session and never appear on a command line.
//!
//! When no unlocked keyring is reachable, as on most SSH servers, the saved
//! sign-in stays in a private file beside the account index instead. RigRune
//! never shows an unlock prompt: a locked keyring counts as unavailable.
use super::*;
use dbus_secret_service::{EncryptionType, SecretService};
use std::{collections::HashMap, time::Duration};
use zeroize::Zeroizing;

const APPLICATION: &str = "rigrune";
#[cfg(not(test))]
const KIND: &str = "saved-sign-in";
#[cfg(test)]
const KIND: &str = "rigrune-test-only";

pub(super) fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub(super) enum Vault {
    Keyring(SecretService),
    #[cfg(test)]
    Memory,
}

#[cfg(test)]
pub(super) static MEMORY: std::sync::Mutex<Option<HashMap<String, Vec<u8>>>> =
    std::sync::Mutex::new(None);

fn attributes<'a>(tool: &'a str, slot: &'a str) -> HashMap<&'a str, &'a str> {
    HashMap::from([
        ("application", APPLICATION),
        ("rigrune-kind", KIND),
        ("rigrune-harness", tool),
        ("rigrune-slot", slot),
    ])
}

fn fail(e: dbus_secret_service::Error) -> anyhow::Error {
    anyhow::anyhow!("Keyring error: {e}")
}

impl Vault {
    /// Connect to an unlocked desktop keyring, or return None.
    pub(super) fn open() -> Option<Self> {
        #[cfg(test)]
        {
            return MEMORY.lock().unwrap().is_some().then_some(Self::Memory);
        }
        #[cfg(not(test))]
        {
            if std::env::var_os("RIGRUNE_KEYRING").is_some_and(|v| v == "0") {
                return None;
            }
            // Without an explicit bus, libdbus may try to autolaunch one.
            let runtime = std::env::var_os("XDG_RUNTIME_DIR")
                .map(PathBuf::from)
                .filter(|dir| dir.join("bus").exists());
            if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none() && runtime.is_none() {
                return None;
            }
            let connect =
                |kind| SecretService::connect_with_connection_timeout(kind, Duration::from_secs(3));
            let service = connect(EncryptionType::Dh)
                .or_else(|_| connect(EncryptionType::Plain))
                .ok()?;
            let unlocked = service
                .get_default_collection()
                .and_then(|c| c.is_locked())
                .is_ok_and(|locked| !locked);
            unlocked.then_some(Self::Keyring(service))
        }
    }

    pub(super) fn store(&self, tool: &str, slot: &str, label: &str, secret: &[u8]) -> Result<()> {
        match self {
            Self::Keyring(service) => {
                let collection = service.get_default_collection().map_err(fail)?;
                collection
                    .create_item(
                        &format!("RigRune saved sign-in · {label}"),
                        attributes(tool, slot),
                        secret,
                        true,
                        "application/json",
                    )
                    .map_err(fail)?;
            }
            #[cfg(test)]
            Self::Memory => {
                MEMORY
                    .lock()
                    .unwrap()
                    .as_mut()
                    .unwrap()
                    .insert(format!("{tool}/{slot}"), secret.to_vec());
            }
        }
        Ok(())
    }

    pub(super) fn load(&self, tool: &str, slot: &str) -> Result<Option<Zeroizing<Vec<u8>>>> {
        match self {
            Self::Keyring(service) => {
                let found = service.search_items(attributes(tool, slot)).map_err(fail)?;
                ensure!(
                    found.locked.is_empty(),
                    "Unlock your keyring to use this saved sign-in"
                );
                ensure!(
                    found.unlocked.len() <= 1,
                    "Duplicate saved sign-ins in the keyring"
                );
                found
                    .unlocked
                    .first()
                    .map(|item| item.get_secret().map(Zeroizing::new).map_err(fail))
                    .transpose()
            }
            #[cfg(test)]
            Self::Memory => Ok(MEMORY
                .lock()
                .unwrap()
                .as_ref()
                .unwrap()
                .get(&format!("{tool}/{slot}"))
                .cloned()
                .map(Zeroizing::new)),
        }
    }

    pub(super) fn delete(&self, tool: &str, slot: &str) -> Result<()> {
        match self {
            Self::Keyring(service) => {
                let found = service.search_items(attributes(tool, slot)).map_err(fail)?;
                for item in found.unlocked.iter().chain(&found.locked) {
                    item.delete().map_err(fail)?;
                }
            }
            #[cfg(test)]
            Self::Memory => {
                MEMORY
                    .lock()
                    .unwrap()
                    .as_mut()
                    .unwrap()
                    .remove(&format!("{tool}/{slot}"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
pub(super) mod live {
    //! Exercise a real Secret Service when one is reachable. Items use the
    //! test-only kind attribute and are removed before the test returns.
    use super::*;

    #[test]
    #[ignore = "uses the desktop keyring; run with --ignored"]
    fn round_trip_through_the_desktop_keyring() -> Result<()> {
        let Ok(service) = SecretService::connect_with_connection_timeout(
            EncryptionType::Dh,
            Duration::from_secs(3),
        ) else {
            ensure!(
                std::env::var_os("RIGRUNE_REQUIRE_KEYRING").is_none(),
                "No Secret Service"
            );
            return Ok(());
        };
        let vault = Vault::Keyring(service);
        let slot = digest(b"rigrune live keyring test");
        let secret = br#"{"tokens":{"fixture":true}}"#;
        vault.store("codex", &slot, "test", secret)?;
        let loaded = vault.load("codex", &slot)?;
        vault.delete("codex", &slot)?;
        assert_eq!(loaded.as_deref().map(Vec::as_slice), Some(&secret[..]));
        assert!(vault.load("codex", &slot)?.is_none());
        Ok(())
    }
}
