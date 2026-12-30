use super::*;
use crate::{catalog::Labels, deploy::Assignment};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::os::unix::fs::symlink;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};
use tempfile::TempDir;

struct Fixture {
    _tmp: TempDir,
    lib: Library,
    project: PathBuf,
    source: PathBuf,
}
impl Fixture {
    fn new() -> Result<Self> {
        let tmp = tempfile::tempdir()?;
        let home = tmp.path().join("home");
        let project = tmp.path().join("project");
        let source = tmp.path().join("collection");
        for dir in [&home, &project, &source] {
            fs::create_dir(dir)?
        }
        fs::create_dir(source.join("review"))?;
        fs::write(
            source.join("review/SKILL.md"),
            "---\ndescription: Review a patch\n---",
        )?;
        fs::write(
            source.join(".mcp.json"),
            r#"{"mcpServers":{"docs":{"command":"example","args":["private-canary"]}}}"#,
        )?;
        let lib = Library {
            home,
            root: tmp.path().join("state"),
        };
        let mut catalog = Catalog::default();
        catalog.projects.insert(project.clone());
        catalog.sources.insert(source.clone());
        let inv = crate::inventory::scan(&lib.home, &catalog);
        for item in inv.items {
            let mut m = Labels::default();
            m.groups.insert("Work/Review".into());
            if item.kind == "Skill" {
                m.groups.insert("Shared".into());
            }
            catalog.labels.insert(item.id, m);
        }
        catalog
            .groups
            .extend(["Work".into(), "Work/Review".into(), "Shared".into()]);
        lib.execute(Request::Save {
            version: 0,
            catalog,
        })?;
        Ok(Self {
            _tmp: tmp,
            lib,
            source,
            project,
        })
    }
    fn switch(&self, group: &str, enable: bool, review: Option<String>) -> Result<Value> {
        self.lib.execute(Request::Switch {
            minutes: None,
            adopt: false,
            existing: Default::default(),
            exclude: Default::default(),
            target: Target {
                group: group.into(),
                project: Some(self.project.clone()),
                harness: "Claude Code".into(),
            },
            enable,
            review,
        })
    }
    fn apply(&self, group: &str, enable: bool) -> Result<Value> {
        let plan = self.switch(group, enable, None)?;
        assert_eq!(plan["blocked"], json!([]));
        self.switch(group, enable, Some(plan["review"].as_str().unwrap().into()))
    }
}

impl Fixture {
    fn refresh(
        &self,
        group: &str,
        exclude: Option<BTreeSet<String>>,
        review: Option<String>,
    ) -> Result<Value> {
        self.lib.execute(Request::Refresh {
            target: Target {
                group: group.into(),
                harness: "Claude Code".into(),
                project: Some(self.project.clone()),
            },
            exclude,
            review,
            adopt: false,
            existing: Default::default(),
        })
    }

    fn change_catalog(&self, edit: impl FnOnce(&mut Catalog)) -> Result<()> {
        let mut snap = self.lib.execute(Request::Scan)?;
        let mut catalog: Catalog = serde_json::from_value(snap["catalog"].take())?;
        edit(&mut catalog);
        self.lib.execute(Request::Save {
            version: snap["version"].as_u64().unwrap(),
            catalog,
        })?;
        Ok(())
    }
}

mod assignments;
mod batch;
mod cleanup;
mod compat;
mod composition;
mod config;
mod copies;
mod drift;
mod existing;
mod harnesses;
mod hidden;
mod hooks;
mod inventory;
mod links;
mod mcp;
mod memory;
mod merge;
mod packages;
mod permissions;
mod project;
mod recovery;
mod refresh;
mod suggest;
mod sync;
mod translations;
