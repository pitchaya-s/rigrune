//! Shared entry point for the desktop, CLI and SSH worker.
pub(crate) mod accounts;
mod assignments;
mod preferences;
mod request;
mod snapshot;
mod storage;
mod usage;

use crate::{
    deploy::{self, recovery},
    inventory, native,
    package::{self, discovery},
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::path::PathBuf;
use storage::LockedLibrary;

pub(crate) use request::{MachineSetup, Request};
pub(crate) use storage::{State, persist};

pub(crate) struct Library {
    pub(crate) home: PathBuf,
    pub(crate) root: PathBuf,
}

impl Library {
    pub(crate) fn local() -> Result<Self> {
        let home =
            PathBuf::from(std::env::var_os("HOME").context("HOME is unset")?).canonicalize()?;
        let data = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(".local/share"));
        Ok(Self {
            home,
            root: data.join("rigrune"),
        })
    }

    pub(crate) fn execute(&self, request: Request) -> Result<Value> {
        match request {
            Request::Preferences => return self.preferences(None),
            Request::SetPreferences { changes } => return self.preferences(Some(changes)),
            Request::Usage { harnesses, days } => {
                return usage::report(&self.home, harnesses.as_deref(), days.unwrap_or(31));
            }
            Request::Accounts { harnesses } => {
                return accounts::report(&self.root, &self.home, harnesses.as_deref());
            }
            Request::Versions { harnesses, check } => {
                return Ok(accounts::versions::report(&self.home, &harnesses, check));
            }
            Request::Upgrade {
                tool,
                installed,
                latest,
            } => return accounts::versions::upgrade(&self.home, &tool, &installed, &latest),
            Request::SignIn(request) => return accounts::signin::request(request),
            Request::Machine(_) => bail!("Add and remove machines from this computer"),
            Request::AccountAction {
                provider,
                operation,
                email,
                service,
            } => {
                return accounts::manage(
                    &self.root,
                    &self.home,
                    &provider,
                    &operation,
                    email.as_deref(),
                    service.as_deref(),
                );
            }
            Request::Search {
                query,
                mcp,
                source,
                page,
            } => return discovery::search(&query, mcp, source.as_deref(), page),
            Request::Browse {
                repo,
                revision,
                paths,
                name,
                file,
            } => return discovery::browse(&repo, revision, paths, name, file),
            Request::Install {
                version,
                group,
                source,
                repo,
                revision,
                paths,
                name,
            } => {
                let package = discovery::download(&repo, revision, paths, name)?;
                return self.execute(match source {
                    Some(source) => Request::Update {
                        version,
                        source,
                        package,
                    },
                    None => Request::Import {
                        version,
                        group,
                        package,
                    },
                });
            }
            _ => (),
        }
        // Network lookups above never need the local library lock.
        let store = LockedLibrary::open(&self.root)?;
        if store.state.journal.pending() {
            ensure!(
                matches!(
                    request,
                    Request::Scan | Request::Restore { .. } | Request::Outcome { .. }
                ),
                "An interrupted operation needs review in History."
            );
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs();
        Session {
            library: self,
            store,
            now,
        }
        .dispatch(request)
    }
}

/// One local request. The store holds the lock until the response is built.
struct Session<'a> {
    library: &'a Library,
    store: LockedLibrary,
    now: u64,
}

impl Session<'_> {
    fn scan(&self) -> inventory::Inventory {
        inventory::scan_state(&self.library.home, &self.store.state)
    }

    fn document(&self, id: &str) -> Result<PathBuf> {
        native::locate(&self.scan(), id)
    }

    fn review_or_apply(
        &mut self,
        plan: deploy::Plan,
        review: Option<String>,
        title: String,
    ) -> Result<Value> {
        let Some(review) = review else {
            return Ok(serde_json::to_value(plan)?);
        };
        recovery::apply(
            &self.store.path,
            &mut self.store.state,
            plan,
            &review,
            title,
        )?;
        self.snapshot()
    }

    fn dispatch(mut self, request: Request) -> Result<Value> {
        let root = &self.library.root;
        let state = &self.store.state;
        match request {
            Request::Usage { .. }
            | Request::Preferences
            | Request::SetPreferences { .. }
            | Request::Accounts { .. }
            | Request::AccountAction { .. }
            | Request::SignIn(_)
            | Request::Machine(_)
            | Request::Versions { .. }
            | Request::Upgrade { .. }
            | Request::Install { .. }
            | Request::Browse { .. }
            | Request::Search { .. } => {
                unreachable!()
            }
            Request::Scan => return self.snapshot(),
            Request::Outcome { id } => return Ok(state.journal.outcome(&id)),
            Request::Restore { id } => {
                recovery::restore(&self.store.path, &mut self.store.state, &id)?;
                return self.snapshot();
            }
            Request::Expire => return self.expire(),
            Request::Batch {
                version,
                rows,
                review,
            } => return self.batch(version, &rows, review),
            Request::Refresh {
                target,
                adopt,
                exclude,
                review,
            } => return self.refresh(target, adopt, exclude, review),
            Request::Switch {
                minutes,
                target,
                enable,
                review,
                adopt,
                exclude,
            } => return self.switch(target, enable, adopt, &exclude, minutes, review),

            Request::External { id } => return native::external(self.document(&id)?),
            Request::Inspect { id } => return native::inspect(&self.document(&id)?, state),
            Request::Configure {
                id,
                expected,
                fields,
            } => return native::configure(&self.document(&id)?, state, &expected, fields),
            Request::Edit {
                id,
                expected,
                text,
                review,
            } => {
                let file = self.document(&id)?;
                let title = format!("Edit {}", file.display());
                let plan = native::edit(file, state, expected, text)?;
                return self.review_or_apply(plan, review, title);
            }

            Request::Digests { version } => {
                ensure!(
                    version == state.version,
                    "Library changed. Rescan before comparing."
                );
                return Ok(json!({"digests": package::digests(&self.scan(), &state.catalog)}));
            }
            Request::Pack { group } => {
                let inv = self.scan();
                let ids = state
                    .catalog
                    .resolve(&inv)?
                    .remove(&group)
                    .context("Unknown collection")?
                    .into_keys()
                    .collect();
                return Ok(serde_json::to_value(package::Package::export(
                    &ids,
                    &inv,
                    &state.catalog,
                )?)?);
            }
            Request::Export { ids } => {
                let pack = package::Package::export(&ids, &self.scan(), &state.catalog)?;
                return Ok(json!({"package":pack}));
            }

            // Only catalog mutations reach the shared persist below. Reviewed
            // filesystem operations persist through the recovery journal.
            Request::Merge {
                group,
                package,
                review,
            } => {
                let inv = self.scan();
                if let Some(plan) =
                    package::merge(root, &mut self.store.state, &inv, group, package, review)?
                {
                    return Ok(plan);
                }
            }
            Request::Update {
                source,
                package,
                version,
            } => {
                ensure!(version == state.version, "Refresh before updating");
                package::update(root, &source, package, &mut self.store.state)?;
            }
            Request::Import {
                package,
                group,
                version,
            } => {
                ensure!(
                    state.version == version,
                    "Refresh the catalog before importing"
                );
                package::record(root, &package, &group, &mut self.store.state)?;
            }
            Request::Save { version, catalog } => {
                ensure!(
                    version == state.version,
                    "Library changed. Refresh before editing."
                );
                catalog.validate(&self.library.home, state)?;
                self.store.state.catalog = catalog;
            }
        }
        persist(&self.store.path, &mut self.store.state)?;
        self.snapshot()
    }
}
