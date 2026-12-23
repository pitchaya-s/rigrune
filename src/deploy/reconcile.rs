//! Compare the old and desired claims, retaining shared destinations and
//! preparing operations only for paths whose ownership checks pass.
use super::{
    Action, Assignment, Operation, Owned, Planner, files::folder_hash, hash, matches_receipt,
};
use crate::native::instructions;
use anyhow::{Context, Result, ensure};
use std::{collections::BTreeSet, fs, path::Path};

// Only another assignment covering all requested IDs can share this path.
enum OtherClaims {
    None,
    Covering,
    Conflicting,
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
        if paths.iter().any(|path| path.starts_with(&skill_root)) {
            self.plan.changes.push(format!(
                "Possible readers of {} · {}",
                self.skills,
                self.inventory.readers(self.skills, self.project).join(", ")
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
        for path in paths {
            let prior = before.and_then(|claims| claims.get(path));
            let desired = assignment.claims.get(path);
            let enable = desired.is_some();
            let ids = desired.or(prior).context("Missing claim")?;
            if action == Action::Refresh
                && let Some(old_ids) = prior
            {
                for id in old_ids
                    .iter()
                    .filter(|id| !desired.is_some_and(|next| next.contains(*id)))
                {
                    self.plan
                        .changes
                        .push(format!("Remove from deployment · {id}"));
                }
            }
            let parent = path.parent().context("Invalid destination")?;
            if parent
                .ancestors()
                .find(|a| a.exists())
                .is_none_or(|a| a.canonicalize().ok().as_deref() != Some(a))
            {
                self.plan
                    .blocked
                    .push(format!("Linked parent · {}", parent.display()));
                continue;
            }
            if enable && prior == desired {
                if !self
                    .state
                    .owned
                    .get(path)
                    .is_some_and(|receipt| matches_receipt(path, receipt))
                    || !path.exists()
                {
                    self.plan.blocked.push(format!(
                        "Missing or changed outside RigRune · {}",
                        path.display()
                    ));
                } else if let Some(Owned::Copy { digest, .. }) = self.state.owned.get(path)
                    && let Some(source_digest) = ids.first().and_then(|id| self.sources.get(id))
                    && source_digest != digest
                {
                    self.install(path, ids, true)?;
                } else if let Some(Owned::Document(digest)) = self.state.owned.get(path)
                    && self
                        .translations
                        .get(path)
                        .is_some_and(|(_, t)| hash(&t.body) != *digest)
                {
                    self.write_translation(path, Some(digest.clone()));
                } else if self.hooks_changed(path, ids) {
                    self.reconcile_servers(path);
                } else {
                    self.plan.changes.push(format!("Keep · {}", path.display()));
                }
                continue;
            }

            if ids.iter().all(|id| {
                id.starts_with("mcp:")
                    || (id.starts_with("hook:") && crate::hooks::patched(self.harness))
            }) {
                self.reconcile_servers(path);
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
            if let Some(receipt) = self.state.owned.get(path) {
                let claims = if !shared {
                    OtherClaims::None
                } else if others.any(|set| ids.is_subset(set)) {
                    OtherClaims::Covering
                } else {
                    OtherClaims::Conflicting
                };
                self.reconcile_owned(path, receipt, enable, claims);
            } else {
                self.reconcile_unowned(path, ids, enable, shared)?;
            }
        }
        Ok(())
    }

    /// Whether a hook's source changed since RigRune wrote its entries.
    fn hooks_changed(&self, path: &Path, ids: &BTreeSet<String>) -> bool {
        let (Some(Owned::Hooks { entries, .. }) | Some(Owned::Patch { hooks: entries, .. })) =
            self.state.owned.get(path)
        else {
            return false;
        };
        ids.iter().filter(|id| id.starts_with("hook:")).any(|id| {
            self.inventory
                .items
                .iter()
                .find(|item| &item.id == id)
                .and_then(|item| crate::hooks::render_item(item, self.harness).ok())
                .is_some_and(|rendered| entries.get(id) != Some(&rendered.entries))
        })
    }

    fn reconcile_servers(&mut self, path: &Path) {
        let claims = self
            .plan
            .next
            .iter()
            .filter_map(|a| a.claims.get(path))
            .flatten()
            .collect();
        match crate::mcp::reconcile(
            path,
            self.harness,
            self.state.owned.get(path),
            claims,
            &crate::mcp::shared::Render {
                inventory: self.inventory,
                registry: &self.state.sharing,
                change: None,
                restore: None,
                replacing: self
                    .replacing_servers
                    .get(path)
                    .cloned()
                    .unwrap_or_default(),
            },
        ) {
            Ok(change) => {
                self.fingerprint.extend(change.fingerprints);
                self.plan.changes.push(change.message);
                if let Some(op) = change.op {
                    self.plan.operations.push(op)
                }
            }
            Err(e) => self
                .plan
                .blocked
                .push(format!("{} · {}", path.display(), e)),
        }
    }

    fn reconcile_owned(&mut self, path: &Path, receipt: &Owned, enable: bool, claims: OtherClaims) {
        if !matches_receipt(path, receipt) {
            self.plan
                .blocked
                .push(format!("Changed outside RigRune · {}", path.display()));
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
            OtherClaims::None => {
                self.plan.changes.push(format!(
                    "Remove · {}. A backup stays in History",
                    path.display()
                ));
                self.plan
                    .operations
                    .push(Operation::Remove(path.to_owned()));
            }
        }
    }

    fn reconcile_unowned(
        &mut self,
        path: &Path,
        ids: &BTreeSet<String>,
        enable: bool,
        shared: bool,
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
            ensure!(path.canonicalize()? == item.path, "Skill link changed");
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
                    .values()
                    .any(|o| matches!(o, Owned::Link(src) if src == path)),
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
        } else if !enable
            || shared
            || (fs::symlink_metadata(path).is_ok() && !self.replacing.contains_key(path))
        {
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
        let operation = match self.replacing.get(path) {
            Some((before, same)) => {
                let what = match before {
                    Owned::Link(_) if *same => "Replace link to an identical copy",
                    Owned::Link(_) => "Replace link",
                    _ if *same => "Replace identical copy",
                    _ => "Replace",
                };
                self.plan.changes.push(format!(
                    "{what} · {}. The current one stays in History",
                    path.display()
                ));
                Operation::Replace(before.clone(), Box::new(operation))
            }
            None => operation,
        };
        self.plan.operations.push(operation);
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
        // Kiro doesn't load a linked file from its steering folder.
        let physical = item.kind == instructions::KIND && self.harness == "Kiro" && !self.project;
        if refresh_copy || physical || self.state.catalog.copy_deployments {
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
            self.plan.changes.push(format!(
                "Live link · {} → {}",
                path.display(),
                source.display()
            ));
            let target =
                if item.kind == instructions::KIND && self.project && source.starts_with(self.base)
                {
                    instructions::relative(path, source).context("Invalid destination")?
                } else {
                    source.clone()
                };
            self.push(path, Operation::Link(path.to_owned(), target));
        }
        Ok(())
    }
}
