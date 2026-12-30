//! Single-target deployment planning. Build desired claims before comparing
//! them to the previous assignment and the receipts on disk.
pub(crate) mod batch;
mod claims;
pub(crate) mod coverage;
pub(crate) mod difference;
mod existing;
pub(crate) mod files;
pub(crate) mod hidden;
pub(crate) mod outdated;
mod reconcile;
pub(crate) mod recovery;
pub(crate) mod replaced;

use crate::{
    State,
    inventory::{Inventory, harnesses, links},
};
use anyhow::{Context, Result, ensure};
pub use existing::{Choices, Conflict, Existing, content_key};
pub use files::{copy_digest, directory, matches_receipt};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

pub fn hash(data: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(data.as_ref()))
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Target {
    pub group: String,
    pub harness: String,
    pub project: Option<PathBuf>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Assignment {
    #[serde(default)]
    pub expires: Option<u64>,
    // Older catalogs only recorded active claims. Infer exclusions conservatively.
    #[serde(default)]
    pub excluded: Option<BTreeSet<String>>,
    pub target: Target,
    pub claims: BTreeMap<PathBuf, BTreeSet<String>>,
}

#[derive(Serialize, Deserialize, Clone)]
pub enum Owned {
    Link(PathBuf),
    Copy {
        digest: String,
        skill: bool,
    },
    Document(String),
    Patch {
        digest: String,
        start: usize,
        len: usize,
        created: bool,
        entries: BTreeMap<String, String>,
        /// Older libraries kept one digest for all servers in Claude Code's
        /// profile and none for other files.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        claude_digest: Option<String>,
        /// Harnesses rewrite their settings during use. A digest of each
        /// deployed server, by name, tells its own edits from the rest.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        values: BTreeMap<String, String>,
        /// Hook entries in the same file, by resource ID.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        hooks: BTreeMap<String, Vec<crate::hooks::Entry>>,
    },
    /// Hook entries in a settings file the harness also edits. RigRune owns
    /// the entries, by resource ID, rather than the whole file.
    Hooks {
        created: bool,
        entries: BTreeMap<String, Vec<crate::hooks::Entry>>,
    },
    Folder(String),
    Native {
        digest: String,
        baseline: Option<(PathBuf, String)>,
        entries: BTreeMap<String, String>,
        paused: BTreeSet<String>,
        #[serde(default)]
        imports: BTreeMap<String, String>,
        #[serde(default)]
        original_patch: Option<(usize, usize)>,
        /// Digests of the servers RigRune wrote, by name.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        values: BTreeMap<String, String>,
    },
}

/// New resource IDs by old ones, for resources that moved.
pub type Ids = BTreeMap<String, String>;

/// Give entries of a map kept by resource ID their new IDs.
pub fn renamed_keys<T>(map: &mut BTreeMap<String, T>, ids: &Ids) {
    for (old, new) in ids {
        if let Some(value) = map.remove(old) {
            map.insert(new.clone(), value);
        }
    }
}

pub(crate) fn renamed_ids(set: &mut BTreeSet<String>, ids: &Ids) {
    for (old, new) in ids {
        if set.remove(old) {
            set.insert(new.clone());
        }
    }
}

impl Owned {
    pub fn rekey(&mut self, ids: &Ids) {
        match self {
            Self::Patch { entries, hooks, .. } => {
                renamed_keys(entries, ids);
                renamed_keys(hooks, ids);
            }
            Self::Hooks { entries, .. } => renamed_keys(entries, ids),
            Self::Native {
                entries, imports, ..
            } => {
                renamed_keys(entries, ids);
                renamed_keys(imports, ids);
            }
            _ => (),
        }
    }
}

#[derive(Serialize, Default)]
pub struct Plan {
    pub changes: Vec<String>,
    pub blocked: Vec<String>,
    /// Taken destinations that need a choice. Each is also in `blocked`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub conflicts: Vec<Conflict>,
    /// Servers this plan adds or changes somewhere, to try them first.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub servers: BTreeSet<crate::mcp::shared::Added>,
    pub review: String,
    #[serde(skip)]
    pub operations: Vec<Operation>,
    #[serde(skip)]
    pub deleted: BTreeSet<String>,
    /// Replaced resources and the ones that take over their labels.
    #[serde(skip)]
    pub merged: BTreeMap<String, String>,
    /// Resources this plan put in a collection, with their labels before.
    #[serde(skip)]
    pub relabeled: BTreeMap<String, Option<crate::catalog::Labels>>,
    /// Collections it made for them.
    #[serde(skip)]
    pub grouped: BTreeSet<String>,
    #[serde(skip)]
    pub next: Vec<Assignment>,
    #[serde(skip)]
    pub sharing: Option<crate::mcp::shared::Registry>,
    /// Settings files this plan writes servers or hooks to. A batch renders
    /// each one once, from everything its rows put there.
    #[serde(skip)]
    pub settings: BTreeMap<PathBuf, Settings>,
    /// Names of the servers each settings file loses to this plan.
    #[serde(skip)]
    pub taken: BTreeMap<PathBuf, BTreeSet<String>>,
    /// Harnesses that stop reading another one's folder, with whether that
    /// makes their settings file. None when they read it again.
    #[serde(skip)]
    pub restricted: BTreeMap<String, Option<bool>>,
    /// Settings files this plan changes through a link, with the file each
    /// leads to. No other link is followed when it's applied.
    #[serde(skip)]
    pub links: BTreeMap<PathBuf, PathBuf>,
}

impl Plan {
    /// Find the files behind links in this plan, and name them in the review.
    pub fn follow(&mut self, catalog: &crate::Catalog) -> Result<()> {
        if !self.links.is_empty() {
            return Ok(());
        }
        let mut files = BTreeMap::<PathBuf, PathBuf>::new();
        for operation in &mut self.operations {
            // It was deployed before its folder became a link.
            if let Operation::Remove(path) | Operation::PutBack(path) = operation {
                let real = links::place(catalog, path);
                if real != *path {
                    self.links.insert(path.clone(), real);
                }
                continue;
            }
            let Some((path, body)) = operation.edit() else {
                continue;
            };
            let real = match links::target(catalog, path) {
                Ok(real) => real,
                Err(error) => {
                    self.blocked.push(format!("{} · {error}", path.display()));
                    continue;
                }
            };
            if let Some(real) = &real {
                let note = links::note(path, real);
                if !self.changes.contains(&note) {
                    self.changes.push(note);
                }
                // Without its file, the link would lead nowhere.
                if body.is_none() && path.is_symlink() {
                    let toml = path.extension().is_some_and(|e| e == "toml");
                    *body = Some(if toml { "" } else { "{}\n" }.into());
                }
                self.links.insert(path.clone(), real.clone());
            }
            let real = real.unwrap_or_else(|| path.clone());
            if let Some(other) = files.insert(real, path.clone()) {
                self.blocked.push(if other == *path {
                    format!(
                        "{} would change twice. Review its changes separately.",
                        path.display()
                    )
                } else {
                    format!(
                        "{} and {} are the same file through a link. Review them separately.",
                        other.display(),
                        path.display()
                    )
                });
            }
        }
        if !self.links.is_empty() {
            self.review = hash(serde_json::to_vec(&(&self.review, &self.links))?);
        }
        Ok(())
    }
}

pub struct Settings {
    pub harness: &'static str,
    /// Servers and hooks of the deployments under review.
    pub renewing: BTreeSet<String>,
    /// Entries to take out first, by resource ID.
    pub replacing: BTreeSet<String>,
}

impl Settings {
    /// Plan the file for `next`, the deployments it will serve.
    fn render(
        &self,
        path: &Path,
        state: &State,
        inventory: &Inventory,
        next: &[Assignment],
    ) -> Result<crate::mcp::Change> {
        crate::mcp::reconcile(
            path,
            self.harness,
            state.owned.get(path),
            next.iter()
                .filter_map(|a| a.claims.get(path))
                .flatten()
                .collect(),
            &crate::mcp::shared::Render {
                inventory,
                registry: &state.sharing,
                change: None,
                restore: None,
                renewing: self.renewing.clone(),
                replacing: inventory
                    .items
                    .iter()
                    .filter(|item| self.replacing.contains(&item.id))
                    .collect(),
                originals: state.replaced.servers(path),
            },
        )
    }
}

pub enum Operation {
    Remember(PathBuf, Owned),
    Adopt(PathBuf, String),
    Link(PathBuf, PathBuf),
    Copy {
        path: PathBuf,
        source: PathBuf,
        digest: String,
        skill: bool,
    },
    Write {
        path: PathBuf,
        expected: Option<String>,
        body: Option<String>,
        after: Option<Owned>,
    },
    /// Change one file of a resource where it is, whatever it holds. The
    /// digest is of the content it has now.
    Put {
        path: PathBuf,
        expected: Option<String>,
        body: Option<Vec<u8>>,
    },
    Remove(PathBuf),
    /// Remove it and restore what was there before.
    PutBack(PathBuf),
    /// Stop managing a path and leave whatever is there alone.
    Forget(PathBuf),
    /// Save this text as the original to return to, then run the write.
    Rebase(String, Box<Operation>),
    /// Move what is there now into the journal, then run the operation.
    Replace(Owned, Box<Operation>),
    ArchiveSkill(PathBuf, String),
    /// Move a skill into the library, to deploy it from there.
    Shelve {
        path: PathBuf,
        shelf: PathBuf,
        digest: String,
    },
    /// Move a link that someone else made into the journal.
    Unlink(PathBuf, PathBuf),
}

pub fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && !s.starts_with('.')
        && s.bytes()
            .all(|v| v.is_ascii_alphanumeric() || b"-_.".contains(&v))
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Enable,
    Disable,
    Refresh,
}

/// Reviewed options for one target.
#[derive(Default)]
pub struct Options {
    /// Manage entries already at the destination where they are.
    pub adopt: bool,
    pub exclude: BTreeSet<String>,
    pub existing: Choices,
}

impl Assignment {
    pub fn rekey(&mut self, ids: &Ids) {
        for claimed in self.claims.values_mut().chain(&mut self.excluded) {
            renamed_ids(claimed, ids);
        }
    }

    pub fn exclusions(&self, catalog: &crate::Catalog) -> BTreeSet<String> {
        self.excluded.clone().unwrap_or_else(|| {
            let claimed = self.claims.values().flatten().collect::<BTreeSet<_>>();
            catalog
                .members(&self.target.group)
                .filter(|id| !claimed.contains(id))
                .cloned()
                .collect()
        })
    }
}

pub fn plan(
    home: &Path,
    state: &State,
    inv: &Inventory,
    target: Target,
    action: Action,
    options: &Options,
) -> Result<Plan> {
    let mut plan = plan_among(
        home,
        state,
        inv,
        &state.assignments,
        &[],
        target,
        action,
        options,
    )?;
    crate::compat::sync(home, state, inv, &mut plan)?;
    Ok(plan)
}

/// Plan one target against `others`, the assignments it will sit beside.
/// A batch passes the result of the rows planned before it. Rows in
/// `reviewed` get no notes about this target, since they are planned too.
#[allow(clippy::too_many_arguments)]
pub(crate) fn plan_among(
    home: &Path,
    state: &State,
    inv: &Inventory,
    others: &[Assignment],
    reviewed: &[&Target],
    target: Target,
    action: Action,
    options: &Options,
) -> Result<Plan> {
    let Options {
        adopt,
        exclude,
        existing,
    } = options;
    let adopt = *adopt;
    let h = harnesses()
        .into_iter()
        .find(|h| h.name == target.harness)
        .with_context(|| format!("Unknown harness {}", target.harness))?;
    let project = target.project.is_some();
    if let Some(p) = &target.project {
        ensure!(
            state.catalog.projects.contains(p),
            "{} isn't one of your projects. Add it first with rigrune path project or in Settings.",
            p.display()
        )
    }
    let base = target.project.as_deref().unwrap_or(home);
    // Someone who deleted or moved a project can still remove what it had.
    let gone = !base.try_exists()?;
    ensure!(
        !gone || action == Action::Disable,
        "{} is no longer there. Put the folder back, or remove its deployments and then the project.",
        base.display()
    );
    ensure!(
        gone || base.canonicalize()? == base && base.is_dir(),
        "{} is a link or a file. Deployments need a real folder.",
        base.display()
    );
    let mut plan = Plan {
        next: state.assignments.clone(),
        ..Default::default()
    };
    if action != Action::Disable {
        // What another row in the same review removes is free to take over.
        plan.next
            .retain(|a| others.iter().any(|b| b.target == a.target));
    }
    let old = plan.next.iter().position(|a| a.target == target);
    ensure!(
        action != Action::Enable || old.is_none(),
        "{} is already deployed there. Update or remove that deployment instead.",
        target.group
    );
    ensure!(
        action == Action::Enable || old.is_some(),
        "{} isn't deployed there any more. Rescan and try again.",
        target.group
    );
    let previous = old.map(|index| plan.next.remove(index));
    let expires = previous.as_ref().and_then(|a| a.expires);
    ensure!(
        !(expires.is_some() && adopt),
        "A temporary deployment can't take over existing entries"
    );
    let mut assignment = Assignment {
        expires,
        excluded: Some(exclude.clone()),
        target: target.clone(),
        claims: BTreeMap::new(),
    };
    let mut shared = coverage::shared_folders(&state.catalog, home, inv, &target);
    let isolating_grok = h.name == "Grok" && crate::compat::isolating_grok(state, others);
    if isolating_grok {
        shared.retain(|(_, owner)| !matches!(*owner, "Claude Code" | "Cursor"));
    }
    let active = previous
        .iter()
        .flat_map(|a| a.claims.values().flatten().cloned())
        .collect();
    let mut planner = Planner {
        home,
        choices: existing,
        active,
        prior: previous
            .as_ref()
            .map(|a| a.claims.clone())
            .unwrap_or_default(),
        members: BTreeSet::new(),
        replacing: BTreeMap::new(),
        replacing_servers: BTreeMap::new(),
        state,
        inventory: inv,
        others,
        shared,
        isolating_grok,
        target: target.clone(),
        covered: BTreeSet::new(),
        base,
        project,
        harness: h.name,
        adopt,
        skills: if project { h.project } else { h.user },
        mcp: if project { h.mcp_project } else { h.mcp_user },
        plan,
        sources: BTreeMap::new(),
        fingerprint: Vec::new(),
        translations: BTreeMap::new(),
        displaced: None,
        linked: BTreeMap::new(),
    };
    if action != Action::Disable {
        if !planner.collect_claims(&mut assignment, exclude)? {
            if action == Action::Enable && reviewed.len() > 1 {
                let mut plan = planner.plan;
                plan.review = hash(serde_json::to_vec(&(
                    &target,
                    state.version,
                    &plan.changes,
                ))?);
                return Ok(plan);
            }
            planner.plan.blocked.push(if action == Action::Refresh {
                "Nothing would be left at this destination. Remove the deployment instead.".into()
            } else {
                format!(
                    "Nothing to install for {}. Each resource is already there or was left out.",
                    h.name
                )
            });
        }
        let next = &mut planner.plan.next;
        next.insert(old.unwrap_or(next.len()), assignment.clone());
    }
    planner.reconcile(previous.as_ref(), &assignment, action)?;
    if project && action != Action::Disable && state.catalog.hides_from_git() {
        let notes = hidden::notes(state, base, &planner.plan.operations);
        planner.plan.changes.extend(notes);
    }
    for folder in planner
        .plan
        .operations
        .iter()
        .filter_map(files::read_only)
        .collect::<BTreeSet<_>>()
    {
        planner.plan.blocked.push(format!(
            "{} is read-only. Change its permissions, then review again.",
            folder.display()
        ));
    }
    // Other harnesses may read this target's skills from its folder.
    let mut after: Vec<Assignment> = others
        .iter()
        .filter(|a| a.target != target)
        .cloned()
        .collect();
    if action != Action::Disable {
        after.push(assignment.clone());
    }
    let resolved = state.catalog.resolve(inv, home)?;
    let notes = coverage::effects(
        &state.catalog,
        home,
        inv,
        &resolved,
        &state.owned,
        others,
        &after,
        reviewed,
    );
    planner.plan.changes.extend(notes);
    let Planner {
        mut plan,
        sources,
        fingerprint,
        ..
    } = planner;
    plan.review = hash(serde_json::to_vec(&(
        &target,
        action,
        state.version,
        &plan.changes,
        &plan.blocked,
        &plan.next,
        sources,
        fingerprint,
    ))?);
    Ok(plan)
}

struct Planner<'a> {
    home: &'a Path,
    /// Reviewed answers for destinations that are taken.
    choices: &'a Choices,
    /// Resources in the collection, without the ones left out by hand.
    members: BTreeSet<String>,
    /// Resources this assignment has deployed already.
    active: BTreeSet<String>,
    /// Where it deployed them.
    prior: BTreeMap<PathBuf, BTreeSet<String>>,
    /// What to move aside before installing, and whether it is identical.
    replacing: BTreeMap<PathBuf, (Owned, bool)>,
    replacing_servers: BTreeMap<PathBuf, Vec<&'a crate::inventory::Resource>>,
    state: &'a State,
    inventory: &'a Inventory,
    /// Assignments beside this one, for skills read from shared folders.
    others: &'a [Assignment],
    /// Skill folders of other harnesses that this harness reads too.
    shared: Vec<(PathBuf, &'static str)>,
    isolating_grok: bool,
    target: Target,
    /// Skills skipped because the harness already reads them.
    covered: BTreeSet<String>,
    base: &'a Path,
    project: bool,
    harness: &'static str,
    skills: &'static str,
    mcp: Option<&'static str>,
    adopt: bool,
    plan: Plan,
    sources: BTreeMap<String, String>,
    fingerprint: Vec<String>,
    /// Destinations written as translations instead of links or copies,
    /// with the file each was translated from.
    translations: BTreeMap<PathBuf, (PathBuf, crate::native::translate::Translation)>,
    /// The translation the last one took the place of.
    displaced: Option<(PathBuf, crate::native::translate::Translation)>,
    /// Folders this plan reaches through a link, with the harness's own path.
    linked: BTreeMap<PathBuf, PathBuf>,
}

impl Planner<'_> {
    fn resolve(&self, rel: &str) -> PathBuf {
        self.state
            .catalog
            .resolve_path(self.base, self.project, rel)
    }

    /// Where something goes that a harness reads at `path`.
    fn place(&mut self, path: &Path) -> PathBuf {
        let real = links::place(&self.state.catalog, path);
        if real != path
            && let (Some(folder), Some(real)) = (path.parent(), real.parent())
        {
            self.linked.insert(real.to_owned(), folder.to_owned());
        }
        real
    }
}
