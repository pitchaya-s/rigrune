//! Compare the old and desired claims, retaining shared destinations and
//! preparing operations only for paths whose ownership checks pass.
use super::{
    Action, Assignment, Operation, Owned, Planner, Settings, files::folder_hash, hash,
    matches_receipt, outdated,
};
use crate::{
    inventory::{Resource, links},
    mcp::shared::Added,
    native::instructions,
};
use anyhow::{Context, Result, ensure};
use std::{collections::BTreeSet, fs, path::Path};

// Only another assignment covering all requested IDs can share this path.
enum OtherClaims {
    None,
    Covering,
    Conflicting,
}

/// A resource's name and file, for one the library may no longer list.
pub(super) fn readable(id: &str) -> String {
    let entry = id.strip_prefix("mcp:").or(id.strip_prefix("hook:"));
    match entry.and_then(|entry| entry.rsplit_once('#')) {
        Some((path, name)) => format!("{name} from {path}"),
        None => id.strip_prefix("native:").unwrap_or(id).to_owned(),
    }
}

/// What removing a deployment does with something that isn't as RigRune
/// left it.
pub(super) fn left_in_place(path: &Path) -> String {
    if fs::symlink_metadata(path).is_err() {
        return format!("Already gone · {}", path.display());
    }
    format!(
        "Left in place · {} was changed since it was deployed",
        path.display()
    )
}

fn left_for_another(path: &Path) -> String {
    format!(
        "Left in place · {} is part of another deployment",
        path.display()
    )
}

impl Planner<'_> {
    pub(super) fn reconcile(
        &mut self,
        previous: Option<&Assignment>,
        assignment: &Assignment,
        action: Action,
    ) -> Result<()> {
        let before = previous.map(|a| &a.claims);
        let paths = assignment
            .claims
            .keys()
            .chain(before.into_iter().flat_map(|c| c.keys()))
            .collect::<BTreeSet<_>>();
        let skill_root = self.resolve(self.skills);
        let readers = self.inventory.readers(self.skills, self.project);
        // A folder only this harness reads needs no mention.
        if readers.len() > 1 && paths.iter().any(|path| path.starts_with(&skill_root)) {
            self.plan.changes.push(format!(
                "Possible readers of {} · {}",
                self.skills,
                readers.join(", ")
            ));
        }
        if self.project && paths.iter().any(|path| path.ends_with(".mcp.json")) {
            self.plan.changes.push(
                "Possible readers of .mcp.json · Claude Code, Copilot CLI and Grok in trusted workspaces"
                    .into(),
            );
        }
        if paths.iter().any(|path| path.ends_with(".cursor/mcp.json")) {
            self.plan
                .changes
                .push("Possible readers of .cursor/mcp.json · Cursor and Grok".into());
        }
        // The answer decides what happens to these.
        let undecided = self
            .plan
            .conflicts
            .iter()
            .map(|c| c.id.clone())
            .collect::<BTreeSet<_>>();
        // Still there, in a new place or read from another folder.
        let mut kept = self.covered.clone();
        kept.extend(assignment.claims.values().flatten().cloned());
        for path in paths {
            let prior = before.and_then(|claims| claims.get(path));
            if prior.is_some_and(|ids| !ids.is_disjoint(&undecided)) {
                continue;
            }
            let desired = assignment.claims.get(path);
            let enable = desired.is_some();
            let ids = desired.or(prior).context("Missing claim")?;
            let real = links::place(&self.state.catalog, path);
            if !enable && real != *path && assignment.claims.contains_key(&real) {
                // Its folder became a link. The real path takes over.
                self.plan.operations.push(Operation::Forget(path.clone()));
                continue;
            }
            if action == Action::Refresh
                && let Some(old_ids) = prior
            {
                for id in old_ids.iter().filter(|id| !kept.contains(*id)) {
                    self.plan
                        .changes
                        .push(format!("Remove from deployment · {}", readable(id)));
                }
            }
            let settings = ids.iter().all(|id| {
                id.starts_with("mcp:")
                    || (id.starts_with("hook:") && crate::hooks::patched(self.harness))
            });
            let parent = path.parent().context("Invalid destination")?;
            if settings {
                if let Err(error) = links::target(&self.state.catalog, path) {
                    // A removal has nothing to take out of a missing file.
                    if enable || path.exists() {
                        self.plan
                            .blocked
                            .push(format!("{} · {error}", path.display()));
                        continue;
                    }
                }
            } else if let Some(reason) = self.unreachable(parent, enable) {
                if !self.plan.blocked.contains(&reason) {
                    self.plan.blocked.push(reason);
                }
                continue;
            }
            if enable
                && let Some(note) = self.linked.get(parent).and_then(|p| links::folder_note(p))
                && !self.plan.changes.contains(&note)
            {
                self.plan.changes.push(note);
            }
            let receipt = self.state.owned.get(path);
            if settings {
                let same = enable
                    && prior == desired
                    && !self.replacing_servers.contains_key(path)
                    && receipt.is_some_and(|receipt| matches_receipt(path, receipt));
                if same && !self.entries_changed(path, ids) {
                    self.plan.changes.push(format!("Keep · {}", path.display()));
                } else {
                    if enable {
                        let servers = self.added(path, prior, ids);
                        self.plan.servers.extend(servers);
                    }
                    self.reconcile_servers(path, desired);
                }
                continue;
            }
            let mut others = self
                .plan
                .next
                .iter()
                .filter(|a| a.target != assignment.target)
                .filter_map(|a| a.claims.get(path))
                .peekable();
            let shared = others.peek().is_some();
            let Some(receipt) = receipt else {
                if let Some(receipt) = self.moved_along(path).filter(|_| enable).cloned() {
                    self.plan.changes.push(format!("Keep · {}", path.display()));
                    self.plan
                        .operations
                        .push(Operation::Remember(path.clone(), receipt));
                    continue;
                }
                self.reconcile_unowned(path, ids, enable)?;
                continue;
            };
            let gone = fs::symlink_metadata(path).is_err();
            if enable && (gone || self.replacing.contains_key(path)) {
                if gone {
                    self.plan
                        .changes
                        .push(format!("Add again · {} is no longer there", path.display()));
                }
                self.install(path, ids, false)?;
            } else if enable && prior == desired {
                self.renew(path, ids, receipt)?;
            } else if enable && prior.is_some() && !shared && matches_receipt(path, receipt) {
                // The collection now holds another version of this resource.
                self.replacing
                    .insert(path.to_owned(), (receipt.clone(), false));
                self.install(path, ids, false)?;
            } else if enable && prior.is_none() && !shared && matches_receipt(path, receipt) {
                self.take_over(path, ids, receipt)?;
            } else {
                let claims = if !shared {
                    OtherClaims::None
                } else if others.any(|set| ids.is_subset(set)) {
                    OtherClaims::Covering
                } else {
                    OtherClaims::Conflicting
                };
                if enable
                    && matches!(claims, OtherClaims::Covering)
                    && matches!(receipt, Owned::Link(_))
                    && matches_receipt(path, receipt)
                    && self.link_unread(path, ids)
                {
                    // The others work with a copy just as well.
                    self.replacing
                        .insert(path.to_owned(), (receipt.clone(), false));
                    self.install(path, ids, false)?;
                    continue;
                }
                self.reconcile_owned(path, receipt, enable, claims);
            }
        }
        Ok(())
    }

    /// Why RigRune can't change what is in this folder.
    fn unreachable(&self, folder: &Path, enable: bool) -> Option<String> {
        let error = links::target(&self.state.catalog, folder).err()?;
        // A removal has nothing to take out of a folder that is gone.
        (enable || folder.exists()).then(|| format!("{} · {error}", folder.display()))
    }

    /// What RigRune put at `path` before the folder it is in became a link.
    pub(super) fn moved_along(&self, path: &Path) -> Option<&Owned> {
        let link = self.linked.get(path.parent()?)?;
        let receipt = self.state.owned.get(&link.join(path.file_name()?))?;
        matches_receipt(path, receipt).then_some(receipt)
    }

    /// Another deployment in the same review gives this path up.
    fn take_over(&mut self, path: &Path, ids: &BTreeSet<String>, receipt: &Owned) -> Result<()> {
        let digest = ids.first().and_then(|id| self.sources.get(id));
        let translation = self.translations.get(path);
        let same = match receipt {
            Owned::Link(_) => {
                translation.is_none() && !self.link_moved(path, ids) && !self.link_unread(path, ids)
            }
            Owned::Copy { digest: old, .. } => translation.is_none() && digest == Some(old),
            Owned::Document(old) => translation.is_some_and(|(_, t)| hash(&t.body) == *old),
            _ => false,
        };
        if same {
            self.plan.changes.push(format!("Keep · {}", path.display()));
            return Ok(());
        }
        self.replacing
            .insert(path.to_owned(), (receipt.clone(), false));
        self.install(path, ids, false)
    }

    /// Bring something this assignment deployed before up to date.
    fn renew(&mut self, path: &Path, ids: &BTreeSet<String>, receipt: &Owned) -> Result<()> {
        if !matches_receipt(path, receipt) || !path.exists() {
            self.plan.blocked.push(format!(
                "Changed since it was deployed · {}",
                path.display()
            ));
        } else if let Owned::Copy { digest, .. } = receipt
            && let Some(source_digest) = ids.first().and_then(|id| self.sources.get(id))
            && source_digest != digest
        {
            self.install(path, ids, true)?;
        } else if let Owned::Document(digest) = receipt
            && self
                .translations
                .get(path)
                .is_some_and(|(_, t)| hash(&t.body) != *digest)
        {
            self.write_translation(path, Some(digest.clone()));
        } else if matches!(receipt, Owned::Link(_))
            && (self.link_moved(path, ids) || self.link_unread(path, ids))
        {
            // An updated import lives in a new folder. The link moves to it.
            self.replacing
                .insert(path.to_owned(), (receipt.clone(), false));
            self.install(path, ids, false)?;
        } else {
            self.plan.changes.push(format!("Keep · {}", path.display()));
        }
        Ok(())
    }

    /// Whether a link leads somewhere other than its resource.
    fn link_moved(&self, path: &Path, ids: &BTreeSet<String>) -> bool {
        self.inventory
            .items
            .iter()
            .find(|item| ids.contains(&item.id))
            .is_some_and(|item| path.canonicalize().is_ok_and(|real| real != item.path))
    }

    /// Whether a link at `path` is one that its harness doesn't load.
    fn link_unread(&self, path: &Path, ids: &BTreeSet<String>) -> bool {
        let mut items = self.inventory.items.iter();
        items
            .find(|item| ids.contains(&item.id))
            .is_some_and(|item| self.unread(path, item).is_some())
    }

    /// Why this can't be a link at `path`. Harnesses can share the path, so
    /// one that needs a copy decides for all of them.
    fn unread(&self, path: &Path, item: &Resource) -> Option<String> {
        let leaves = !item.path.starts_with(self.base);
        let others = self.others.iter();
        let others = others.filter(|a| a.claims.contains_key(path));
        std::iter::once(self.harness)
            .chain(others.map(|a| a.target.harness.as_str()))
            .find_map(|harness| links::unread(harness, item.kind, self.project, leaves))
    }

    /// The servers among `ids` that `path` doesn't have like this yet.
    fn added(
        &self,
        path: &Path,
        prior: Option<&BTreeSet<String>>,
        ids: &BTreeSet<String>,
    ) -> Vec<Added> {
        let fresh = |id: &String| {
            prior.is_none_or(|prior| !prior.contains(id))
                || self.entries_changed(path, &BTreeSet::from([id.clone()]))
        };
        let items = self.inventory.items.iter();
        items
            .filter(|item| item.kind == "MCP" && item.path != path)
            .filter(|item| ids.contains(&item.id) && fresh(&item.id))
            .map(|item| Added {
                id: item.id.clone(),
                name: item.name.clone(),
                project: self.project.then(|| self.base.to_owned()),
            })
            .collect()
    }

    /// Whether the source of a server or hook changed since RigRune wrote
    /// its entry.
    fn entries_changed(&self, path: &Path, ids: &BTreeSet<String>) -> bool {
        self.state.owned.get(path).is_some_and(|receipt| {
            outdated::entries(
                path,
                self.harness,
                receipt,
                ids,
                self.inventory,
                &self.state.sharing,
            )
            .next()
            .is_some()
        })
    }

    fn reconcile_servers(&mut self, path: &Path, desired: Option<&BTreeSet<String>>) {
        let replacing = self.replacing_servers.get(path);
        let settings = Settings {
            harness: self.harness,
            renewing: desired.cloned().unwrap_or_default(),
            replacing: replacing
                .into_iter()
                .flatten()
                .map(|item| item.id.clone())
                .collect(),
        };
        match settings.render(path, self.state, self.inventory, &self.plan.next) {
            Ok(change) => {
                self.fingerprint.extend(change.fingerprints);
                self.plan.changes.extend(change.message);
                self.plan.changes.extend(change.notes);
                if let Some(mut op) = change.op {
                    if op.edit().is_some()
                        && let Ok(Some(real)) = links::target(&self.state.catalog, path)
                    {
                        self.plan.changes.push(links::note(path, &real));
                    }
                    self.plan.operations.push(op)
                }
            }
            Err(e) => self
                .plan
                .blocked
                .push(format!("{} · {}", path.display(), e)),
        }
        self.plan.settings.insert(path.to_owned(), settings);
    }

    fn reconcile_owned(&mut self, path: &Path, receipt: &Owned, enable: bool, claims: OtherClaims) {
        let retained = !enable && matches!(claims, OtherClaims::Covering);
        if !retained && !matches_receipt(path, receipt) {
            if enable {
                self.plan.blocked.push(format!(
                    "Changed since it was deployed · {}",
                    path.display()
                ));
                return;
            }
            // Removing a deployment never deletes someone's edits.
            self.plan.changes.push(left_in_place(path));
            self.plan
                .operations
                .push(Operation::Forget(path.to_owned()));
            return;
        }
        match claims {
            OtherClaims::Covering => self.plan.changes.push(format!(
                "Shared · retain {} · {}",
                path.display(),
                match receipt {
                    Owned::Copy { .. } => "copy",
                    Owned::Document(_) => "translation",
                    _ => "symlink",
                }
            )),
            _ if enable => self.plan.blocked.push(format!(
                "Another deployment put different content in {}",
                path.display()
            )),
            OtherClaims::Conflicting => self.plan.blocked.push(format!(
                "Deployments with different MCP servers share {}. Remove the smaller one first.",
                path.display()
            )),
            // Its folder became a link, and another deployment uses the same
            // file by its real path.
            OtherClaims::None if self.elsewhere(path) => {
                self.plan.changes.push(left_for_another(path));
                self.plan
                    .operations
                    .push(Operation::Forget(path.to_owned()));
            }
            OtherClaims::None => {
                let (change, operation) = self.state.replaced.removal(path, &self.state.journal);
                self.plan.changes.push(change);
                self.plan.operations.push(operation);
            }
        }
    }

    fn elsewhere(&self, path: &Path) -> bool {
        let real = links::place(&self.state.catalog, path);
        real != path && self.plan.next.iter().any(|a| a.claims.contains_key(&real))
    }

    fn reconcile_unowned(
        &mut self,
        path: &Path,
        ids: &BTreeSet<String>,
        enable: bool,
    ) -> Result<()> {
        if enable
            && self.adopt
            && ids.len() == 1
            && path.is_symlink()
            && let Some(item) = self
                .inventory
                .items
                .iter()
                .find(|i| ids.contains(&i.id) && i.links.iter().any(|link| link == path))
        {
            ensure!(path.canonicalize()? == item.path, "This link has changed");
            let source = fs::read_link(path)?;
            self.fingerprint
                .push(hash(source.as_os_str().as_encoded_bytes()));
            self.plan.changes.push(format!(
                "Manage existing link · {} → {}. Removing the deployment removes only this link.",
                path.display(),
                item.path.display()
            ));
            self.plan
                .operations
                .push(Operation::Remember(path.to_owned(), Owned::Link(source)));
        } else if enable
            && self.adopt
            && ids.len() == 1
            && ids.contains(path.to_str().context("Invalid name")?)
            && !self.state.managed.contains_key(path)
        {
            ensure!(
                !self
                    .state
                    .owned
                    .iter()
                    .any(|(at, o)| matches!(o, Owned::Link(_))
                        && at.canonicalize().is_ok_and(|real| real == path)),
                "Remove other links to this source before adopting it"
            );
            let digest = folder_hash(path)?;
            self.fingerprint.push(digest.clone());
            self.plan.changes.push(format!(
                "Move {} into the RigRune library and replace the original with a live link. Disabling will remove the link.",
                path.display()
            ));
            self.plan
                .operations
                .push(Operation::Adopt(path.to_owned(), digest));
            self.warn_about_commits();
        } else if !enable {
            self.plan.changes.push(left_in_place(path));
        } else if fs::symlink_metadata(path).is_ok() && !self.replacing.contains_key(path) {
            self.plan.blocked.push(format!(
                "RigRune has no record of deploying {}. Move or delete it, then try again.",
                path.display()
            ));
        } else if ids.len() != 1 {
            self.plan.blocked.push(format!(
                "Several resources would go to {}. Leave out all but one.",
                path.display()
            ));
        } else {
            self.install(path, ids, false)?;
        }
        Ok(())
    }

    fn write_translation(&mut self, path: &Path, expected: Option<String>) {
        let (source, t) = &self.translations[path];
        let verb = if expected.is_some() {
            "Update translation"
        } else {
            "Translate"
        };
        let mut changes = vec![format!(
            "{verb} · {} → {}",
            source.display(),
            path.display()
        )];
        if !t.dropped.is_empty() {
            changes.push(format!(
                "Not carried over · {} · {}",
                t.name,
                t.dropped.join(", ")
            ));
        }
        if t.tool_limits {
            changes.push(format!(
                "Tool limits removed · {} can use every tool {} allows",
                t.name, self.harness
            ));
        }
        let body = t.body.clone();
        let after = Owned::Document(hash(&body));
        if self.remember(path, &after) {
            return;
        }
        self.plan.changes.extend(changes);
        self.push(
            path,
            Operation::Write {
                path: path.to_owned(),
                expected,
                after: Some(after),
                body: Some(body),
            },
        );
    }

    /// Start managing a copy that is already exactly what RigRune would write.
    fn remember(&mut self, path: &Path, after: &Owned) -> bool {
        let same = match (self.replacing.get(path), after) {
            (Some((Owned::Document(a), _)), Owned::Document(b))
            | (Some((Owned::Document(a), _)), Owned::Copy { digest: b, .. })
            | (Some((Owned::Copy { digest: a, .. }, _)), Owned::Copy { digest: b, .. }) => a == b,
            _ => false,
        };
        if same {
            self.plan
                .changes
                .push(format!("Manage identical copy · {}", path.display()));
            self.plan
                .operations
                .push(Operation::Remember(path.to_owned(), after.clone()));
        }
        same
    }

    /// Queue an install, moving what is there now into the journal first.
    fn push(&mut self, path: &Path, operation: Operation) {
        let operation =
            match self.replacing.get(path) {
                Some((before, same)) => {
                    let what = match (before, &operation) {
                        // The new link says it all.
                        (Owned::Link(_), Operation::Link(..)) if !same => None,
                        (Owned::Link(_), _) if *same => Some("Replace link to an identical copy"),
                        (Owned::Link(_), _) => Some("Replace link"),
                        _ if *same => Some("Replace identical copy"),
                        _ => Some("Replace"),
                    };
                    let after = if self.state.owned.contains_key(path) {
                        "stays in History"
                    } else {
                        "comes back when you remove this deployment"
                    };
                    self.plan.changes.extend(what.map(|what| {
                        format!("{what} · {}. The current one {after}", path.display())
                    }));
                    Operation::Replace(before.clone(), Box::new(operation))
                }
                None => operation,
            };
        self.plan.operations.push(operation);
    }

    /// Say once that links out of a repository only work on this machine, when
    /// Git shows them.
    fn warn_about_commits(&mut self) {
        let repository = |dir: &Path| dir.join(".git").exists();
        let hides = self.state.catalog.hides_from_git();
        if !self.project || hides || !self.base.ancestors().any(repository) {
            return;
        }
        let note = format!(
            "Don't commit · Links out of {} only work on this machine. To share them with a team, turn on Copy into projects in Settings → Deployment first",
            self.base.display()
        );
        if !self.plan.changes.contains(&note) {
            self.plan.changes.push(note);
        }
    }

    fn install(&mut self, path: &Path, ids: &BTreeSet<String>, refresh_copy: bool) -> Result<()> {
        if self.translations.contains_key(path) {
            self.write_translation(path, None);
            return Ok(());
        }
        let id = ids.first().context("Missing source")?;
        let item = self
            .inventory
            .items
            .iter()
            .find(|i| &i.id == id)
            .context("Source unavailable")?;
        let source = &item.path;
        // A link that stays inside the project works wherever it's checked out.
        let inside = self.project && source.starts_with(self.base);
        let copies = self.state.catalog.copies(self.project, inside);
        let unread = self.unread(path, item).filter(|_| !copies);
        if let Some(reason) = &unread {
            let note = format!("Note · Copied, because {reason}");
            if !self.plan.changes.contains(&note) {
                self.plan.changes.push(note);
            }
        }
        // Not every version of Kiro loads a linked file from its steering folder.
        let physical = item.kind == instructions::KIND && self.harness == "Kiro" && !self.project;
        if refresh_copy || copies || physical || unread.is_some() {
            ensure!(!path.starts_with(source), "Cannot copy inside the source");
            let verb = if refresh_copy { "Update copy" } else { "Copy" };
            if refresh_copy
                && self
                    .plan
                    .next
                    .iter()
                    .filter(|a| a.claims.contains_key(path))
                    .count()
                    > 1
            {
                self.plan.changes.push(format!(
                    "Also updates every deployment that uses {}",
                    path.display()
                ));
            }
            let skill = item.kind == "Skill";
            let digest = self
                .sources
                .get(id)
                .context("Missing source digest")?
                .clone();
            let after = Owned::Copy {
                digest: digest.clone(),
                skill,
            };
            if self.remember(path, &after) {
                return Ok(());
            }
            self.plan.changes.push(format!(
                "{verb} · {} → {}",
                source.display(),
                path.display()
            ));
            let operation = Operation::Copy {
                path: path.to_owned(),
                source: source.clone(),
                skill,
                digest,
            };
            self.push(path, operation);
        } else {
            let verb = match self.replacing.get(path) {
                Some((Owned::Link(_), false)) => "Change link",
                _ => "Live link",
            };
            self.plan.changes.push(format!(
                "{verb} · {} → {}",
                path.display(),
                source.display()
            ));
            if !inside {
                self.warn_about_commits();
            }
            let target = if inside {
                instructions::relative(path, source).context("Invalid destination")?
            } else {
                source.clone()
            };
            self.push(path, Operation::Link(path.to_owned(), target));
        }
        Ok(())
    }
}
