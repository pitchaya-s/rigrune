//! Shared entry point for the desktop, CLI and SSH worker.
pub(crate) mod accounts;
mod activity;
mod assignments;
mod checkout;
mod cleanup;
mod guide;
mod known;
mod limits;
mod preferences;
pub(crate) mod profiles;
mod projects;
mod request;
pub(crate) mod run;
pub(crate) mod sessions;
mod snapshot;
mod storage;
pub(crate) mod suggest;
pub(crate) mod sync;
mod usage;

use crate::{
    Catalog,
    deploy::{self, recovery},
    inventory, native,
    package::{self, directories, discovery},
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
    /// Whether this process answers more requests after this one.
    pub(crate) stays: bool,
    /// The version of the library that whoever asks has a copy of, as this
    /// process sent it. A small change is then answered with what changed.
    pub(crate) held: Option<u64>,
}

impl Library {
    pub(crate) fn local() -> Result<Self> {
        let home =
            PathBuf::from(std::env::var_os("HOME").context("HOME is unset")?).canonicalize()?;
        let data = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(".local/share"));
        Ok(Self::at(home, data.join("rigrune")))
    }

    pub(crate) fn at(home: PathBuf, root: PathBuf) -> Self {
        Self {
            home,
            root,
            stays: false,
            held: None,
        }
    }

    pub(crate) fn shared_server(
        &self,
        key: &str,
    ) -> Result<(String, crate::mcp::shared::Shared, PathBuf)> {
        let store = LockedLibrary::open(&self.root)?;
        let state = &store.state;
        ensure!(
            !state.journal.pending(),
            "Restore the interrupted operation before connecting"
        );
        let (id, setting) = state
            .sharing
            .iter()
            .find(|(_, s)| s.key == key)
            .context("Unknown or retired MCP deployment")?;
        let claims = |claim: &String| claim == id || setting.members.contains_key(claim);
        ensure!(
            setting.members.values().any(|m| m.standalone.is_some())
                || state
                    .assignments
                    .iter()
                    .any(|a| a.claims.values().flatten().any(claims))
                || run::uses(&self.root, claims),
            "This server isn't deployed"
        );
        // A home deployment can be launched from any directory. Use the
        // closest registered project so nested projects stay separate.
        let cwd = if setting.mode == crate::mcp::shared::Mode::Project {
            let current = std::env::current_dir()?.canonicalize()?;
            current
                .ancestors()
                .find(|p| state.catalog.projects.contains(*p))
                .unwrap_or(&current)
                .to_owned()
        } else {
            self.home.clone()
        };
        Ok((id.clone(), setting.clone(), cwd))
    }

    pub(crate) fn execute(&self, request: Request) -> Result<Value> {
        match request {
            Request::Sync(request) => return self.sync(request),
            Request::McpStatus => return crate::mcp::shared::instances(&self.root),
            Request::McpRestart { instance } => {
                return crate::mcp::shared::restart(&self.root, &instance);
            }
            Request::McpRead { text } => {
                return Ok(json!({"servers": crate::mcp::add::read(&text, &self.home)?}));
            }
            Request::Filter { mut package } => {
                let secrets = if self.hides_secrets()? {
                    package.take_out_secrets()
                } else {
                    vec![]
                };
                return Ok(json!({"package": package, "secrets": secrets}));
            }
            Request::Preferences => return self.preferences(None),
            Request::SetPreferences { changes } => return self.preferences(Some(changes)),
            Request::Usage { harnesses, days } => {
                let catalog = LockedLibrary::open(&self.root)?.state.catalog;
                let days = days.unwrap_or(31);
                return usage::report(&self.home, &catalog, harnesses.as_deref(), days);
            }
            Request::Activity { harnesses } => {
                // Reading logs can take seconds. Hold the lock for the scan only.
                let (inv, catalog) = {
                    let state = LockedLibrary::open(&self.root)?.state;
                    (inventory::scan_state(&self.home, &state), state.catalog)
                };
                return activity::report(
                    &self.home,
                    &catalog,
                    &inv,
                    harnesses.as_deref(),
                    std::time::SystemTime::now(),
                );
            }
            Request::Suggest { folders, level } => return self.suggest(folders, level),
            Request::Weigh { groups } => return self.weigh(&groups),
            Request::Commands { harnesses } => {
                let catalog = LockedLibrary::open(&self.root)?.state.catalog;
                return activity::commands::report(
                    &self.home,
                    &catalog,
                    harnesses.as_deref(),
                    std::time::SystemTime::now(),
                );
            }
            Request::Sessions(request) => return self.sessions(request),
            Request::Project(request) => return self.project(request),
            Request::Ask(request) => return self.ask(request),
            Request::Asking { folder } => return self.asking(&folder),
            Request::Models { harness } => return self.models(&harness),
            Request::Trial(request) => return self.trial(request),
            Request::Accounts { harnesses } => {
                return accounts::report(&self.root, &self.home, harnesses.as_deref());
            }
            Request::Resets { harnesses } => {
                let catalog = LockedLibrary::open(&self.root)?.state.catalog;
                return limits::report(&self.root, &self.home, &catalog, harnesses.as_deref());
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
            Request::Release { .. } => bail!("Check for RigRune updates on this computer"),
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
            } => return directories::search(&query, mcp, source.as_deref(), page),
            Request::Browse {
                repo,
                revision,
                plugin: Some(folder),
                ..
            } => return discovery::plugin(&repo, revision, &folder),
            Request::Browse {
                repo,
                revision,
                paths,
                name,
                file,
                source: None,
                ..
            } => return discovery::browse(&repo, revision, paths, name, file),
            Request::Browse {
                repo,
                revision,
                paths,
                source: Some(source),
                ..
            } => {
                self.imported(&source)?;
                let (revision, mut package) = discovery::revision(&repo, revision, paths)?;
                discovery::keep_names(&mut package, &source);
                return Ok(json!({
                    "revision":revision,
                    "differences":package::differences(&source, &package)?,
                }));
            }
            Request::Abilities {
                package: Some(package),
                ..
            } => {
                let found = package.abilities(|_| false)?;
                let groups = package::abilities::group(found, |file| (None, file.into()));
                return Ok(json!({ "can": groups }));
            }
            Request::Abilities {
                repo,
                revision,
                paths,
                name,
                source,
                ..
            } => {
                if let Some(source) = &source {
                    self.imported(source)?;
                }
                return discovery::abilities(&repo, revision, paths, name, source.as_deref());
            }
            Request::Install {
                version,
                group,
                source,
                repo,
                revision,
                paths,
                name,
            } => {
                let mut package = discovery::download(&repo, revision, paths, name)?;
                if let Some(source) = &source {
                    discovery::keep_names(&mut package, source);
                }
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
        self.hold(store)?.dispatch(request)
    }

    fn imported(&self, source: &std::path::Path) -> Result<()> {
        let store = LockedLibrary::open(&self.root)?;
        ensure!(store.state.imported.contains_key(source), "Unknown import");
        Ok(())
    }

    fn hold(&self, store: LockedLibrary) -> Result<Session<'_>> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs();
        Ok(Session {
            library: self,
            store,
            now,
        })
    }

    /// Reading what a project asks for can take a while, so the library is only
    /// locked for the comparison.
    fn project(&self, request: package::project::Request) -> Result<Value> {
        use package::project::{self, Request};
        match request {
            Request::Install {
                folder,
                group,
                review,
            } => {
                let wanted = project::fetch(&folder)?;
                let mut session = self.session()?;
                let inv = session.scan();
                let store = &mut session.store;
                let plan = project::plan(&self.home, &store.state, &inv, wanted, group)?;
                let Some(review) = review else {
                    return Ok(plan.shown);
                };
                ensure!(
                    review == plan.review && !plan.blocked,
                    "The project or the library changed. Review it again."
                );
                project::install(&self.root, plan, &mut store.state)?;
                persist(&store.path, &mut store.state)?;
                session.snapshot()
            }
            Request::Save {
                folder,
                group,
                harnesses,
                review,
            } => {
                let hide = self.hides_secrets()?;
                let mut session = self.session()?;
                let inv = session.scan();
                let state = &mut session.store.state;
                let wanted = (&*folder, &*group, &harnesses);
                let saved = project::save(&self.home, state, &inv, wanted, hide)?;
                let Some(review) = review else {
                    return Ok(saved.shown);
                };
                ensure!(review == saved.plan.review, "Stale review. Preview again.");
                saved.remember(state);
                let created = saved.created();
                let title = format!("Save {group} to {}", folder.display());
                let after = session.review_or_apply(saved.plan, Some(review), title)?;
                project::Saved::open(&created);
                Ok(after)
            }
        }
    }

    /// Lock the library for a request that does more than one thing.
    fn session(&self) -> Result<Session<'_>> {
        let store = LockedLibrary::open(&self.root)?;
        ensure!(
            !store.state.journal.pending(),
            "An interrupted operation needs review in History."
        );
        self.hold(store)
    }
}

/// One local request. The store holds the lock until the response is built.
struct Session<'a> {
    library: &'a Library,
    store: LockedLibrary,
    now: u64,
}

impl Drop for Session<'_> {
    fn drop(&mut self) {
        if self.library.stays {
            // Freeing a large library takes a while, and nobody has to wait.
            let state = std::mem::take(&mut self.store.state);
            std::thread::spawn(move || drop(state));
        }
    }
}

impl Session<'_> {
    fn scan(&self) -> inventory::Inventory {
        inventory::scan_state(&self.library.home, &self.store.state)
    }

    fn document(&self, id: &str) -> Result<PathBuf> {
        native::locate(&self.scan(), id, false)
    }

    fn resource_name(&self, id: &str) -> String {
        self.scan()
            .items
            .into_iter()
            .find(|item| item.id == id)
            .map_or_else(|| id.into(), |item| item.name)
    }

    fn review_or_apply(
        &mut self,
        mut plan: deploy::Plan,
        review: Option<String>,
        title: String,
    ) -> Result<Value> {
        plan.follow(&self.store.state.catalog)?;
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

    /// Keep a changed catalog, without anything that it no longer has.
    fn organize(&mut self, version: u64, catalog: Catalog) -> Result<()> {
        let state = &mut self.store.state;
        ensure!(
            version == state.version,
            "Library changed. Refresh before editing."
        );
        catalog.validate(&self.library.home, state)?;
        state.catalog = catalog;
        state.catalog.prune();
        state.profiles.prune(&state.catalog);
        let groups = &state.catalog.groups;
        state
            .setups
            .retain(|_, setup| groups.contains(&setup.group));
        Ok(())
    }

    fn dispatch(mut self, request: Request) -> Result<Value> {
        let root = &self.library.root;
        let state = &self.store.state;
        let shared = |id: &String| crate::mcp::shared::lookup(&state.sharing, id).is_some();
        // A shared server starts from its own config, whatever is in the
        // harness's file that it came from.
        let request = match request {
            Request::Inspect { id, .. } if shared(&id) => Request::McpConfig { id },
            Request::Edit {
                id,
                expected,
                text,
                review,
                ..
            } if shared(&id) => Request::McpEditConfig {
                id,
                expected,
                text,
                review,
            },
            Request::External { id } if shared(&id) => bail!(
                "This server is shared, and it stops when another program changes its config. Edit the config in RigRune instead"
            ),
            request => request,
        };
        let before = self.before(&request);
        match request {
            Request::McpStatus
            | Request::McpRestart { .. }
            | Request::McpRead { .. }
            | Request::Usage { .. }
            | Request::Activity { .. }
            | Request::Suggest { .. }
            | Request::Weigh { .. }
            | Request::Commands { .. }
            | Request::Sessions(_)
            | Request::Ask(_)
            | Request::Asking { .. }
            | Request::Models { .. }
            | Request::Trial(_)
            | Request::Project(_)
            | Request::Filter { .. }
            | Request::Preferences
            | Request::SetPreferences { .. }
            | Request::Accounts { .. }
            | Request::Resets { .. }
            | Request::AccountAction { .. }
            | Request::SignIn(_)
            | Request::Sync(_)
            | Request::Machine(_)
            | Request::Release { .. }
            | Request::Versions { .. }
            | Request::Upgrade { .. }
            | Request::Install { .. }
            | Request::Browse { .. }
            | Request::Abilities { .. }
            | Request::Search { .. } => {
                unreachable!()
            }
            Request::McpDoctor { id, project, test } => {
                let probe = crate::mcp::shared::Probe::prepare(
                    &self.scan(),
                    state,
                    &id,
                    &self.library.home,
                    project.as_deref(),
                );
                self.store.unlock();
                return match (probe, test) {
                    (Ok(probe), Some(token)) => probe.run(&token, self.library.hides_secrets()?),
                    (Ok(probe), None) => Ok(probe.report()),
                    (Err(error), None) => Ok(serde_json::json!({"reason":error.to_string()})),
                    (Err(error), Some(_)) => Err(error),
                };
            }
            Request::McpTry { servers, again } => {
                let home = &self.library.home;
                let trial = crate::mcp::shared::Trial::prepare(&self.scan(), state, home, servers);
                self.store.unlock();
                let mut failed = trial.run(self.library.hides_secrets()?);
                if !again {
                    failed = crate::mcp::shared::retry(failed);
                }
                return Ok(json!({"failed": failed}));
            }
            Request::McpList => return Ok(crate::mcp::shared::list(self.scan(), state)),
            Request::McpConsolidate {
                id,
                unlink,
                others,
                mode,
                idle,
                review,
            } => {
                ensure!(
                    !others.is_empty() || !unlink.is_empty(),
                    "Select at least one other entry"
                );
                let links = crate::mcp::shared::Links {
                    add: others,
                    remove: unlink,
                };
                let plan =
                    crate::mcp::shared::plan(state, self.scan(), &id, mode, idle, &links, None)?;
                let title = format!("Change what shares {}", self.resource_name(&id));
                return self.review_or_apply(plan, review, title);
            }
            Request::McpMode {
                id,
                mode,
                idle,
                review,
            } => {
                let plan = crate::mcp::shared::plan(
                    state,
                    self.scan(),
                    &id,
                    mode,
                    idle,
                    &Default::default(),
                    None,
                )?;
                let name = self.resource_name(&id);
                let title = match mode {
                    crate::mcp::shared::Mode::Dedicated => format!("Stop sharing {name}"),
                    crate::mcp::shared::Mode::Project => format!("Share {name} per project"),
                    crate::mcp::shared::Mode::Global => format!("Share {name} globally"),
                };
                return self.review_or_apply(plan, review, title);
            }
            Request::McpConfig { id } => {
                let s = crate::mcp::shared::lookup(&state.sharing, &id)
                    .context("Share this server to give it a shared config")?;
                let text = s.text.clone().unwrap_or_default();
                s.config()?;
                return Ok(serde_json::json!({
                    "path": crate::mcp::shared::config_path(root, s),
                    "revision": s.digest,
                    "text": text,
                    "editable": true,
                    "fields": [],
                }));
            }
            Request::McpEditConfig {
                id,
                expected,
                text,
                review,
            } => {
                let (id, s) = crate::mcp::shared::group(&state.sharing, &id)
                    .context("Share this server to give it a shared config")?;
                ensure!(
                    s.digest == expected,
                    "The shared config changed. Reopen it and compare before saving."
                );
                let plan = crate::mcp::shared::plan(
                    state,
                    self.scan(),
                    id,
                    s.mode,
                    s.idle,
                    &Default::default(),
                    Some(&text),
                )?;
                let title = format!("Edit shared config of {}", self.resource_name(id));
                return self.review_or_apply(plan, review, title);
            }
            Request::Permissions(request) => {
                use crate::permissions;
                let home = &self.library.home;
                let (changes, review) = match request {
                    permissions::Request::List { commands } => {
                        let mut found = permissions::list(home, &state.catalog);
                        if !commands.is_empty() {
                            found["decided"] =
                                permissions::decided(home, &state.catalog, &commands);
                        }
                        return Ok(found);
                    }
                    permissions::Request::Set { changes, review } => (changes, review),
                };
                let plan = permissions::plan(home, state, &changes)?;
                let title = permissions::title(&changes);
                return self.review_or_apply(plan, review, title);
            }
            Request::Config(request) => {
                use crate::config;
                let home = &self.library.home;
                let config::Request::Set {
                    changes,
                    harnesses,
                    all,
                    review,
                } = request
                else {
                    return Ok(config::list(root, home, &state.catalog));
                };
                let plan = config::plan(root, home, state, &changes, &harnesses, all)?;
                return self.review_or_apply(plan, review, config::title(&changes));
            }
            Request::Memory(request) => {
                use crate::memory;
                let home = &self.library.home;
                if let memory::Request::List = request {
                    return Ok(memory::list(home, state));
                }
                let (plan, title) = memory::plan(home, state, &request)?;
                return self.review_or_apply(plan, request.review().clone(), title);
            }
            Request::Scan => {
                // Earlier versions hid nothing, and a new clone has a new file.
                let state = &mut self.store.state;
                let before = state.hidden.clone();
                deploy::hidden::sync(state);
                if state.hidden != before {
                    storage::save(&self.store.path, state).ok();
                }
                return self.snapshot();
            }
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
                existing,
                review,
            } => return self.refresh(target, adopt, exclude, existing, review),
            Request::Switch {
                minutes,
                target,
                enable,
                review,
                adopt,
                exclude,
                existing,
            } => {
                let options = deploy::Options {
                    adopt,
                    exclude,
                    existing,
                };
                return self.switch(target, enable, &options, minutes, review);
            }

            Request::Cleanup {
                version,
                keep,
                group,
                review,
            } => return self.cleanup(version, &keep, &group, review),
            Request::DeleteResources {
                version,
                ids,
                review,
            } => {
                ensure!(
                    version == state.version,
                    "Refresh before deleting resources"
                );
                let plan = native::delete::plan(&self.scan(), state, &ids)?;
                let title = match (ids.first(), ids.len()) {
                    (Some(id), 1) => format!("Delete {}", self.resource_name(id)),
                    (_, n) => format!("Delete {n} resources"),
                };
                return self.review_or_apply(plan, review, title);
            }
            Request::External { id } => {
                return native::external(native::locate(&self.scan(), &id, true)?);
            }
            Request::Inspect {
                id, entry: true, ..
            } => {
                return native::inspect_entry(&self.scan(), &id, state);
            }
            Request::Inspect { id, private, .. } => {
                let shown = native::locate(&self.library.look(state), &id, private);
                let file = shown.or_else(|_| native::locate(&self.scan(), &id, private))?;
                return native::inspect(&file, state);
            }
            Request::Configure {
                id,
                expected,
                fields,
            } => return native::configure(&self.document(&id)?, state, &expected, fields),
            Request::Compat {
                harness,
                on,
                review,
                now,
            } => {
                let inv = self.scan();
                let mut plan = crate::compat::plan(&self.library.home, state, &inv, &harness, on)?;
                plan.follow(&state.catalog)?;
                let title = format!(
                    "{} {harness} deployment isolation",
                    if on { "Enable" } else { "Disable" }
                );
                let Some(review) = review.or(now.then(|| plan.review.clone())) else {
                    return Ok(serde_json::to_value(plan)?);
                };
                // Remember the choice, so deployments follow it.
                let off = &mut self.store.state.skill_sharing_off;
                if on {
                    off.remove(&harness);
                } else {
                    off.insert(harness);
                }
                if plan.operations.is_empty() {
                    storage::persist(&self.store.path, &mut self.store.state)?;
                    return self.snapshot();
                }
                return self.review_or_apply(plan, Some(review), title);
            }
            Request::Edit {
                id,
                expected,
                text,
                review,
                entry: true,
            } => {
                let inv = self.scan();
                let item = inv.find(&id);
                let title = format!("Edit {}", item.map_or(id.as_str(), |i| i.name.as_str()));
                let plan = native::edit_entry(&inv, &id, state, expected, text)?;
                return self.review_or_apply(plan, review, title);
            }
            Request::Edit {
                id,
                expected,
                text,
                review,
                ..
            } => {
                let file = self.document(&id)?;
                let title = format!("Edit {}", file.display());
                let plan = native::edit(file, state, expected, text)?;
                return self.review_or_apply(plan, review, title);
            }

            Request::Compare { left, right } => {
                let inv = self.scan();
                let find = |id: &str| {
                    inv.find(id)
                        .context("Resource unavailable. Rescan before comparing.")
                };
                let files = deploy::difference::resources(find(&left)?, find(&right)?)?;
                return Ok(json!({ "files": files }));
            }
            Request::Digests { version } => {
                ensure!(
                    version == state.version,
                    "Library changed. Rescan before comparing."
                );
                return Ok(package::digests(&self.scan(), &state.catalog));
            }
            Request::Differences { left, right, base } => {
                return Ok(json!({"rows": package::compare(&left, &right, &base)}));
            }
            Request::Replace {
                version,
                ids,
                package,
                review,
            } => {
                ensure!(
                    version == state.version,
                    "Library changed. Compare again before replacing."
                );
                let (plan, files) = package::replace(&self.scan(), state, &ids, &package)?;
                if review.is_none() {
                    return Ok(json!({"review": plan.review, "files": files}));
                }
                let name = ids.first().map(|id| self.resource_name(id));
                let title = format!("Replace {}", name.unwrap_or_default());
                return self.review_or_apply(plan, review, title);
            }
            Request::Pack { group } => {
                let inv = self.scan();
                let ids = state
                    .catalog
                    .resolve(&inv, &self.library.home)?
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
            Request::Create {
                version,
                kind,
                name,
                description,
                group,
            } => {
                ensure!(
                    state.version == version,
                    "Library changed. Refresh before creating."
                );
                let inv = self.scan();
                let draft = package::Draft {
                    kind,
                    name,
                    description,
                    group,
                };
                package::create(root, draft, &inv, &mut self.store.state)?;
            }
            Request::Teach => self.teach()?,
            Request::Profile(request) => self.profile(request)?,
            Request::McpAdd {
                version,
                group,
                servers,
                origin,
            } => {
                ensure!(
                    state.version == version,
                    "Library changed. Refresh before adding."
                );
                let (inv, home) = (self.scan(), &self.library.home);
                package::add_servers(
                    root,
                    home,
                    package::Added { servers, origin },
                    &group,
                    &inv,
                    &mut self.store.state,
                )?;
            }
            Request::CopyToLibrary { version, ids } => {
                ensure!(
                    state.version == version,
                    "Library changed. Refresh before copying."
                );
                let (inv, home) = (self.scan(), &self.library.home);
                package::copy(root, home, &ids, &inv, &mut self.store.state)?;
            }
            Request::Save { version, catalog } => self.organize(version, catalog)?,
            Request::Change { version, patch } => {
                let catalog = state.catalog.clone().changed(patch)?;
                self.organize(version, catalog)?;
            }
            Request::Rename { version, from, to } => {
                ensure!(
                    version == state.version,
                    "Library changed. Refresh before editing."
                );
                let state = &mut self.store.state;
                sync::rename(state, &from, &to)?;
                state.catalog.validate(&self.library.home, state)?;
            }
            Request::Move {
                version,
                names,
                folder,
            } => {
                ensure!(
                    version == state.version,
                    "Library changed. Refresh before editing."
                );
                let state = &mut self.store.state;
                if !folder.is_empty() {
                    state.catalog.add_group(&folder);
                }
                for from in names {
                    let name = from.rsplit('/').next().unwrap_or(&from);
                    let to = match &*folder {
                        "" => name.to_owned(),
                        folder => format!("{folder}/{name}"),
                    };
                    if to != from {
                        sync::rename(state, &from, &to)?;
                    }
                }
                state.catalog.validate(&self.library.home, state)?;
            }
        }
        let state = &mut self.store.state;
        if let Some(before) = before
            && before.catalog.finds_the_same(&state.catalog)
            && before.catalog.hides_the_same(&state.catalog)
        {
            // Nothing in a project changed that Git would have to ignore.
            state.version += 1;
            storage::save(&self.store.path, state)?;
            return self.changes(before);
        }
        persist(&self.store.path, state)?;
        self.snapshot()
    }
}
