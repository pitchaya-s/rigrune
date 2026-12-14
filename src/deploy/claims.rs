//! Resolve each included resource to its intended destination. External
//! resources left in place become exclusions for subsequent refreshes.
use super::{Assignment, Owned, Planner, files::skill_fingerprint, hash, valid_name};
use crate::inventory::{Resource, read_text};
use anyhow::{Result, ensure};
use std::{collections::BTreeSet, path::PathBuf};

impl Planner<'_> {
    pub(super) fn collect_claims(
        &mut self,
        assignment: &mut Assignment,
        exclude: &BTreeSet<String>,
    ) -> Result<()> {
        ensure!(
            self.state.catalog.groups.contains(&assignment.target.group),
            "Unknown collection"
        );
        let mut exclusions = exclude.clone();
        let resolved = self.state.catalog.resolve(self.inventory)?;
        for id in resolved[&assignment.target.group].keys() {
            if exclude.contains(id) {
                continue;
            }
            let Some(item) = self.inventory.items.iter().find(|i| &i.id == id) else {
                self.plan.blocked.push(format!("Missing source · {id}"));
                continue;
            };
            if !valid_name(&item.name) {
                self.plan
                    .blocked
                    .push(format!("Unsupported name · {}", item.name));
                continue;
            }
            let path = if let Some(server) = &item.server {
                self.server_destination(item, server)?
            } else if item.kind == "Skill" {
                self.skill_destination(item, &mut exclusions)?
            } else {
                self.native_destination(item, &mut exclusions)?
            };
            let Some(path) = path else { continue };
            if !self.project {
                self.state.catalog.check_destination(&path)?;
            }
            assignment
                .claims
                .entry(path)
                .or_default()
                .insert(id.clone());
        }
        assignment.excluded = Some(exclusions);
        if assignment.claims.is_empty() {
            self.plan.blocked.push(
                "No installable members. Disable the assignment to remove all resources.".into(),
            )
        }
        Ok(())
    }

    fn server_destination(
        &mut self,
        item: &Resource,
        server: &serde_json::Value,
    ) -> Result<Option<PathBuf>> {
        let id = &item.id;
        let Some(file) = self.mcp else {
            self.plan
                .blocked
                .push(format!("{} · no MCP writer for this scope", item.name));
            return Ok(None);
        };
        let mut document = self.resolve(file);
        if matches!(self.harness, "OpenCode" | "Kilo Code") {
            let suffix = if file.ends_with(".jsonc") {
                "json"
            } else {
                "jsonc"
            };
            let alternate = document.with_extension(suffix);
            if alternate.try_exists()? {
                if document.try_exists()? {
                    self.plan.blocked.push(format!(
                        "Both {} and {} exist. Resolve overlapping configuration first.",
                        document.display(),
                        alternate.display()
                    ));
                    return Ok(None);
                }
                document = alternate;
            }
        }
        if document == item.path {
            let claimed = matches!(
                self.state.owned.get(&document),
                Some(Owned::Native { entries, .. }) if entries.contains_key(id)
            );
            if !self.adopt && !claimed {
                self.plan.blocked.push(format!(
                    "{} · opt in to manage existing MCP entries",
                    item.name
                ));
                return Ok(None);
            }
            self.plan.changes.push(format!(
                "Manage existing MCP · {} · {}",
                item.name,
                document.display()
            ));
        } else {
            if let Err(error) = crate::mcp::canonical(item) {
                self.plan.blocked.push(format!("{} · {error}", item.name));
                return Ok(None);
            }
            self.fingerprint.push(hash(server.to_string()));
            self.plan.changes.push(format!(
                "MCP · {} from {} · copy to this scope. Review the source before enabling",
                item.name,
                item.path.display()
            ));
        }
        Ok(Some(document))
    }

    fn native_destination(
        &mut self,
        item: &Resource,
        exclusions: &mut BTreeSet<String>,
    ) -> Result<Option<PathBuf>> {
        let Some(path) = crate::native::destination(
            &self.state.catalog,
            item.kind,
            self.harness,
            self.base,
            self.project,
            &item.name,
        ) else {
            self.plan.blocked.push(format!(
                "{} · edit this resource in its native file",
                item.name
            ));
            return Ok(None);
        };
        if !item.readers.contains(&self.harness) {
            self.plan
                .blocked
                .push(format!("{} · incompatible native format", item.name));
            return Ok(None);
        }
        if path == item.path {
            exclusions.insert(item.id.clone());
            self.plan
                .changes
                .push(format!("Already external · {}", path.display()));
            return Ok(None);
        }
        self.sources
            .insert(item.id.clone(), hash(read_text(&item.path)?));
        Ok(Some(path))
    }

    fn skill_destination(
        &mut self,
        item: &Resource,
        exclusions: &mut BTreeSet<String>,
    ) -> Result<Option<PathBuf>> {
        let path = self.resolve(self.skills).join(&item.name);
        let external_link = item.links.contains(&path) && !self.state.owned.contains_key(&path);
        if (path == item.path || external_link) && !self.adopt {
            exclusions.insert(item.id.clone());
            self.plan.changes.push(format!(
                "Already external · {} stays in place",
                path.display()
            ));
            return Ok(None);
        }
        if path == item.path && !item.links.is_empty() {
            self.plan.blocked.push(format!(
                "Other installations link to {}. Moving it would break those links.",
                path.display()
            ));
            return Ok(None);
        }
        match skill_fingerprint(&item.path) {
            Ok(digest) => {
                self.sources.insert(item.id.clone(), digest);
            }
            Err(e) => {
                self.plan.blocked.push(format!("{} · {e}", item.name));
                return Ok(None);
            }
        }
        Ok(Some(path))
    }
}
