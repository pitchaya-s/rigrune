//! What a process that answers many requests keeps between them: the resources
//! that it found last. Finding them again takes most of the time of a small
//! change, and a change to the catalog doesn't need it.
use super::{Library, Request, Session, storage::State};
use crate::{
    Catalog,
    catalog::Memberships,
    inventory::{self, Inventory},
};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

struct Known {
    root: PathBuf,
    /// The version of the library that this belongs to.
    version: u64,
    found: Found,
}

/// The resources of a library, and which collections each is in.
#[derive(Clone)]
pub(super) struct Found {
    pub inventory: Arc<Inventory>,
    pub memberships: Arc<Memberships>,
}

static KNOWN: Mutex<Option<Known>> = Mutex::new(None);

/// The library before a change to its catalog.
pub(super) struct Before {
    pub catalog: Catalog,
    pub found: Found,
    /// Whether collections get other names, also outside the catalog.
    pub renames: bool,
}

impl Library {
    fn known(&self, version: u64) -> Option<Found> {
        let known = KNOWN.lock().ok()?;
        let known = known.as_ref().filter(|_| self.stays)?;
        (known.root == self.root && known.version == version).then(|| known.found.clone())
    }

    /// The resources that the window shows, or else what is there now. Only
    /// for answers that change nothing.
    pub(super) fn look(&self, state: &State) -> Arc<Inventory> {
        match self.known(state.version) {
            Some(found) => found.inventory,
            None => Arc::new(inventory::scan_state(&self.home, state)),
        }
    }
}

impl Request {
    fn renames(&self) -> bool {
        matches!(self, Self::Rename { .. } | Self::Move { .. })
    }

    /// Whether this only changes the catalog.
    pub(crate) fn small(&self) -> bool {
        self.renames() || matches!(self, Self::Save { .. } | Self::Change { .. })
    }
}

impl Session<'_> {
    pub(super) fn remember(&self, found: Found) {
        if self.library.stays
            && let Ok(mut known) = KNOWN.lock()
        {
            *known = Some(Known {
                root: self.library.root.clone(),
                version: self.store.state.version,
                found,
            });
        }
    }

    /// What to compare with after this request, when it only changes the
    /// catalog of a library that whoever sent it has.
    pub(super) fn before(&self, request: &Request) -> Option<Before> {
        let state = &self.store.state;
        if !request.small() || self.library.held != Some(state.version) {
            return None;
        }
        Some(Before {
            found: self.library.known(state.version)?,
            catalog: state.catalog.clone(),
            renames: request.renames(),
        })
    }
}
