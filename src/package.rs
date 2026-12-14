//! Portable collection format, validation, export and installation.
mod comparison;
pub(crate) mod discovery;
mod imports;
mod merge;

pub(crate) use comparison::digests;
pub(crate) use imports::{Imported, record, update};
pub(crate) use merge::merge;

use crate::{
    Catalog, deploy,
    inventory::{Inventory, read_text},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Component, Path},
};

pub type Files = BTreeMap<String, String>;
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Package {
    pub format: u8,
    pub skills: BTreeMap<String, Files>,
    pub servers: BTreeMap<String, Value>,
    #[serde(default)]
    pub tags: BTreeMap<String, BTreeSet<String>>,
    #[serde(default)]
    pub origin: Option<String>,
    #[serde(default)]
    pub paths: BTreeSet<String>,
}

fn safe_part(part: &str) -> bool {
    !part.is_empty()
        && !part.starts_with('.')
        && part.len() <= 200
        && part.chars().all(|c| !c.is_control() && c != '\\')
        && !matches!(
            part,
            "id_rsa" | "id_ed25519" | "credentials.json" | "auth.json"
        )
        && ![".env", ".key", ".pem", ".p12"]
            .iter()
            .any(|e| part.ends_with(e))
}

pub fn safe_path(path: &str) -> bool {
    path.len() < 1024
        && path.split('/').count() <= 16
        && path.split('/').all(safe_part)
        && Path::new(path)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

pub fn collect(root: &Path, rel: &Path, files: &mut Files, limit: &mut usize) -> Result<()> {
    for e in fs::read_dir(root.join(rel))? {
        let e = e?;
        let file = rel.join(e.file_name());
        let key = file.to_str().context("Non UTF-8 filename")?;
        ensure!(
            safe_path(key),
            "Hidden or unsafe file in skill. Review its contents before export."
        );
        let ty = e.file_type()?;
        if ty.is_dir() {
            collect(root, &file, files, limit)?
        } else {
            ensure!(
                ty.is_file() && files.len() < 512,
                "Only regular skill files are portable"
            );
            let text = read_text(&e.path())
                .context("Only UTF-8 resources under 2 MB per file can be shared")?;
            *limit = limit
                .checked_sub(text.len() + key.len())
                .context("Bundle exceeds 6 MiB")?;
            files.insert(key.into(), text);
        }
    }
    Ok(())
}

impl Package {
    pub fn check(&self) -> Result<String> {
        ensure!(self.format == 1, "Unknown collection format");
        let count = self.skills.len() + self.servers.len();
        ensure!(
            (1..=500).contains(&count),
            "Select between 1 and 500 resources"
        );
        for (name, files) in &self.skills {
            ensure!(
                deploy::valid_name(name) && files.contains_key("SKILL.md") && files.len() <= 512,
                "Invalid skill folder or missing SKILL.md"
            );
            for (path, body) in files {
                ensure!(
                    safe_path(path) && body.len() <= 2_000_000 && !body.contains('\0'),
                    "Invalid path or binary content"
                );
            }
        }
        for (name, server) in &self.servers {
            ensure!(
                deploy::valid_name(name) && deploy::portable(server),
                "Unsupported or sensitive MCP server definition"
            );
        }
        let data = serde_json::to_vec(self)?;
        ensure!(
            data.len() <= 8_000_000,
            "Serialized collection exceeds 8 MB"
        );
        Ok(deploy::hash(data))
    }

    pub fn export(ids: &BTreeSet<String>, inv: &Inventory, catalog: &Catalog) -> Result<Self> {
        let mut pack = Self {
            format: 1,
            ..Default::default()
        };
        let mut limit = 6 * 1024 * 1024;
        for id in ids {
            let item = inv
                .items
                .iter()
                .find(|r| r.id == *id)
                .context("A selected resource disappeared")?;
            if item.server.is_some() {
                let server = crate::mcp::canonical(item)
                    .with_context(|| format!("Cannot share {}", item.name))?;
                ensure!(
                    pack.servers.insert(item.name.clone(), server).is_none(),
                    "Duplicate MCP name"
                );
            } else {
                ensure!(
                    item.kind == "Skill",
                    "Export supports only skills and portable MCP"
                );
                let mut files = Files::new();
                collect(&item.path, Path::new(""), &mut files, &mut limit)?;
                ensure!(
                    pack.skills.insert(item.name.clone(), files).is_none(),
                    "Duplicate skill name"
                );
            }
            if let Some(labels) = catalog.labels.get(id) {
                pack.tags
                    .insert(format!("{}:{}", item.kind, item.name), labels.tags.clone());
            }
        }
        pack.check()?;
        Ok(pack)
    }

    pub fn install(&self, root: &Path, catalog: &mut Catalog, group: &str) -> Result<()> {
        let digest = self.check()?;
        ensure!(
            group.len() <= 180 && group.split('/').all(|s| !s.is_empty() && s == s.trim()),
            "Choose a collection name"
        );
        let store = root.join("bundles");
        fs::create_dir_all(&store)?;
        ensure!(store.canonicalize()? == store, "Linked library folder");
        let dest = store.join(&digest);
        let temp = tempfile::tempdir_in(&store)?;
        let mut output = BTreeMap::new();
        let mut tags = BTreeMap::new();
        for (name, files) in &self.skills {
            for (path, text) in files {
                output.insert(format!("{name}/{path}"), text.clone());
            }
            tags.insert(
                dest.join(name).to_string_lossy().to_string(),
                format!("Skill:{name}"),
            );
        }
        if !self.servers.is_empty() {
            output.insert(
                ".mcp.json".into(),
                serde_json::to_string_pretty(&json!({"mcpServers":self.servers}))?,
            );
            for name in self.servers.keys() {
                tags.insert(
                    format!("mcp:{}/.mcp.json#{name}", dest.display()),
                    format!("MCP:{name}"),
                );
            }
        }
        if dest.try_exists()? {
            let expected = output
                .iter()
                .map(|(key, text)| (key.clone(), deploy::hash(text)))
                .collect::<BTreeMap<_, _>>();
            ensure!(
                imports::manifest(&dest)? == expected,
                "Local edits conflict with this revision. Export the edits first."
            );
        } else {
            for (path, text) in &output {
                let file = temp.path().join(path);
                fs::create_dir_all(file.parent().unwrap())?;
                let mut handle = fs::File::create_new(file)?;
                handle.write_all(text.as_bytes())?;
                handle.sync_all()?;
            }
            fs::rename(temp.path(), &dest)?;
        }
        catalog.sources.insert(dest.clone());
        if let Some(origin) = &self.origin {
            ensure!(origin.len() < 400, "Invalid source");
            catalog.origins.insert(dest, origin.clone());
        }
        catalog.add_group(group);
        for (id, key) in tags {
            let meta = catalog.labels.entry(id).or_default();
            meta.groups.insert(group.into());
            if let Some(tags) = self.tags.get(&key) {
                meta.tags.extend(tags.iter().cloned())
            }
        }
        Ok(())
    }
}

#[test]
fn reject_unsafe_paths() {
    for name in [
        "/etc/passwd",
        "..",
        "scripts/../x",
        "assets/.env",
        "secrets/key.pem",
        "a//b",
        "foo\\bar",
    ] {
        assert!(!safe_path(name))
    }
    assert!(safe_path("references/data.md"));
}
