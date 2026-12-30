//! One reviewed journal transaction per host. Different hosts can fail independently.
use crate::{
    State, Target,
    deploy::{
        self, Action, Choices, Operation, Options, Owned, Plan, Settings, hidden,
        reconcile::left_in_place,
    },
    inventory::{Inventory, harnesses, links},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize)]
pub struct Selection {
    pub target: Target,
    pub action: Action,
    #[serde(default)]
    pub adopt: bool,
    pub exclude: Option<BTreeSet<String>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub existing: Choices,
}

impl Operation {
    pub(crate) fn destination(&self) -> &PathBuf {
        match self {
            Self::ArchiveSkill(p, _)
            | Self::Unlink(p, _)
            | Self::Shelve { path: p, .. }
            | Self::Adopt(p, _)
            | Self::Remember(p, _)
            | Self::Link(p, _)
            | Self::Forget(p)
            | Self::PutBack(p)
            | Self::Remove(p) => p,
            Self::Copy { path, .. } | Self::Write { path, .. } | Self::Put { path, .. } => path,
            Self::Replace(_, next) | Self::Rebase(_, next) => next.destination(),
        }
    }

    /// The settings file or document this operation edits where it is, with
    /// its new text. One that is replaced moves aside instead.
    pub(super) fn edit(&mut self) -> Option<(&PathBuf, &mut Option<String>)> {
        match self {
            Self::Write { path, body, .. } => Some((path, body)),
            Self::Rebase(_, next) => next.edit(),
            _ => None,
        }
    }

    /// The file or folder this operation reads from, for links and copies.
    fn source(&self) -> Option<PathBuf> {
        match self {
            // Links inside a project are relative to where they sit.
            Self::Link(path, source) => Some(links::leads_to(path, source)),
            Self::Copy { source, .. } => Some(source.clone()),
            Self::Replace(_, next) => next.source(),
            _ => None,
        }
    }

    /// Whether this copies what `other` links to. One harness needs the copy,
    /// and the rest read it too.
    fn overrides(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Copy { .. }, Self::Link(..)) => self.source() == other.source(),
            (Self::Replace(_, a), Self::Replace(_, b)) => a.overrides(b),
            _ => false,
        }
    }

    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Link(_, a), Self::Link(_, b)) => a == b,
            (
                Self::Copy {
                    source: a,
                    digest: x,
                    ..
                },
                Self::Copy {
                    source: b,
                    digest: y,
                    ..
                },
            ) => a == b && x == y,
            (Self::Replace(_, a), Self::Replace(_, b)) => a.same(b),
            _ => false,
        }
    }
}

pub fn plan(
    home: &Path,
    state: &State,
    inv: &Inventory,
    rows: &[Selection],
    now: u64,
) -> Result<Plan> {
    ensure!(
        (1..=256).contains(&rows.len()),
        "Select 1 to 256 destinations"
    );
    let mut combined = Plan {
        next: state.assignments.clone(),
        ..Default::default()
    };
    let mut digests = vec![];
    // Who has something at each path, and whether they still do afterwards.
    let mut affected = BTreeMap::<PathBuf, Vec<(bool, BTreeSet<String>)>>::new();
    let mut operations = BTreeMap::<PathBuf, Operation>::new();
    // Settings files, with how many rows write each one.
    let mut settings = BTreeMap::<PathBuf, (usize, Settings)>::new();
    for (i, row) in rows.iter().enumerate() {
        ensure!(
            !rows[..i].iter().any(|s| s.target == row.target),
            "The same destination was chosen twice"
        );
    }
    // Rows writing folders that other harnesses read go first, so the rest
    // can skip the skills they already get from them.
    let shares = |s: &Selection| {
        let project = s.target.project.is_some();
        harnesses()
            .into_iter()
            .find(|h| h.name == s.target.harness)
            .is_some_and(|h| {
                inv.readers(if project { h.project } else { h.user }, project)
                    .len()
                    > 1
            })
    };
    // Removals go before that, so a row can take over what one gives up.
    // What is deployed keeps its place over new namesakes.
    let mut ordered: Vec<&Selection> = rows.iter().collect();
    ordered.sort_by_key(|s| {
        (
            s.action != Action::Disable,
            !shares(s),
            s.action == Action::Enable,
        )
    });
    let reviewed: Vec<&Target> = rows.iter().map(|s| &s.target).collect();
    let mut skipped = 0;
    for row in ordered {
        let target = &row.target;
        let before = state.assignments.iter().find(|a| a.target == *target);
        if row.action == Action::Refresh {
            ensure!(
                before
                    .context("Nothing is deployed at this destination")?
                    .expires
                    .is_none_or(|t| t > now),
                "This deployment expired. Rescan the machine"
            );
        }
        let exclude = row.exclude.clone().unwrap_or_else(|| {
            before
                .map(|a| a.exclusions(&state.catalog))
                .unwrap_or_default()
        });
        let plan = deploy::plan_among(
            home,
            state,
            inv,
            &combined.next,
            &reviewed,
            target.clone(),
            row.action,
            &Options {
                adopt: row.adopt,
                exclude,
                existing: row.existing.clone(),
            },
        )?;
        let label = format!(
            "{} · {} · {}",
            target.group,
            target.harness,
            target.project.as_deref().unwrap_or(home).display()
        );
        if row.action == Action::Enable && !plan.next.iter().any(|a| a.target == *target) {
            skipped += 1;
            combined.changes.push(format!("Skip · {label}"));
            combined.changes.extend(plan.changes);
            digests.push(plan.review);
            continue;
        }
        let after = plan.next.into_iter().find(|a| a.target == *target);
        let mut paths = BTreeMap::new();
        for a in before.into_iter().chain(after.as_ref()) {
            paths.extend(a.claims.clone());
        }
        for (path, ids) in paths {
            let claims: &mut Vec<_> = affected.entry(path.clone()).or_default();
            let known = claims.len();
            let keeps = after.as_ref().is_some_and(|a| a.claims.contains_key(&path));
            if keeps {
                claims.retain(|(kept, _)| *kept);
            } else if claims.iter().any(|(kept, _)| *kept) {
                continue;
            }
            if claims.len() < known {
                operations.remove(&path);
                let (removal, _) = state.replaced.removal(&path, &state.journal);
                let retained = format!("Shared · retain {} · ", path.display());
                combined
                    .changes
                    .retain(|msg| *msg != removal && !msg.starts_with(&retained));
            }
            claims.push((keeps, ids));
        }
        combined.changes.push(format!("{:?} · {label}", row.action));
        for line in plan.changes {
            // Said once for a project, whatever goes there.
            if !hidden::is_note(&line) || !combined.changes.contains(&line) {
                combined.changes.push(line);
            }
        }
        combined.blocked.extend(
            plan.blocked
                .into_iter()
                .map(|msg| format!("{label} · {msg}")),
        );
        combined.conflicts.extend(plan.conflicts);
        combined.merged.extend(plan.merged);
        combined.servers.extend(plan.servers);
        digests.push(plan.review);
        combined.next.retain(|a| a.target != *target);
        if let Some(a) = after {
            combined.next.push(a);
        }
        for (path, names) in plan.taken {
            combined.taken.entry(path).or_default().extend(names);
        }
        for (path, more) in plan.settings {
            let (rows, all) = settings.entry(path).or_insert_with(|| {
                let none = Settings {
                    harness: more.harness,
                    renewing: BTreeSet::new(),
                    replacing: BTreeSet::new(),
                };
                (0, none)
            });
            *rows += 1;
            all.renewing.extend(more.renewing);
            all.replacing.extend(more.replacing);
        }
        for op in plan.operations {
            let dest = op.destination().clone();
            if settings.get(&dest).is_some_and(|(rows, _)| *rows > 1) {
                continue;
            }
            if let Some(prev) = operations.get(&dest) {
                if op.overrides(prev) {
                    let link = format!("Live link · {} → ", dest.display());
                    combined.changes.retain(|line| !line.starts_with(&link));
                    operations.insert(dest, op);
                } else if !op.same(prev) && !prev.overrides(&op) {
                    combined.blocked.push(format!(
                        "Overlapping changes to {}. Review these destinations separately.",
                        dest.display()
                    ));
                }
            } else {
                operations.insert(dest, op);
            }
        }
    }
    for (path, (rows, settings)) in &settings {
        if *rows < 2 {
            continue;
        }
        operations.remove(path);
        match settings.render(path, state, inv, &combined.next) {
            Ok(change) => {
                digests.extend(change.fingerprints);
                // A row that leaves the file empty doesn't know what others add.
                let removal = format!("Remove · {}", path.display());
                if let Some(message) = change.message.filter(|message| *message != removal) {
                    for line in combined.changes.iter_mut().filter(|line| **line == removal) {
                        line.clone_from(&message);
                    }
                }
                operations.extend(change.op.map(|op| (path.clone(), op)));
            }
            Err(e) => combined.blocked.push(format!("{} · {e}", path.display())),
        }
    }
    for (path, claims) in affected {
        if claims.len() < 2 || settings.contains_key(&path) {
            continue;
        }
        let same = claims.iter().all(|c| c == &claims[0]);
        let kept = combined.next.iter().any(|a| a.claims.contains_key(&path));
        if !same {
            combined.blocked.push(format!(
                "Two of these changes share {}. Review them separately.",
                path.display()
            ));
        } else if !kept {
            let receipt = state.owned.get(&path);
            ensure!(
                matches!(
                    receipt,
                    Some(Owned::Link(_) | Owned::Copy { .. } | Owned::Document(_)) | None
                ),
                "Unexpected shared resource"
            );
            combined
                .changes
                .retain(|msg| !msg.starts_with(&format!("Shared · retain {} · ", path.display())));
            if receipt.is_some_and(|receipt| deploy::matches_receipt(&path, receipt)) {
                let (change, operation) = state.replaced.removal(&path, &state.journal);
                combined.changes.retain(|msg| *msg != change);
                combined.changes.push(change);
                operations.insert(path, operation);
            } else {
                combined.changes.push(left_in_place(&path));
                operations.insert(path.clone(), Operation::Forget(path));
            }
        }
    }
    for op in operations.values() {
        if let Some(src) = op.source()
            && operations.contains_key(&src)
        {
            combined
                .blocked
                .push(format!("Source is also changing · {}", src.display()));
        }
    }
    if skipped == rows.len() {
        combined
            .blocked
            .push("Nothing to install at the selected destinations.".into());
    }
    combined.operations = operations.into_values().collect();
    combined.review = deploy::hash(serde_json::to_vec(&(
        "batch",
        state.version,
        rows,
        digests,
        &combined.changes,
        &combined.blocked,
    ))?);
    crate::compat::sync(home, state, inv, &mut combined)?;
    Ok(combined)
}
