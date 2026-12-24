//! The skill that teaches agents to use RigRune. It comes with the program,
//! so it always describes the version that is installed.
use super::Session;
use crate::package::{self, Package};
use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::path::PathBuf;

const TEXT: &str = include_str!("../../skills/rigrune/SKILL.md");
const NAME: &str = "rigrune";
/// Where the library says it's from, and the collection it starts in.
const ORIGIN: &str = "RigRune";

impl Session<'_> {
    /// The library folder that has the skill.
    fn guide_source(&self) -> Option<PathBuf> {
        let state = &self.store.state;
        let mut imports = state.imported.iter().filter(|(path, import)| {
            import.origin.as_deref() == Some(ORIGIN) && state.catalog.sources.contains(*path)
        });
        imports.next().map(|(path, _)| path.clone())
    }

    fn guide_group(&self, source: &std::path::Path) -> Option<String> {
        let id = package::contents::installed_id(source, "Skill", NAME);
        let labels = self.store.state.catalog.labels.get(&id)?;
        let own = labels.groups.get(ORIGIN);
        own.or(labels.groups.first()).cloned()
    }

    /// Whether the library has the skill, for the app and the CLI.
    pub(super) fn guide(&self) -> Value {
        let state = &self.store.state;
        let source = self.guide_source();
        let text = source.as_ref().map(|source| {
            let file = source.join(NAME).join("SKILL.md");
            std::fs::read_to_string(file).unwrap_or_default()
        });
        let harnesses = crate::inventory::harnesses().into_iter().map(|h| h.name);
        let ready =
            harnesses.filter(|h| crate::permissions::ready(&self.library.home, &state.catalog, h));
        json!({
            "status": match text {
                None => "missing",
                Some(text) if text == TEXT => "current",
                Some(_) => "outdated",
            },
            "group": source.and_then(|source| self.guide_group(&source)),
            "ready": ready.collect::<Vec<_>>(),
        })
    }

    /// Put this version of the skill in the library, in a collection.
    pub(super) fn teach(&mut self) -> Result<()> {
        let root = &self.library.root;
        let mut pack = Package::default();
        pack.format = 1;
        pack.origin = Some(ORIGIN.into());
        let files = [("SKILL.md".to_owned(), TEXT.to_owned())].into();
        pack.skills.insert(NAME.into(), files);
        match self.guide_source() {
            Some(source) => package::update(root, &source, pack, &mut self.store.state).context(
                "The rigrune skill was changed. Delete it from the library to get the current one",
            )?,
            None => _ = package::record(root, &pack, ORIGIN, &mut self.store.state)?,
        }
        let source = self.guide_source().context("Unknown import")?;
        if self.guide_group(&source).is_none() {
            let catalog = &mut self.store.state.catalog;
            catalog.add_group(ORIGIN);
            let id = package::contents::installed_id(&source, "Skill", NAME);
            let labels = catalog.labels.entry(id).or_default();
            labels.groups.insert(ORIGIN.into());
        }
        Ok(())
    }
}
