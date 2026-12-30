//! Resolve each included resource to its intended destination. External
//! resources left in place become exclusions for subsequent refreshes.
use super::{
    Assignment, Owned, Planner, content_key, files::skill_fingerprint, hash, matches_receipt,
    reconcile::readable, valid_name,
};
use crate::{
    inventory::{Resource, links, read_text},
    native::{instructions, translate},
};
use anyhow::{Result, ensure};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

impl Planner<'_> {
    fn skips_import(&self, owner: &str, kind: &str) -> bool {
        self.inventory.imports.skips(self.harness, owner, kind)
            || (self.isolating_grok
                && matches!(owner, "Claude Code" | "Cursor")
                && matches!(kind, "Command" | "Hook" | "Rule" | "Instructions"))
    }

    /// Whether this harness looks where the item is, as someone can move the
    /// folder of another one.
    fn finds(&self, item: &Resource) -> bool {
        self.state
            .catalog
            .reaches(self.home, &item.path, self.harness)
    }

    pub(super) fn collect_claims(
        &mut self,
        assignment: &mut Assignment,
        exclude: &BTreeSet<String>,
    ) -> Result<bool> {
        ensure!(
            self.state.catalog.groups.contains(&assignment.target.group),
            "Unknown collection {}",
            assignment.target.group
        );
        let mut exclusions = exclude.clone();
        let resolved = self.state.catalog.resolve(self.inventory, self.home)?;
        self.members = resolved[&assignment.target.group]
            .keys()
            .filter(|id| !exclude.contains(*id))
            .cloned()
            .collect();
        // Resources that are deployed keep their place over new namesakes.
        let (active, new): (Vec<String>, Vec<String>) = self
            .members
            .iter()
            .cloned()
            .partition(|id| self.active.contains(id));
        let inventory = self.inventory;
        for id in &[active, new].concat() {
            let Some(item) = inventory.items.iter().find(|i| &i.id == id) else {
                if !self.keep_without_source(id, assignment) {
                    exclusions.insert(id.clone());
                    self.plan.changes.push(format!(
                        "Left out · {} · no longer on this machine",
                        readable(id)
                    ));
                }
                continue;
            };
            if !valid_name(&item.name) {
                self.leave_out(
                    item,
                    "other tools can't load a resource with this name",
                    &mut exclusions,
                );
                continue;
            }
            let path = if let Some(server) = &item.server {
                self.server_destination(item, server, &mut exclusions)?
            } else if item.kind == "Hook" {
                self.hook_destination(item, &mut exclusions)?
            } else if item.kind == "Skill" {
                self.skill_destination(item, &mut exclusions)?
            } else if item.kind == instructions::KIND {
                self.instructions_destination(item, &mut exclusions)?
            } else {
                self.native_destination(item, &mut exclusions)?
            };
            let Some(path) = path else { continue };
            if !self.project {
                self.state.catalog.check_destination(&path)?;
            }
            let patched = item.kind == "Hook" && crate::hooks::patched(self.harness);
            // Servers and hooks share a settings file. Everything else needs
            // the place to itself.
            let shares = item.server.is_some() || patched;
            let claimed = assignment.claims.get(&path);
            let rival = claimed.into_iter().flatten().find_map(|id| {
                let other = inventory.items.iter().find(|i| &i.id == id)?;
                let clash = !shares || (other.kind == "MCP" && item.kind == "MCP");
                (clash && (!shares || other.name == item.name)).then_some(other)
            });
            if let Some(rival) = rival {
                let displaced = self.displaced.take();
                if !self.settle_rival(item, rival, &path, &mut exclusions) {
                    if let Some(translation) = displaced {
                        self.translations.insert(path, translation);
                    }
                    continue;
                }
                if let Some(ids) = assignment.claims.get_mut(&path) {
                    ids.remove(&rival.id);
                }
            }
            if !shares && let Some(other) = self.taken_by(id, &path) {
                let reason = format!("{other} already has another one at {}", path.display());
                self.leave_out(item, &reason, &mut exclusions);
                continue;
            }
            if !shares && !self.settle(item, &path, &mut exclusions)? {
                continue;
            }
            assignment
                .claims
                .entry(path)
                .or_default()
                .insert(id.clone());
        }
        assignment.excluded = Some(exclusions);
        // Never turn a destination with nothing to install into an empty
        // assignment. A batch goes on without it.
        Ok(!assignment.claims.is_empty()
            || !self.covered.is_empty()
            || !self.plan.blocked.is_empty())
    }

    /// The collection that puts another resource at `path`.
    fn taken_by(&self, id: &str, path: &Path) -> Option<&str> {
        let mut others = self.others.iter().filter(|a| a.target != self.target);
        others
            .find(|a| a.claims.get(path).is_some_and(|ids| !ids.contains(id)))
            .map(|a| a.target.group.as_str())
    }

    /// A copy or an entry still works after its source has gone. A link
    /// doesn't, and neither does anything that was changed since.
    fn keep_without_source(&mut self, id: &str, assignment: &mut Assignment) -> bool {
        let mut kept = false;
        for (path, ids) in &self.prior {
            let works = ids.contains(id)
                && self.state.owned.get(path).is_some_and(|receipt| {
                    matches_receipt(path, receipt)
                        && match receipt {
                            Owned::Link(_) => false,
                            Owned::Patch { entries, hooks, .. } => {
                                entries.contains_key(id) || hooks.contains_key(id)
                            }
                            Owned::Native { imports, .. } => imports.contains_key(id),
                            _ => true,
                        }
                });
            if works {
                let claim = assignment.claims.entry(path.clone()).or_default();
                claim.insert(id.to_owned());
                self.plan.changes.push(format!(
                    "Source missing · {} stays as deployed and can't be updated",
                    readable(id)
                ));
                kept = true;
            }
        }
        kept
    }

    fn server_destination(
        &mut self,
        item: &Resource,
        server: &serde_json::Value,
        exclusions: &mut BTreeSet<String>,
    ) -> Result<Option<PathBuf>> {
        let id = &item.id;
        let Some(file) = self.mcp else {
            let scope = if self.project { "project" } else { "home" };
            let reason = format!("{} has no {scope} MCP settings", self.harness);
            return Ok(self.leave_out(item, &reason, exclusions));
        };
        let mut document = self.resolve(file);
        if matches!(self.harness, "OpenCode" | "Kilo Code") {
            let suffix = if file.ends_with(".jsonc") {
                "json"
            } else {
                "jsonc"
            };
            let mut alternate = document.with_extension(suffix);
            let rules =
                |path: &Path| matches!(self.state.owned.get(path), Some(Owned::Hooks { .. }));
            if rules(&document) {
                std::mem::swap(&mut document, &mut alternate);
            }
            let ours = |path: &Path| self.prior.get(path).is_some_and(|ids| ids.contains(id));
            if !ours(&document) && alternate.try_exists()? {
                // The harness reads both files. A name in the .jsonc one wins.
                let named = self.inventory.items.iter().find(|other| {
                    other.kind == "MCP" && other.path == alternate && other.name == item.name
                });
                // OpenCode's skill isolation lives in one of them. Keep its
                // receipt independent so an MCP update can't retire the deny rules.
                if !rules(&alternate) {
                    let servers = |path| {
                        crate::inventory::parse_config(path)
                            .is_ok_and(|settings| settings.get("mcp").is_some())
                    };
                    if named.is_some()
                        || ours(&alternate)
                        || !document.try_exists()?
                        || servers(&alternate) && !servers(&document)
                    {
                        document = alternate;
                    }
                } else if let Some(other) = named {
                    if other.id == *id || content_key(other)? == content_key(item)? {
                        exclusions.insert(id.clone());
                        self.plan.changes.push(format!(
                            "Already there · {} is the same in {}",
                            item.name,
                            alternate.display()
                        ));
                        return Ok(None);
                    }
                    let reason = format!(
                        "{} already has a server with this name, and also holds RigRune's skill rules. Rename one of the servers",
                        alternate.display()
                    );
                    return Ok(self.leave_out(item, &reason, exclusions));
                }
            }
        }
        let claimed = matches!(
            self.state.owned.get(&document),
            Some(Owned::Native { entries, .. }) if entries.contains_key(id)
        );
        if document == item.path && !self.adopt && !claimed {
            exclusions.insert(id.clone());
            self.plan.changes.push(format!(
                "Already there · {} stays in {}",
                item.name,
                document.display()
            ));
            return Ok(None);
        }
        if document != item.path && !self.settle_server(item, server, &document, exclusions) {
            return Ok(None);
        }
        let mut shared = None;
        if let Some(s) = crate::mcp::shared::lookup(&self.state.sharing, id) {
            if document == item.path && s.standalone(id) {
                exclusions.insert(id.clone());
                self.plan.changes.push(format!(
                    "Already there · {} in {} uses the shared server",
                    item.name,
                    document.display()
                ));
                return Ok(None);
            }
            if let Err(e) = s.config() {
                return Ok(self.leave_out(item, &e.to_string(), exclusions));
            }
            shared = Some(s.mode);
        }
        if document == item.path {
            self.plan.changes.push(format!(
                "Manage existing MCP · {} · {}",
                item.name,
                document.display()
            ));
        } else {
            // A shared server deploys as a connection to its shared config.
            if shared.is_none()
                && let Err(error) = crate::mcp::translate(self.harness, item)
            {
                return Ok(self.leave_out(item, &error.to_string(), exclusions));
            }
            let timeouts = crate::mcp::timeouts(item);
            if shared.is_none() && !timeouts.is_empty() {
                self.plan.changes.push(format!(
                    "Not carried over · {} · {}",
                    item.name,
                    timeouts.join(", ")
                ));
            }
            self.fingerprint.push(hash(server.to_string()));
            // Arguments can hold private values, so a review names the file.
            let source = item.path.display();
            let from = match shared {
                None => crate::mcp::environment(self.harness, item)
                    .map_or_else(|| source.to_string(), |names| format!("{source}. {names}")),
                Some(crate::mcp::shared::Mode::Global) => {
                    "its shared config. Harnesses share one process".into()
                }
                Some(_) => "its shared config. Harnesses in a project share one process".into(),
            };
            self.plan
                .changes
                .push(format!("MCP · {} from {from}", item.name));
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
        let reached = reached && self.finds(item);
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
            return self.translated_destination(item, owner, to, exclusions);
        }
        // Link or copy only into a harness that reads the original as it is.
        let same_format = source.is_some() && source == target;
        if matches!(item.kind, "Agent" | "Command" | "Rule")
            && !same_format
            && !readers.contains(&self.harness)
        {
            let reason = format!(
                "{} has no equivalent for {owner} {}s",
                self.harness,
                item.kind.to_lowercase()
            );
            return Ok(self.leave_out(item, &reason, exclusions));
        }
        let Some(path) = crate::native::destination(
            &self.state.catalog,
            item.kind,
            self.harness,
            self.base,
            self.project,
            &item.name,
        ) else {
            return Ok(self.leave_out(item, &self.no_place(item.kind), exclusions));
        };
        let path = self.place(&path);
        let external_link = item.links.contains(&path) && !self.state.owned.contains_key(&path);
        if path == item.path || (external_link && !self.adopt) {
            exclusions.insert(item.id.clone());
            self.plan
                .changes
                .push(format!("Already there · {} stays in place", path.display()));
            return Ok(None);
        }
        self.sources
            .insert(item.id.clone(), hash(read_text(&item.path)?));
        Ok(Some(path))
    }

    fn instructions_destination(
        &mut self,
        item: &Resource,
        exclusions: &mut BTreeSet<String>,
    ) -> Result<Option<PathBuf>> {
        let catalog = &self.state.catalog;
        // The original and links someone made to it, not RigRune's own.
        let places = std::iter::once(&item.path).chain(
            item.links
                .iter()
                .filter(|link| !self.state.owned.contains_key(*link)),
        );
        let mut read = None;
        for place in places {
            for (root, project) in [(self.home, false), (self.base, true)] {
                if project && !self.project {
                    continue;
                }
                let readers = instructions::readers(catalog, root, project, place);
                let Some(&owner) = readers.first() else {
                    continue;
                };
                let leaves = place != &item.path && !item.path.starts_with(root);
                if links::unread(self.harness, item.kind, project, leaves).is_some() {
                    continue;
                }
                // A tool's own home file can still be checked into a project.
                let copy = self.project && !project && owner == self.harness;
                if readers.contains(&self.harness)
                    && !copy
                    && (owner == self.harness || !self.skips_import(owner, item.kind))
                {
                    read = Some(place.clone());
                }
            }
        }
        let Some(path) = instructions::destination(catalog, self.harness, self.base, self.project)
        else {
            if let Some(place) = read {
                return Ok(self.already_read(item, &place, exclusions));
            }
            let reason = format!("{} has no home instructions file", self.harness);
            return Ok(self.leave_out(item, &reason, exclusions));
        };
        let path = self.place(&path);
        // Only these two load the files an instructions file imports.
        let imports = matches!(self.harness, "Claude Code" | "Gemini CLI");
        if read.is_none()
            && imports
            && !self.state.owned.contains_key(&path)
            && instructions::imports_file(&path, &item.path)
        {
            read = Some(path.clone());
        }
        if let Some(place) = read {
            return Ok(self.already_read(item, &place, exclusions));
        }
        let text = read_text(&item.path)?;
        if !imports && let Some(import) = instructions::imports(&text).first() {
            self.plan.changes.push(format!(
                "Check imports · {} may show @{import} as plain text instead of loading the file",
                self.harness
            ));
        }
        let mut readers = instructions::readers(catalog, self.base, self.project, &path);
        if readers.len() > 1 {
            readers.sort_unstable();
            self.plan.changes.push(format!(
                "Possible readers of {} · {}",
                path.strip_prefix(self.base).unwrap_or(&path).display(),
                readers.join(", ")
            ));
        }
        self.sources.insert(item.id.clone(), hash(text));
        Ok(Some(path))
    }

    fn already_read(
        &mut self,
        item: &Resource,
        place: &std::path::Path,
        exclusions: &mut BTreeSet<String>,
    ) -> Option<PathBuf> {
        exclusions.insert(item.id.clone());
        self.plan.changes.push(format!(
            "Already read · {} uses {} where it is",
            self.harness,
            place.display()
        ));
        None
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
            && self.finds(item)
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
            Err(reason) => return Ok(self.leave_out(item, &reason.to_string(), exclusions)),
        };
        if item.hook.is_none() {
            let reason = format!("only {} runs this hook", crate::native::owner(item));
            return Ok(self.leave_out(item, &reason, exclusions));
        }
        let rendered = match crate::hooks::render_item(item, self.harness) {
            Ok(rendered) => rendered,
            Err(error) => return Ok(self.leave_out(item, &error.to_string(), exclusions)),
        };
        let path = match &destination {
            crate::hooks::Destination::Patch(path) => path.clone(),
            crate::hooks::Destination::File(path) => self.place(path),
        };
        if path == item.path {
            exclusions.insert(item.id.clone());
            self.plan
                .changes
                .push(format!("Already there · {} stays in place", path.display()));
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
                self.displaced = self.translations.insert(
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
        exclusions: &mut BTreeSet<String>,
    ) -> Result<Option<PathBuf>> {
        let text = read_text(&item.path)?;
        let translation = match translate::translate(item.kind, &item.path, &text, owner, to) {
            Ok(translation) => translation,
            Err(error) => return Ok(self.leave_out(item, &error.to_string(), exclusions)),
        };
        let Some(path) = crate::native::destination(
            &self.state.catalog,
            item.kind,
            self.harness,
            self.base,
            self.project,
            &translation.file,
        ) else {
            return Ok(self.leave_out(item, &self.no_place(item.kind), exclusions));
        };
        let path = self.place(&path);
        self.sources.insert(item.id.clone(), hash(&text));
        self.fingerprint.push(hash(&translation.body));
        self.displaced = self
            .translations
            .insert(path.clone(), (item.path.clone(), translation));
        Ok(Some(path))
    }

    fn skill_destination(
        &mut self,
        item: &Resource,
        exclusions: &mut BTreeSet<String>,
    ) -> Result<Option<PathBuf>> {
        let path = self.place(&self.resolve(self.skills).join(&item.name));
        let external_link = item.links.contains(&path) && !self.state.owned.contains_key(&path);
        if (path == item.path || external_link) && !self.adopt {
            exclusions.insert(item.id.clone());
            self.plan
                .changes
                .push(format!("Already there · {} stays in place", path.display()));
            return Ok(None);
        }
        // The harness already reads this skill from a shared folder, such as
        // `.agents/skills`. A second copy would load it twice.
        if let Some((by, found)) = super::coverage::provider(
            &self.state.catalog,
            &self.shared,
            &self.state.owned,
            self.others,
            &self.target,
            item,
        ) {
            self.covered.insert(item.id.clone());
            let mut line = format!(
                "Already read · {} reads {} from {}",
                self.harness,
                item.name,
                found.parent().unwrap_or(&found).display()
            );
            if by != super::coverage::AGENTS {
                line += &format!(" ({by})");
            }
            self.plan.changes.push(line);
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
            Err(e) => return Ok(self.leave_out(item, &e.to_string(), exclusions)),
        }
        Ok(Some(path))
    }
}
