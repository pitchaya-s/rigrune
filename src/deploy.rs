//! Single-target deployment planning. Build desired claims before comparing
//! them to the previous assignment and the receipts on disk.
pub(crate) mod batch;
mod claims;
pub(crate) mod coverage;
mod files;
mod reconcile;
pub(crate) mod recovery;

use crate::{
    State,
    inventory::{Inventory, harnesses},
};
use anyhow::{Context, Result, ensure};
pub use files::{copy_digest, directory, matches_receipt};
use serde::{Deserialize, Serialize};
use serde_json::Value;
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
        /// Claude Code rewrites its profile during use. Verify only the
        /// deployed server values if the surrounding file has changed.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        claude_digest: Option<String>,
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
    },
}

#[derive(Serialize)]
pub struct Plan {
    pub changes: Vec<String>,
    pub blocked: Vec<String>,
    pub review: String,
    #[serde(skip)]
    pub operations: Vec<Operation>,
    #[serde(skip)]
    pub deleted: BTreeSet<String>,
    #[serde(skip)]
    pub next: Vec<Assignment>,
    #[serde(skip)]
    pub sharing: Option<crate::mcp::shared::Registry>,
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
    Remove(PathBuf),
    ArchiveSkill(PathBuf, String),
}

pub fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && !s.starts_with('.')
        && s.bytes()
            .all(|v| v.is_ascii_alphanumeric() || b"-_.".contains(&v))
}

// Shared packages use a small, explicit set of transports.
pub fn portable(server: &Value) -> bool {
    if server.get("type").and_then(Value::as_str) == Some("http") {
        return server.as_object().is_some_and(|s| s.len() == 2)
            && server["url"].as_str().is_some_and(|url| {
                url.starts_with("https://")
                    && !url.contains(['?', '#', '@', '{', '}'])
                    && !url.contains(char::is_whitespace)
            });
    }
    server.as_object().is_some_and(|map| {
        map.keys().all(|k| k == "command" || k == "args")
            && map
                .get("command")
                .and_then(Value::as_str)
                .is_some_and(valid_name)
            && map.get("args").is_none_or(|args| {
                args.as_array()
                    .is_some_and(|a| a.iter().all(Value::is_string))
            })
    })
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Enable,
    Disable,
    Refresh,
}

impl Assignment {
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
    adopt: bool,
    exclude: &BTreeSet<String>,
) -> Result<Plan> {
    let mut plan = plan_among(
        home,
        state,
        inv,
        &state.assignments,
        &[],
        target,
        action,
        adopt,
        exclude,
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
    adopt: bool,
    exclude: &BTreeSet<String>,
) -> Result<Plan> {
    let h = harnesses()
        .into_iter()
        .find(|h| h.name == target.harness)
        .context("Unknown harness")?;
    let project = target.project.is_some();
    if let Some(p) = &target.project {
        ensure!(state.catalog.projects.contains(p), "Unknown project")
    }
    let base = target.project.as_deref().unwrap_or(home);
    ensure!(
        base.canonicalize()? == base && base.is_dir(),
        "Unavailable target"
    );
    let mut plan = Plan {
        deleted: Default::default(),
        changes: vec![],
        blocked: vec![],
        review: String::new(),
        operations: vec![],
        next: state.assignments.clone(),
        sharing: None,
    };
    let old = plan.next.iter().position(|a| a.target == target);
    ensure!(
        (action == Action::Enable) == old.is_none(),
        "Assignment changed. Refresh the library."
    );
    let previous = old.map(|index| plan.next.remove(index));
    let expires = previous.as_ref().and_then(|a| a.expires);
    ensure!(
        !(expires.is_some() && adopt),
        "Temporary assignments cannot adopt existing entries"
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
    let mut planner = Planner {
        state,
        inventory: inv,
        others,
        shared,
        isolating_grok,
        target: target.clone(),
        covered: 0,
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
                "No installable members remain. Disable the assignment to remove its resources."
                    .into()
            } else {
                format!(
                    "No resources to install for {} after skipping hooks.",
                    h.name
                )
            });
        }
        let next = &mut planner.plan.next;
        next.insert(old.unwrap_or(next.len()), assignment.clone());
    }
    planner.reconcile(previous.as_ref(), &assignment, action)?;
    // Other harnesses may read this target's skills from its folder.
    let mut after: Vec<Assignment> = others
        .iter()
        .filter(|a| a.target != target)
        .cloned()
        .collect();
    if action != Action::Disable {
        after.push(assignment.clone());
    }
    let resolved = state.catalog.resolve(inv)?;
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
    state: &'a State,
    inventory: &'a Inventory,
    /// Assignments beside this one, for skills read from shared folders.
    others: &'a [Assignment],
    /// Skill folders of other harnesses that this harness reads too.
    shared: Vec<(PathBuf, &'static str)>,
    isolating_grok: bool,
    target: Target,
    /// Skills skipped because the harness already reads them.
    covered: usize,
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
}

impl Planner<'_> {
    fn resolve(&self, rel: &str) -> PathBuf {
        self.state
            .catalog
            .resolve_path(self.base, self.project, rel)
    }
}
