//! At-rest storage for inactive Codex and Claude Code sign-ins.
//!
//! Like `gh auth` and Codex's `auto` credential store, saved sign-ins go to the
//! desktop keyring (the freedesktop Secret Service, such as GNOME Keyring or
//! KWallet), which encrypts them with the login password. Secrets travel over
//! an encrypted Secret Service session and never appear on a command line.
//!
//! When no unlocked keyring is reachable, as on most SSH servers and on macOS,
//! the saved sign-in stays in a private file beside the account index instead.
//! RigRune never shows an unlock prompt: a locked keyring counts as unavailable.
use super::*;
use zeroize::Zeroizing;

#[cfg(target_os = "linux")]
mod secret_service;
#[cfg(target_os = "linux")]
use secret_service::Service;
#[cfg(not(target_os = "linux"))]
mod unavailable;
#[cfg(not(target_os = "linux"))]
use unavailable::Service;

pub(super) fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub(super) enum Vault {
    #[cfg_attr(test, allow(dead_code))]
    Keyring(Service),
    #[cfg(test)]
    Memory,
}

#[cfg(test)]
pub(super) static MEMORY: std::sync::Mutex<Option<std::collections::HashMap<String, Vec<u8>>>> =
    std::sync::Mutex::new(None);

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
            Service::open().map(Self::Keyring)
        }
    }

    pub(super) fn store(&self, tool: &str, slot: &str, label: &str, secret: &[u8]) -> Result<()> {
        match self {
            Self::Keyring(service) => service.store(tool, slot, label, secret)?,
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
            Self::Keyring(service) => service.load(tool, slot),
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
            Self::Keyring(service) => service.delete(tool, slot)?,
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
