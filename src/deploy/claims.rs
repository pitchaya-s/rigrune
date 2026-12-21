//! Resolve each included resource to its intended destination. External
//! resources left in place become exclusions for subsequent refreshes.
use super::{Assignment, Owned, Planner, files::skill_fingerprint, hash, valid_name};
use crate::{
    inventory::{Resource, read_text},
    native::translate,
};
use anyhow::{Result, ensure};
use std::{collections::BTreeSet, path::PathBuf};

impl Planner<'_> {
    fn skips_import(&self, owner: &str, kind: &str) -> bool {
        self.inventory.imports.skips(self.harness, owner, kind)
            || (self.isolating_grok
                && matches!(owner, "Claude Code" | "Cursor")
                && matches!(kind, "Command" | "Hook" | "Rule" | "Instructions"))
    }

    pub(super) fn collect_claims(
        &mut self,
        assignment: &mut Assignment,
        exclude: &BTreeSet<String>,
    ) -> Result<bool> {
        ensure!(
            self.state.catalog.groups.contains(&assignment.target.group),
            "Unknown collection"
        );
        let mut exclusions = exclude.clone();
        let mut skipped_hooks = false;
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
            } else if item.kind == "Hook" {
                let path = self.hook_destination(item, &mut exclusions)?;
                skipped_hooks |= path.is_none() && exclusions.contains(id);
                path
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
        // A hook-only destination in a batch may have nothing to install.
        // Never turn that into an empty assignment.
        if assignment.claims.is_empty() && self.covered == 0 && self.plan.blocked.is_empty() {
            if skipped_hooks {
                return Ok(false);
            }
            self.plan.blocked.push(
                "No installable members. Disable the assignment to remove all resources.".into(),
            )
        }
        Ok(true)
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
            // OpenCode's skill isolation lives in opencode.jsonc. Keep its
            // receipt independent so an MCP update cannot retire the deny rules.
            let isolated = self.harness == "OpenCode"
                && !self.project
                && matches!(self.state.owned.get(&alternate), Some(Owned::Hooks { .. }));
            if isolated {
                let settings = crate::inventory::parse_config(&alternate)?;
                if settings.get("mcp").is_some() {
                    self.plan.blocked.push(format!(
                        "{} contains MCP settings and managed skill rules. Move the MCP settings to {} before deploying.",
                        alternate.display(),document.display()
                    ));
                    return Ok(None);
                }
            } else if alternate.try_exists()? {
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
        if let Some(s) = crate::mcp::shared::lookup(&self.state.sharing, id) {
            if document == item.path && s.standalone(id) {
                self.plan.blocked.push(format!("{} · already managed by consolidation. Switch it to Dedicated before adopting it in a collection.",item.name));
                return Ok(None);
            }
            self.plan.changes.push(format!(
                "Shared MCP · {} · {:?} · tools only · {}s idle",
                item.name, s.mode, s.idle
            ));
            if let Err(e) = s.config() {
                self.plan.blocked.push(format!("{} · {e}", item.name));
                return Ok(None);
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
            // A shared server deploys as a connection to its shared config.
            if crate::mcp::shared::lookup(&self.state.sharing, id).is_none()
                && let Err(error) = crate::mcp::canonical(item)
            {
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
        // Scanned readers include harnesses RigRune deployed to. Only those
        // reading the original itself count. A home file reaches every
        // project, a project file only its own. The owner still gets its
        // copy, so a home file can be checked into a project.
        let owner = crate::native::owner(item);
        let readers = crate::native::native_readers(
            item.kind,
            owner,
            item.scope == "Project",
            item.path.extension().is_some_and(|e| e == "md"),
        );
        let reached = item.scope == "Home" || (self.project && item.path.starts_with(self.base));
        if reached
            && self.harness != owner
            && readers.contains(&self.harness)
            && !self.skips_import(owner, item.kind)
        {
            exclusions.insert(item.id.clone());
            self.plan.changes.push(format!(
                "Already read · {} uses {} where it is",
                self.harness,
                item.path.display()
            ));
            return Ok(None);
        }
        let source = translate::format(item.kind, owner);
        let target = translate::format(item.kind, self.harness);
        if let (Some(from), Some(to)) = (source, target)
            && from != to
        {
            return self.translated_destination(item, owner, to);
        }
        // Link or copy only into a harness that reads the original as it is.
        let same_format = source.is_some() && source == target;
        if matches!(item.kind, "Agent" | "Command" | "Rule" | "Instructions")
            && !same_format
            && !readers.contains(&self.harness)
        {
            self.plan.blocked.push(format!(
                "{} · {} cannot read this format",
                item.name, self.harness
            ));
            return Ok(None);
        }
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

    fn hook_destination(
        &mut self,
        item: &Resource,
        exclusions: &mut BTreeSet<String>,
    ) -> Result<Option<PathBuf>> {
        // A harness that already runs the hook from its file would run a
        // second copy too. A home file reaches every project.
        let reached = item.scope == "Home" || (self.project && item.path.starts_with(self.base));
        if reached
            && crate::hooks::readers(item).contains(&self.harness)
            && !self.skips_import(crate::native::owner(item), "Hook")
        {
            exclusions.insert(item.id.clone());
            self.plan.changes.push(format!(
                "Already read · {} runs {} from {}",
                self.harness,
                item.name,
                item.path.display()
            ));
            return Ok(None);
        }
        let destination = match crate::hooks::destination(
            &self.state.catalog,
            self.harness,
            self.base,
            self.project,
            &item.name,
        ) {
            Ok(destination) => destination,
            Err(reason) => {
                exclusions.insert(item.id.clone());
                self.plan
                    .changes
                    .push(format!("Skip hook · {} · {reason}", item.name));
                return Ok(None);
            }
        };
        if item.hook.is_none() {
            self.plan.blocked.push(format!(
                "{} · only {} runs this hook",
                item.name,
                crate::native::owner(item)
            ));
            return Ok(None);
        }
        let rendered = match crate::hooks::render_item(item, self.harness) {
            Ok(rendered) => rendered,
            Err(error) => {
                self.plan.blocked.push(format!("{} · {error}", item.name));
                return Ok(None);
            }
        };
        let (crate::hooks::Destination::Patch(path) | crate::hooks::Destination::File(path)) =
            &destination;
        let path = path.clone();
        if path == item.path {
            exclusions.insert(item.id.clone());
            self.plan
                .changes
                .push(format!("Already external · {}", path.display()));
            return Ok(None);
        }
        self.plan.changes.push(format!(
            "Hook · {} from {} runs commands for {}. Review the source before enabling",
            item.name,
            item.path.display(),
            self.harness
        ));
        if self.harness == "Claude Code" {
            let readers = if self.project {
                "Cursor and GitHub Copilot CLI"
            } else {
                "Cursor"
            };
            self.plan.changes.push(format!(
                "Also visible · {readers} may run {} from Claude Code settings",
                item.name
            ));
        }
        let trust = match self.harness {
            "Codex" => Some("Codex asks you to trust new or changed hooks in /hooks"),
            "Grok" if self.project => Some("Grok runs project hooks once you trust the folder"),
            _ => None,
        };
        if let Some(trust) = trust
            && !self.plan.changes.iter().any(|c| c == trust)
        {
            self.plan.changes.push(trust.into());
        }
        if !rendered.wider.is_empty() {
            self.plan.changes.push(format!(
                "Wider match · {} · {} runs it on {}",
                item.name,
                self.harness,
                rendered.wider.join(", ")
            ));
        }
        match destination {
            crate::hooks::Destination::Patch(_) => {
                self.fingerprint
                    .push(hash(serde_json::to_vec(&rendered.entries)?));
                if !rendered.dropped.is_empty() {
                    self.plan.changes.push(format!(
                        "Not carried over · {} · {}",
                        item.name,
                        rendered.dropped.join(", ")
                    ));
                }
            }
            crate::hooks::Destination::File(_) => {
                let body = rendered.file.unwrap_or_default();
                self.fingerprint.push(hash(&body));
                self.translations.insert(
                    path.clone(),
                    (
                        item.path.clone(),
                        translate::Translation {
                            file: format!("{}.json", item.name),
                            name: item.name.clone(),
                            body,
                            dropped: rendered.dropped,
                            tool_limits: false,
                        },
                    ),
                );
            }
        }
        Ok(Some(path))
    }

    fn translated_destination(
        &mut self,
        item: &Resource,
        owner: &str,
        to: &str,
    ) -> Result<Option<PathBuf>> {
        let text = read_text(&item.path)?;
        let translation = match translate::translate(item.kind, &item.path, &text, owner, to) {
            Ok(translation) => translation,
            Err(error) => {
                self.plan.blocked.push(format!("{} · {error}", item.name));
                return Ok(None);
            }
        };
        let Some(path) = crate::native::destination(
            &self.state.catalog,
            item.kind,
            self.harness,
            self.base,
            self.project,
            &translation.file,
        ) else {
            self.plan.blocked.push(format!(
                "{} · {} has no folder for this scope",
                item.name, self.harness
            ));
            return Ok(None);
        };
        self.sources.insert(item.id.clone(), hash(&text));
        self.fingerprint.push(hash(&translation.body));
        self.translations
            .insert(path.clone(), (item.path.clone(), translation));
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
        // The harness already reads this skill from a shared folder, such as
        // `.agents/skills`. A second copy would load it twice.
        if let Some((by, found)) = super::coverage::provider(
            &self.shared,
            &self.state.owned,
            self.others,
            &self.target,
            item,
        ) {
            self.covered += 1;
            self.plan.changes.push(format!(
                "Already read · {} reads {} from {} ({by})",
                self.harness,
                item.name,
                found.parent().unwrap_or(&found).display()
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
