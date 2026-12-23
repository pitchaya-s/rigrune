//! The freedesktop Secret Service, such as GNOME Keyring or KWallet.
use super::*;
use dbus_secret_service::{EncryptionType, SecretService};
use std::{collections::HashMap, time::Duration};

const APPLICATION: &str = "rigrune";
#[cfg(not(test))]
const KIND: &str = "saved-sign-in";
#[cfg(test)]
const KIND: &str = "rigrune-test-only";

pub(in crate::library::accounts::switching) struct Service(SecretService);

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

fn connect(kind: EncryptionType) -> Result<SecretService, dbus_secret_service::Error> {
    SecretService::connect_with_connection_timeout(kind, Duration::from_secs(3))
}

impl Service {
    #[cfg_attr(test, allow(dead_code))]
    pub(super) fn open() -> Option<Self> {
        // Without an explicit bus, libdbus may try to autolaunch one.
        let runtime = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|dir| dir.join("bus").exists());
        if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none() && runtime.is_none() {
            return None;
        }
        let service = connect(EncryptionType::Dh)
            .or_else(|_| connect(EncryptionType::Plain))
            .ok()?;
        let unlocked = service
            .get_default_collection()
            .and_then(|c| c.is_locked())
            .is_ok_and(|locked| !locked);
        unlocked.then_some(Self(service))
    }

    pub(super) fn store(&self, tool: &str, slot: &str, label: &str, secret: &[u8]) -> Result<()> {
        let collection = self.0.get_default_collection().map_err(fail)?;
        collection
            .create_item(
                &format!("RigRune saved sign-in · {label}"),
                attributes(tool, slot),
                secret,
                true,
                "application/json",
            )
            .map_err(fail)?;
        Ok(())
    }

    pub(super) fn load(&self, tool: &str, slot: &str) -> Result<Option<Zeroizing<Vec<u8>>>> {
        let found = self.0.search_items(attributes(tool, slot)).map_err(fail)?;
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

    pub(super) fn delete(&self, tool: &str, slot: &str) -> Result<()> {
        let found = self.0.search_items(attributes(tool, slot)).map_err(fail)?;
        for item in found.unlocked.iter().chain(&found.locked) {
            item.delete().map_err(fail)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod live {
    //! Exercise a real Secret Service when one is reachable. Items use the
    //! test-only kind attribute and are removed before the test returns.
    use super::*;

    #[test]
    #[ignore = "uses the desktop keyring; run with --ignored"]
    fn round_trip_through_the_desktop_keyring() -> Result<()> {
        let Ok(service) = connect(EncryptionType::Dh) else {
            ensure!(
                std::env::var_os("RIGRUNE_REQUIRE_KEYRING").is_none(),
                "No Secret Service"
            );
            return Ok(());
        };
        let vault = Service(service);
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
