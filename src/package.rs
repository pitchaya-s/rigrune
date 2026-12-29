//! Portable collection format, validation, export and installation.
pub(crate) mod abilities;
mod catalogs;
mod comparison;
pub(crate) mod contents;
mod create;
pub(crate) mod directories;
pub(crate) mod discovery;
mod imports;
mod merge;
pub(crate) mod project;
mod registry;
mod replace;

pub(crate) use comparison::{Side, differences as compare, digests};
pub(crate) use create::{Added, Draft, add_servers, create};
pub(crate) use imports::{Imported, differences, follows, place, record, unchanged, update};
pub(crate) use merge::merge;
pub(crate) use project::Setup;
pub(crate) use replace::replace;

use crate::{
    Catalog, deploy,
    inventory::{Inventory, read_text},
    native::instructions,
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Component, Path},
};

pub type Files = BTreeMap<String, String>;
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Package {
    pub format: u8,
    pub skills: BTreeMap<String, Files>,
    // Only populated by a verified GitHub download. Never accept opaque files
    // from portable collection JSON or send them across the desktop/SSH bridge.
    #[serde(skip)]
    assets: BTreeMap<String, Vec<u8>>,
    pub servers: BTreeMap<String, Value>,
    /// Agents and commands in Claude Code's format, by file name. Left out
    /// when empty so older versions still accept the collection.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub agents: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub commands: BTreeMap<String, String>,
    /// Markdown for every session, from the `instructions` folder of a library.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub instructions: BTreeMap<String, String>,
    /// Hooks in Claude Code's format by file name, as in a plugin's `hooks`
    /// folder, and the scripts they run by `NAME/PATH`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub hooks: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub hook_files: BTreeMap<String, String>,
    #[serde(default)]
    pub tags: BTreeMap<String, BTreeSet<String>>,
    #[serde(default)]
    pub origin: Option<String>,
    #[serde(default)]
    pub paths: BTreeSet<String>,
    /// Written on this computer, so a server can start from a full path.
    #[serde(skip)]
    local: bool,
}

/// Several harnesses often have a copy of the same skill, and one is enough.
fn once<T: PartialEq>(
    kept: &mut BTreeMap<String, T>,
    name: &str,
    value: T,
    kinds: &str,
) -> Result<()> {
    ensure!(
        kept.get(name).is_none_or(|other| *other == value),
        "Two different {kinds} here are called {name}, and a shared copy has room for one. Leave one out, or rename it"
    );
    kept.insert(name.into(), value);
    Ok(())
}

impl Package {
    /// Take out what looks like a secret. Says where, for whoever shares it.
    pub fn take_out_secrets(&mut self) -> Vec<Value> {
        let mut found = vec![];
        let mut check = |path: String, text: &mut String| {
            let (safe, lines) = crate::secrets::take_out(text);
            for (line, what) in lines {
                found.push(json!({"path": path, "line": line, "what": what}));
            }
            *text = safe;
        };
        for (name, files) in &mut self.skills {
            for (file, text) in files {
                check(format!("{name}/{file}"), text);
            }
        }
        for (folder, files) in [
            ("agents", &mut self.agents),
            ("commands", &mut self.commands),
            ("instructions", &mut self.instructions),
            ("hooks", &mut self.hooks),
            ("hooks", &mut self.hook_files),
        ] {
            for (name, text) in files {
                check(format!("{folder}/{name}"), text);
            }
        }
        found
    }
}

/// A visible file inside a skill. One that comes from a public repository may
/// have any name, such as `prod.env` with settings or a certificate for tests.
pub fn plain_path(path: &str) -> bool {
    let plain = |part: &str| {
        !part.is_empty()
            && !part.starts_with('.')
            && part.len() <= 200
            && part.chars().all(|c| !c.is_control() && c != '\\')
    };
    path.len() < 1024
        && path.split('/').count() <= 16
        && path.split('/').all(plain)
        && Path::new(path)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

/// One that leaves this computer can't look like it holds a key.
pub fn safe_path(path: &str) -> bool {
    let private = |part: &str| {
        matches!(
            part,
            "id_rsa" | "id_ed25519" | "credentials.json" | "auth.json"
        ) || [".env", ".key", ".pem", ".p12"]
            .iter()
            .any(|e| part.ends_with(e))
    };
    plain_path(path) && !path.split('/').any(private)
}

pub fn collect(root: &Path, rel: &Path, files: &mut Files, limit: &mut usize) -> Result<()> {
    visit_files(root, rel, &mut |key, path| {
        ensure!(
            safe_path(key),
            "{key} may hold a key. Review its contents before export."
        );
        ensure!(files.len() < 512, "Too many files for a portable skill");
        let text =
            read_text(path).context("Only UTF-8 resources under 2 MB per file can be shared")?;
        *limit = limit
            .checked_sub(text.len() + key.len())
            .context("Bundle exceeds 6 MiB")?;
        files.insert(key.into(), text);
        Ok(())
    })
}

/// Every file in a folder, with its path in there.
pub(crate) fn visit_files(
    root: &Path,
    rel: &Path,
    visit: &mut impl FnMut(&str, &Path) -> Result<()>,
) -> Result<()> {
    for e in fs::read_dir(root.join(rel))? {
        let e = e?;
        // Finder leaves one in folders it shows.
        if e.file_name() == ".DS_Store" {
            continue;
        }
        let file = rel.join(e.file_name());
        let key = file.to_str().context("Non UTF-8 filename")?;
        ensure!(
            plain_path(key),
            "Hidden or unsafe file in skill. Review its contents before export."
        );
        let ty = e.file_type()?;
        if ty.is_dir() {
            visit_files(root, &file, visit)?
        } else {
            ensure!(ty.is_file(), "Expected a regular skill file");
            visit(key, &e.path())?;
        }
    }
    Ok(())
}

/// A file a shell or interpreter runs.
fn script(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, ext)| {
        matches!(
            ext,
            "sh" | "bash" | "zsh" | "py" | "js" | "mjs" | "cjs" | "ts" | "rb" | "pl"
        )
    })
}

/// Packages don't record permissions, so tell from the file itself.
pub(crate) fn executable(path: &str, body: &[u8]) -> bool {
    // The second kind is one file that runs in both Windows and a shell, as
    // several Claude Code plugins have.
    script(path) || body.starts_with(b"#!") || path.ends_with(".cmd") && body.starts_with(b": <<")
}

/// An agent, a command or instructions: a valid name ending in `.md`.
fn document_name(name: &str) -> bool {
    deploy::valid_name(name)
        && name
            .strip_suffix(".md")
            .is_some_and(|stem| !stem.is_empty())
}

impl Package {
    /// Markdown files with the kind each is listed under, in the order of
    /// [`crate::native::LIBRARY`].
    fn documents(&self) -> [(&'static str, &BTreeMap<String, String>); 3] {
        [
            ("Agent", &self.agents),
            ("Command", &self.commands),
            (instructions::KIND, &self.instructions),
        ]
    }

    pub fn check(&self) -> Result<String> {
        ensure!(self.format == 1, "Unknown collection format");
        let count = self.skills.len()
            + self.servers.len()
            + self.agents.len()
            + self.commands.len()
            + self.instructions.len()
            + self.hooks.len();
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
                    plain_path(path) && body.len() <= 2_000_000 && !body.contains('\0'),
                    "Invalid path or binary content"
                );
            }
        }
        for (name, server) in &self.servers {
            ensure!(deploy::valid_name(name), "Invalid MCP server name");
            if self.local {
                crate::mcp::deployable(server)
            } else {
                crate::mcp::portable(server)
            }
            .with_context(|| format!("Can't add the MCP server {name}"))?;
        }
        for (kind, documents) in self.documents() {
            for (name, text) in documents {
                ensure!(
                    document_name(name)
                        && !(kind == instructions::KIND && instructions::partial(name))
                        && text.len() <= 2_000_000,
                    "Invalid {} file name",
                    kind.to_lowercase()
                );
                crate::native::translate::inspect(kind, text)
                    .with_context(|| format!("Cannot install {name}"))?;
            }
        }
        for (name, text) in &self.hooks {
            ensure!(
                deploy::valid_name(name)
                    && name.strip_suffix(".json").is_some_and(|s| !s.is_empty())
                    && text.len() <= 2_000_000,
                "Invalid hook file name"
            );
            crate::hooks::parse_library(text).with_context(|| format!("Cannot install {name}"))?;
        }
        for (path, text) in &self.hook_files {
            ensure!(
                safe_path(path)
                    && path
                        .split_once('/')
                        .is_some_and(|(hook, _)| self.hooks.contains_key(&format!("{hook}.json")))
                    && text.len() <= 2_000_000
                    && !text.contains('\0'),
                "Invalid hook script"
            );
        }
        for ((folder, _), (_, documents)) in crate::native::LIBRARY.iter().zip(self.documents()) {
            ensure!(
                !self.skills.contains_key(*folder) || documents.is_empty(),
                "A skill named {folder} cannot be installed with {folder}"
            );
        }
        ensure!(
            !self.skills.contains_key("hooks") || self.hooks.is_empty(),
            "A skill named hooks cannot be installed with hooks"
        );
        let data = serde_json::to_vec(self)?;
        ensure!(
            data.len() <= 8_000_000,
            "Serialized collection exceeds 8 MB"
        );
        if self.assets.is_empty() {
            return Ok(deploy::hash(data));
        }
        let mut hashes = BTreeMap::new();
        for (key, bytes) in &self.assets {
            let (skill, path) = key.split_once('/').context("Invalid asset path")?;
            ensure!(
                plain_path(path)
                    && self
                        .skills
                        .get(skill)
                        .is_some_and(|files| !files.contains_key(path)),
                "Invalid or duplicate asset"
            );
            hashes.insert(key, deploy::hash(bytes));
        }
        Ok(deploy::hash(serde_json::to_vec(&(
            deploy::hash(data),
            hashes,
        ))?))
    }

    pub fn export(ids: &BTreeSet<String>, inv: &Inventory, catalog: &Catalog) -> Result<Self> {
        let mut pack = Self {
            format: 1,
            ..Default::default()
        };
        let mut limit: usize = 6 * 1024 * 1024;
        for id in ids {
            let item = inv
                .items
                .iter()
                .find(|r| r.id == *id)
                .context("A selected resource disappeared")?;
            if item.server.is_some() {
                let mut server = crate::mcp::canonical(item)
                    .with_context(|| format!("Cannot share {}", item.name))?;
                crate::mcp::by_name(&mut server);
                ensure!(
                    crate::mcp::portable(&server).is_ok(),
                    "Cannot share {}. It starts from {}, a path other machines may not have. Add its folder to your PATH first",
                    item.name,
                    server["command"].as_str().unwrap_or_default()
                );
                ensure!(
                    !crate::mcp::personal(&server),
                    "Cannot share {}. Its address looks like one made for you, and anyone who has it could use the server as you",
                    item.name
                );
                once(&mut pack.servers, &item.name, server, "MCP servers")?;
            } else if matches!(item.kind, "Agent" | "Command") {
                ensure!(
                    crate::native::translate::format(item.kind, crate::native::owner(item))
                        == Some("claude")
                        && item.path.extension().is_some_and(|e| e == "md"),
                    "Only agents and commands in Claude Code's format can be shared. {} is not.",
                    item.name
                );
                let text = read_text(&item.path)?;
                limit = limit
                    .checked_sub(text.len())
                    .context("Bundle exceeds 6 MiB")?;
                let documents = if item.kind == "Agent" {
                    &mut pack.agents
                } else {
                    &mut pack.commands
                };
                let kinds = format!("{}s", item.kind.to_lowercase());
                once(documents, &item.name, text, &kinds)?;
            } else if item.kind == instructions::KIND {
                ensure!(
                    item.readers.first() == Some(&crate::native::LIBRARY_READER),
                    "Instructions of a harness or project stay on each computer. To share {}, put a copy in the instructions folder of a source",
                    item.name
                );
                let text = read_text(&item.path)?;
                limit = limit
                    .checked_sub(text.len())
                    .context("Bundle exceeds 6 MiB")?;
                once(&mut pack.instructions, &item.name, text, "instructions")?;
            } else if item.kind == "Hook" {
                let text = crate::hooks::export(item)
                    .with_context(|| format!("Cannot share {}", item.name))?;
                // A library hook keeps its scripts beside it, in hooks/NAME/.
                let scripts = item.path.with_file_name(&item.name);
                if item.readers.first() == Some(&crate::native::LIBRARY_READER) && scripts.is_dir()
                {
                    let mut files = Files::new();
                    collect(&scripts, Path::new(""), &mut files, &mut limit)?;
                    for (path, body) in files {
                        let path = format!("{}/{path}", item.name);
                        once(&mut pack.hook_files, &path, body, "hook scripts")?;
                    }
                }
                limit = limit
                    .checked_sub(text.len())
                    .context("Bundle exceeds 6 MiB")?;
                let file = format!("{}.json", item.name);
                once(&mut pack.hooks, &file, text, "hooks")?;
            } else {
                ensure!(
                    item.kind == "Skill",
                    "Export supports skills, portable MCP servers, agents, commands, instructions and hooks"
                );
                let mut files = Files::new();
                collect(&item.path, Path::new(""), &mut files, &mut limit)?;
                once(&mut pack.skills, &item.name, files, "skills")?;
            }
            if let Some(labels) = catalog.labels.get(id) {
                pack.tags
                    .insert(format!("{}:{}", item.kind, item.name), labels.tags.clone());
            }
        }
        pack.check()?;
        Ok(pack)
    }

    /// Every file as the library stores it, by its path in the import.
    fn files(&self) -> Result<BTreeMap<String, Cow<'_, [u8]>>> {
        fn text(text: &str) -> Cow<'_, [u8]> {
            Cow::Borrowed(text.as_bytes())
        }
        let mut files = self
            .assets
            .iter()
            .map(|(key, data)| (key.clone(), Cow::Borrowed(data.as_slice())))
            .collect::<BTreeMap<_, _>>();
        for (name, skill) in &self.skills {
            files.extend(
                skill
                    .iter()
                    .map(|(path, body)| (format!("{name}/{path}"), text(body))),
            );
        }
        for ((folder, _), (_, documents)) in crate::native::LIBRARY.iter().zip(self.documents()) {
            files.extend(
                documents
                    .iter()
                    .map(|(name, body)| (format!("{folder}/{name}"), text(body))),
            );
        }
        files.extend(
            self.hooks
                .iter()
                .chain(&self.hook_files)
                .map(|(path, body)| (format!("hooks/{path}"), text(body))),
        );
        if !self.servers.is_empty() {
            let servers = serde_json::to_vec_pretty(&json!({"mcpServers":self.servers}))?;
            files.insert(".mcp.json".into(), Cow::Owned(servers));
        }
        Ok(files)
    }

    fn install(
        &self,
        root: &Path,
        catalog: &mut Catalog,
        group: &str,
    ) -> Result<std::path::PathBuf> {
        let digest = self.check()?;
        ensure!(
            group.is_empty()
                || group.len() <= 180 && group.split('/').all(|s| !s.is_empty() && s == s.trim()),
            "Choose a collection name"
        );
        let store = root.join("bundles");
        fs::create_dir_all(&store)?;
        ensure!(store.canonicalize()? == store, "Linked library folder");
        let dest = store.join(&digest);
        let temp = tempfile::tempdir_in(&store)?;
        let output = self.files()?;
        let tags = self
            .entries()
            .into_iter()
            .map(|(kind, name)| {
                let id = contents::installed_id(&dest, kind, &name);
                (id, format!("{kind}:{name}"))
            })
            .collect::<BTreeMap<_, _>>();
        // Installing the same revision again brings back what was deleted from
        // it. Files that changed since are never replaced.
        let present = if dest.try_exists()? {
            let present = imports::manifest(&dest)?;
            ensure!(
                present.iter().all(|(key, hash)| output
                    .get(key)
                    .is_some_and(|text| deploy::hash(text) == *hash)),
                "Local edits conflict with this revision. Export the edits first."
            );
            Some(present)
        } else {
            None
        };
        let new = output
            .iter()
            .filter(|(path, _)| !present.as_ref().is_some_and(|p| p.contains_key(*path)))
            .map(|(path, text)| (temp.path().join(path), path, text))
            .collect::<Vec<_>>();
        for (file, path, text) in &new {
            fs::create_dir_all(file.parent().unwrap())?;
            let mut handle = fs::File::create_new(file)?;
            handle.write_all(text)?;
            // Skills and hooks may run their scripts directly.
            if executable(path, text) {
                use std::os::unix::fs::PermissionsExt;
                handle.set_permissions(fs::Permissions::from_mode(0o755))?;
            }
        }
        deploy::files::flush(&new.iter().map(|(file, ..)| file).collect::<Vec<_>>())?;
        if present.is_none() {
            fs::rename(temp.path(), &dest)?;
        } else {
            for (file, path, _) in &new {
                let place = dest.join(path);
                fs::create_dir_all(place.parent().unwrap())?;
                fs::rename(file, place)?;
            }
        }
        catalog.sources.insert(dest.clone());
        if let Some(origin) = &self.origin {
            ensure!(origin.len() < 400, "Invalid source");
            catalog.origins.insert(dest.clone(), origin.clone());
        }
        if !group.is_empty() {
            catalog.add_group(group);
        }
        for (id, key) in tags {
            let meta = catalog.labels.entry(id).or_default();
            if !group.is_empty() {
                meta.groups.insert(group.into());
            }
            if let Some(tags) = self.tags.get(&key) {
                meta.tags.extend(tags.iter().cloned())
            }
        }
        Ok(dest)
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
