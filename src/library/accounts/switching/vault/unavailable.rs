//! Systems whose keyring RigRune doesn't use, so saved sign-ins stay in
//! private files.
use super::*;

pub(in crate::library::accounts::switching) struct Service(std::convert::Infallible);

impl Service {
    #[cfg_attr(test, allow(dead_code))]
    pub(super) fn open() -> Option<Self> {
        None
    }
    pub(super) fn store(&self, _: &str, _: &str, _: &str, _: &[u8]) -> Result<()> {
        match self.0 {}
    }
    pub(super) fn load(&self, _: &str, _: &str) -> Result<Option<Zeroizing<Vec<u8>>>> {
        match self.0 {}
    }
    pub(super) fn delete(&self, _: &str, _: &str) -> Result<()> {
        match self.0 {}
    }
}
