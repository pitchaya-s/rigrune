//! `apm.yml`, the project file of Microsoft's Agent Package Manager, and the
//! exact commits in the `apm.lock.yaml` beside it. The manifest says what the
//! project asks for. The lock file only says where that is.
use super::Left;
use crate::deploy::valid_name;
use anyhow::{Context, Result, ensure};
use serde_json::{Map, Value, json};
use std::{
    collections::BTreeSet,
    path::{Component, Path, PathBuf},
};

pub const MANIFEST: &str = "apm.yml";
pub const LOCK: &str = "apm.lock.yaml";
/// Where a project keeps resources of its own for APM.
pub const OWN: &str = ".apm";

/// APM's name for each harness first, then its older ones.
const TARGETS: [(&str, &[&str]); 9] = [
    ("Codex", &["codex"]),
    ("Claude Code", &["claude"]),
    ("OpenCode", &["opencode"]),
    ("Cursor", &["cursor"]),
    ("GitHub Copilot", &["copilot", "vscode", "agents"]),
    ("Antigravity", &["antigravity", "agy"]),
    ("Gemini CLI", &["gemini"]),
    ("Kiro", &["kiro"]),
    ("Grok", &["grok-build"]),
];

pub fn target(harness: &str) -> Option<&'static str> {
    let found = TARGETS.iter().find(|(name, _)| *name == harness);
    found.map(|(_, targets)| targets[0])
}

/// A package on GitHub, or a folder or file of the project.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Source {
    /// None for one in the project.
    pub repo: Option<String>,
    /// A commit, a branch or a tag. None stands for the newest commit.
    pub reference: Option<String>,
    pub path: String,
    /// Only these skills. None stands for everything.
    pub skills: Option<BTreeSet<String>>,
}

impl Source {
    /// As the manifest would name it.
    pub fn title(&self) -> String {
        let repo = self.repo.as_deref().unwrap_or_default();
        match (repo, &*self.path) {
            ("", path) => format!("./{path}"),
            (repo, ".") => repo.into(),
            (repo, path) => format!("{repo}/{path}"),
        }
    }

    /// Whether it brings in what is at this path of the same repository.
    pub fn covers(&self, repo: &str, path: &str) -> bool {
        let folder = format!("{}/", self.path);
        let name = path.rsplit('/').next().unwrap_or(path);
        self.repo
            .as_ref()
            .is_some_and(|r| r.eq_ignore_ascii_case(repo))
            && (self.path == "." || self.path == path || path.starts_with(&folder))
            && self
                .skills
                .as_ref()
                .is_none_or(|all| all.contains(name) || all.contains(path))
    }

    fn is(&self, repo: Option<&str>, path: &str) -> bool {
        let same = match (&self.repo, repo) {
            (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
            (a, b) => a.is_none() && b.is_none(),
        };
        same && self.path == path
    }
}

#[derive(Debug, PartialEq)]
pub enum Server {
    /// A name to look up in the MCP registry, and variables to set.
    Listed(String, Map<String, Value>),
    /// In the form the library uses.
    Defined(String, Value),
}

#[derive(Default, Debug)]
pub struct Project {
    pub name: String,
    /// None when the file leaves the choice to each computer.
    pub harnesses: Option<Vec<&'static str>>,
    pub sources: Vec<Source>,
    pub servers: Vec<Server>,
    pub left: Vec<Left>,
    /// Whether the lock file named the packages that packages need.
    pub locked: bool,
}

/// A package that a lock file has the exact commit of.
struct Row<'a> {
    value: &'a Value,
    repo: Option<String>,
    path: String,
}

/// Whether a path on GitHub starts with this repository.
fn same_repo(place: &str, repo: &str) -> bool {
    let mut parts = place.splitn(3, '/');
    let found = (
        parts.next(),
        parts.next().map(|r| r.trim_end_matches(".git")),
    );
    let known = repo.split_once('/');
    known.is_some_and(|(owner, name)| {
        found.0.is_some_and(|o| o.eq_ignore_ascii_case(owner))
            && found.1.is_some_and(|r| r.eq_ignore_ascii_case(name))
    })
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}

fn yaml(text: &str, name: &str) -> Result<Value> {
    let value: Value =
        serde_saphyr::from_str(text).map_err(|e| anyhow::anyhow!("Can't read {name}. {e}"))?;
    ensure!(value.is_object(), "{name} has no settings in it");
    Ok(value)
}

pub fn read(manifest: &str, lock: Option<&str>) -> Result<Project> {
    let doc = yaml(manifest, MANIFEST)?;
    let lock = lock.map(|text| yaml(text, LOCK)).transpose()?;
    let mut project = Project {
        name: text(&doc, "name").trim().to_owned(),
        locked: lock.is_some(),
        ..Default::default()
    };
    project.targets(&doc);
    let lock = lock.unwrap_or_default();
    let rows = lock["dependencies"].as_array().into_iter().flatten();
    let rows = rows.filter_map(Row::read).collect::<Vec<_>>();
    for section in ["dependencies", "devDependencies"] {
        let all = &doc[section];
        for entry in all["apm"].as_array().into_iter().flatten() {
            match source(entry, &rows) {
                Ok(source) => project.add(source),
                Err(left) => project.left.push(left),
            }
            project.unused(entry, title(entry));
        }
        for entry in all["mcp"].as_array().into_iter().flatten() {
            match server(entry) {
                Ok(server) => project.servers.push(server),
                Err(left) => project.left.push(left),
            }
            project.unused(entry, title(entry));
        }
        for entry in all["lsp"].as_array().into_iter().flatten() {
            project.left.push(Left::new(
                title(entry),
                "RigRune doesn't set up language servers",
            ));
        }
    }
    // Packages that other packages need. The lock file lists all of them.
    let mut rows = rows
        .iter()
        .filter(|row| row.value["depth"].as_u64().unwrap_or(1) > 1)
        .filter(|row| !project.sources.iter().any(|s| row.names(s)))
        .collect::<Vec<_>>();
    // A lock file that is behind also has what an earlier manifest needed.
    let mut parents = project.sources.iter().filter_map(|s| s.repo.clone());
    let mut parents = parents.by_ref().collect::<BTreeSet<_>>();
    loop {
        let wanted = |row: &&Row| {
            let by = row.value["resolved_by"].as_str();
            let repo = by.and_then(address).map(|(_, place, _)| place);
            let same = |known: &String| repo.as_ref().is_some_and(|r| same_repo(r, known));
            repo.is_none() || parents.iter().any(same)
        };
        let (now, later) = rows.into_iter().partition::<Vec<_>, _>(wanted);
        rows = later;
        if now.is_empty() {
            break;
        }
        for row in now {
            parents.extend(row.repo.clone());
            match row.source() {
                Ok(source) => project.add(source),
                Err(left) => project.left.push(left),
            }
        }
    }
    Ok(project)
}

impl Project {
    fn add(&mut self, source: Source) {
        let same = |s: &&mut Source| s.is(source.repo.as_deref(), &source.path);
        match self.sources.iter_mut().find(same) {
            Some(known) => {
                known.skills = known.skills.take().zip(source.skills).map(|(mut a, b)| {
                    a.extend(b);
                    a
                })
            }
            None => self.sources.push(source),
        }
    }

    fn targets(&mut self, doc: &Value) {
        let list = match (&doc["targets"], &doc["target"]) {
            (Value::Null, old) => old,
            (new, _) => new,
        };
        let names = match list {
            Value::String(all) => all.split(',').map(str::trim).collect::<Vec<_>>(),
            Value::Array(all) => all.iter().filter_map(Value::as_str).collect(),
            _ => vec![],
        };
        if names.is_empty() || names.contains(&"all") {
            return;
        }
        let mut harnesses = vec![];
        for name in names {
            let known = TARGETS.iter().find(|(_, all)| all.contains(&name));
            match known {
                Some((harness, _)) if harnesses.contains(harness) => {}
                Some((harness, _)) => harnesses.push(harness),
                None => self
                    .left
                    .push(Left::new(name, "RigRune doesn't support this harness")),
            }
        }
        self.harnesses = Some(harnesses);
    }

    /// Settings of an entry that RigRune can't follow.
    fn unused(&mut self, entry: &Value, title: String) {
        if entry["targets"].is_array() {
            let names = words(&entry["targets"]);
            self.left.push(Left::note(
                &title,
                format!("It is only for {names}, and RigRune deploys a collection as a whole"),
            ));
        }
        if entry["tools"].is_array() && entry["tools"] != json!(["*"]) {
            self.left.push(Left::note(
                title,
                "Its limit on which tools it offers isn't kept, so it offers all of them",
            ));
        }
    }
}

fn words(list: &Value) -> String {
    let list = list.as_array().into_iter().flatten();
    list.filter_map(Value::as_str)
        .collect::<Vec<_>>()
        .join(", ")
}

/// What to call an entry when it can't be used.
fn title(entry: &Value) -> String {
    let keys = ["git", "id", "name", "path"];
    let name = keys.iter().find_map(|key| entry[*key].as_str());
    let name = entry.as_str().or(name).unwrap_or("An entry");
    match (entry["git"].as_str(), entry["path"].as_str()) {
        (Some(git), Some(path)) => format!("{git}/{path}"),
        _ => name.into(),
    }
}

/// Split an address into its host, the path of the repository and what comes
/// after it, and the branch, tag or commit.
fn address(text: &str) -> Option<(String, String, Option<String>)> {
    let (place, reference) = match text.split_once('#') {
        Some((place, reference)) => (place, Some(reference.to_owned())),
        None => (text, None),
    };
    let remote = ["https://", "http://", "ssh://"]
        .iter()
        .find_map(|scheme| place.strip_prefix(scheme));
    let (host, path) = match (remote, place.strip_prefix("git@")) {
        (Some(rest), _) => rest.split_once('/')?,
        (None, Some(rest)) => rest.split_once(':')?,
        // Accounts on GitHub have no dots in their names, so this is a host.
        (None, None) => match place.split_once('/')? {
            (host, path) if host.contains(['.', ':']) => (host, path),
            _ => ("github.com", place),
        },
    };
    let host = host.rsplit('@').next()?.to_ascii_lowercase();
    let host = host.strip_suffix(":443").unwrap_or(&host).to_owned();
    Some((host, path.trim_matches('/').to_owned(), reference))
}

/// `owner/repo` and the rest of the path, for something on GitHub.
fn github(name: &str, host: &str, path: &str) -> Result<(String, String), Left> {
    if !matches!(host, "github.com" | "www.github.com") {
        let why = format!("It is on {host}, and RigRune only installs from GitHub");
        return Err(Left::new(name, why));
    }
    let mut parts = path.splitn(3, '/');
    let (owner, repo) = (parts.next(), parts.next());
    let repo = repo.map(|repo| repo.strip_suffix(".git").unwrap_or(repo));
    match (owner, repo) {
        (Some(owner), Some(repo)) if valid_name(owner) && valid_name(repo) => Ok((
            format!("{owner}/{repo}"),
            parts.next().unwrap_or(".").to_owned(),
        )),
        _ => Err(Left::new(name, "It doesn't name a repository on GitHub")),
    }
}

/// A path inside the project or a repository, without `.` and `..` parts.
fn inside(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = vec![];
    for part in Path::new(path).components() {
        match part {
            Component::CurDir => {}
            Component::Normal(part) => parts.push(part.to_str()?),
            Component::ParentDir => {
                parts.pop()?;
            }
            _ => return None,
        }
    }
    Some(match parts.is_empty() {
        true => ".".into(),
        false => parts.join("/"),
    })
}

fn local(name: &str, path: &str) -> Result<Source, Left> {
    let path = path.replace('\\', "/");
    let path =
        inside(&path).ok_or_else(|| Left::new(name, "It is in a folder outside the project"))?;
    Ok(Source {
        repo: None,
        reference: None,
        path,
        skills: None,
    })
}

/// Tags are looked up in the lock file. Without one, RigRune doesn't guess.
fn range(reference: &str) -> bool {
    reference.contains(['^', '~', '<', '>', '=', '*', ' ', '|']) || reference.ends_with(".x")
}

fn source(entry: &Value, rows: &[Row]) -> Result<Source, Left> {
    let name = title(entry);
    let left = |why: String| Left::new(&name, why);
    if let Some(market) = entry["marketplace"].as_str() {
        let mut rows = rows.iter();
        let row = rows.find(|row| {
            row.value["discovered_via"] == market
                && row.value["marketplace_plugin_name"] == entry["name"]
        });
        return match row {
            Some(row) => row.source(),
            None => Err(left(format!(
                "It comes from the marketplace {market}. Run apm install once, so that {LOCK} says where it is"
            ))),
        };
    }
    if entry.get("id").is_some() || entry.get("registry").is_some() {
        return Err(left(
            "It comes from an APM registry, and RigRune only installs from GitHub".into(),
        ));
    }
    let git = entry.as_str().or(entry["git"].as_str());
    let path = entry["path"].as_str();
    let start = |text: &str| text.starts_with(['.', '/', '~']);
    let mut source = match (git, path) {
        (Some(path), None) | (None, Some(path)) if start(path) => local(&name, path)?,
        (Some(git), path) => {
            let (host, place, reference) =
                address(git).ok_or_else(|| left("RigRune can't read this address".into()))?;
            let (repo, rest) = github(&name, &host, &place)?;
            let path = path.map_or(rest, str::to_owned);
            Source {
                repo: Some(repo),
                reference: entry["ref"].as_str().map(str::to_owned).or(reference),
                path: inside(&path).ok_or_else(|| left("Its path leaves the repository".into()))?,
                skills: None,
            }
        }
        _ => return Err(left("RigRune can't read this entry".into())),
    };
    if let Some(skills) = entry["skills"].as_array() {
        let names = skills.iter().filter_map(Value::as_str);
        let names = names.map(str::to_owned).collect::<BTreeSet<_>>();
        source.skills = Some(names).filter(|names| !names.contains("*"));
    }
    if let Some(row) = rows.iter().find(|row| row.names(&source))
        && let Some(commit) = row.commit()
        && row.answers(source.reference.as_deref())
    {
        source.reference = Some(commit.into());
    }
    if source.reference.as_deref().is_some_and(range) {
        return Err(left(format!(
            "It asks for a range of versions. Run apm install once, so that {LOCK} has the exact one"
        )));
    }
    Ok(source)
}

impl<'a> Row<'a> {
    fn read(value: &'a Value) -> Option<Self> {
        let repo = text(value, "repo_url");
        let path = value["virtual_path"].as_str().unwrap_or(".");
        if value["source"] == "local" {
            let path = inside(value["local_path"].as_str()?)?;
            return Some(Self {
                value,
                repo: None,
                path,
            });
        }
        let (host, place, _) = address(repo)?;
        let host = value["host"].as_str().unwrap_or(&host).to_owned();
        let repo = match github("", &host, &place) {
            Ok((repo, _)) => repo,
            Err(_) => format!("{host}/{place}"),
        };
        Some(Self {
            value,
            repo: Some(repo),
            path: inside(path)?,
        })
    }

    fn names(&self, source: &Source) -> bool {
        source.is(self.repo.as_deref(), &self.path)
    }

    fn commit(&self) -> Option<&'a str> {
        let commit = self.value["resolved_commit"].as_str()?;
        super::discovery::valid_revision(commit).then_some(commit)
    }

    /// Whether the commit is still the one for this branch, tag or range. The
    /// manifest can be newer than the lock file.
    fn answers(&self, reference: Option<&str>) -> bool {
        let keys = [
            "resolved_ref",
            "constraint",
            "resolved_tag",
            "resolved_commit",
        ];
        reference.is_none_or(|name| keys.iter().any(|key| self.value[*key] == name))
    }

    /// Something only the lock file knows about.
    fn source(&self) -> Result<Source, Left> {
        let name = self.repo.as_deref().unwrap_or(&self.path);
        if self.value["source"] == "registry" {
            return Err(Left::new(
                name,
                "It comes from an APM registry, and RigRune only installs from GitHub",
            ));
        }
        if self.repo.as_ref().is_some_and(|r| r.split('/').count() > 2) {
            let why = "It isn't on GitHub, and RigRune only installs from there";
            return Err(Left::new(name, why));
        }
        let subset = self.value["skill_subset"].as_array();
        let skills = subset.map(|all| {
            let names = all.iter().filter_map(Value::as_str);
            names.map(str::to_owned).collect::<BTreeSet<_>>()
        });
        Ok(Source {
            repo: self.repo.clone(),
            reference: self.commit().map(str::to_owned),
            path: self.path.clone(),
            skills: skills.filter(|names| !names.is_empty()),
        })
    }
}

/// `${env:NAME}` means the same as `${NAME}`.
fn plain(value: &Value) -> Value {
    match value {
        Value::String(text) => json!(text.replace("${env:", "${")),
        Value::Array(all) => all.iter().map(plain).collect(),
        Value::Object(map) => map.iter().map(|(k, v)| (k.clone(), plain(v))).collect(),
        // Ports and switches are often written without quotes.
        Value::Number(n) => json!(n.to_string()),
        Value::Bool(b) => json!(b.to_string()),
        other => other.clone(),
    }
}

fn server(entry: &Value) -> Result<Server, Left> {
    let name = title(entry);
    let left = |why: &str| Left::new(&name, why);
    if let Some(name) = entry.as_str() {
        return Ok(Server::Listed(name.into(), Map::new()));
    }
    let map = |key: &str| {
        let map = plain(&entry[key]).as_object().cloned();
        map.filter(|map| !map.is_empty())
    };
    if entry["registry"] != false {
        if entry["registry"].is_string() {
            return Err(left(
                "It comes from a private registry. Add it with rigrune mcp add",
            ));
        }
        return Ok(Server::Listed(name, map("env").unwrap_or_default()));
    }
    let mut config = match text(entry, "transport") {
        "stdio" => {
            let command = entry["command"].as_str();
            let command = command.ok_or_else(|| left("It has no command"))?;
            let mut config = json!({"command": command});
            if entry["args"].as_array().is_some_and(|a| !a.is_empty()) {
                config["args"] = plain(&entry["args"]);
            }
            config
        }
        "http" | "streamable-http" => {
            let url = entry["url"]
                .as_str()
                .ok_or_else(|| left("It has no address"))?;
            json!({"type": "http", "url": url})
        }
        "sse" => {
            return Err(left(
                "It uses SSE, an older connection that RigRune doesn't deploy",
            ));
        }
        _ => return Err(left("It doesn't say how to connect")),
    };
    let key = match config.get("url") {
        Some(_) => "headers",
        None => "env",
    };
    if let Some(values) = map(key) {
        config[key] = Value::Object(values);
    }
    Ok(Server::Defined(name, config))
}

/// A string as YAML writes it. JSON strings are YAML too.
fn quoted(text: &str) -> String {
    const WORDS: [&str; 9] = ["true", "false", "yes", "no", "on", "off", "null", "y", "n"];
    let plain = text.starts_with(|c: char| c.is_ascii_alphabetic())
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c))
        && !WORDS.contains(&&*text.to_ascii_lowercase());
    match plain {
        true => text.into(),
        false => json!(text).to_string(),
    }
}

/// The order people write these settings in. Others follow by name.
const ORDER: [&str; 11] = [
    "name",
    "git",
    "path",
    "ref",
    "registry",
    "transport",
    "command",
    "args",
    "url",
    "headers",
    "env",
];

/// A value as YAML, after a key or a dash. `pad` is the indent of what is
/// inside it.
fn emit(out: &mut String, value: &Value, pad: usize, dash: bool) {
    let indent = " ".repeat(pad);
    match value {
        Value::Object(map) if !map.is_empty() => {
            let place = |key: &str| ORDER.iter().position(|k| *k == key).unwrap_or(ORDER.len());
            let mut keys = map.keys().collect::<Vec<_>>();
            keys.sort_by_key(|key| place(key));
            for (i, key) in keys.into_iter().enumerate() {
                match (i, dash) {
                    (0, true) => out.push(' '),
                    (0, false) => {
                        out.push('\n');
                        out.push_str(&indent);
                    }
                    _ => out.push_str(&indent),
                }
                out.push_str(&format!("{}:", quoted(key)));
                emit(out, &map[key], pad + 2, false);
            }
        }
        Value::Array(all) if !all.is_empty() => {
            out.push('\n');
            for item in all {
                out.push_str(&format!("{indent}-"));
                emit(out, item, pad + 2, true);
            }
        }
        Value::String(text) => out.push_str(&format!(" {}\n", quoted(text))),
        other => out.push_str(&format!(" {other}\n")),
    }
}

/// A package of the manifest as it is, and what it stands for if RigRune can
/// tell.
pub struct Entry {
    pub value: Value,
    pub source: Option<Source>,
}

impl Entry {
    pub fn title(&self) -> String {
        title(&self.value)
    }
}

/// The packages and servers that a manifest lists for everyone.
pub fn entries(manifest: &str, lock: Option<&str>) -> Result<(Vec<Entry>, Vec<Entry>)> {
    let doc = yaml(manifest, MANIFEST)?;
    let lock = lock.map(|text| yaml(text, LOCK)).transpose()?;
    let lock = lock.unwrap_or_default();
    let rows = lock["dependencies"].as_array().into_iter().flatten();
    let rows = rows.filter_map(Row::read).collect::<Vec<_>>();
    let list = |key: &str| doc["dependencies"][key].as_array().cloned();
    let packages = list("apm").unwrap_or_default().into_iter();
    let packages = packages.map(|value| Entry {
        source: source(&value, &rows).ok(),
        value,
    });
    let servers = list("mcp").unwrap_or_default().into_iter();
    let servers = servers.map(|value| Entry {
        source: None,
        value,
    });
    Ok((packages.collect(), servers.collect()))
}

/// A package at a commit, as an entry of the manifest.
pub fn package(source: &Source) -> Value {
    let mut entry = json!({"git": source.repo, "ref": source.reference});
    if source.path != "." {
        entry["path"] = json!(source.path);
    }
    entry
}

/// A server in the library's form, as an entry of the manifest.
pub fn defined(name: &str, config: &Value) -> Value {
    let mut entry = config.clone();
    entry["name"] = json!(name);
    entry["registry"] = json!(false);
    let remote = config.get("url").is_some();
    entry["transport"] = json!(if remote { "http" } else { "stdio" });
    if let Some(map) = entry.as_object_mut() {
        map.remove("type");
    }
    entry
}

/// What to change in one list of the dependencies.
#[derive(Default)]
pub struct Change {
    /// Entries that go, by their place in the list.
    pub drop: BTreeSet<usize>,
    pub add: Vec<Value>,
}

impl Change {
    fn is_empty(&self) -> bool {
        self.drop.is_empty() && self.add.is_empty()
    }

    fn apply(&self, list: &Value) -> Value {
        let list = list.as_array().into_iter().flatten().enumerate();
        let kept = list.filter(|(i, _)| !self.drop.contains(i));
        let kept = kept.map(|(_, entry)| entry);
        kept.chain(&self.add).cloned().collect()
    }
}

/// What to write in a manifest.
#[derive(Default)]
pub struct Contents {
    pub name: String,
    pub targets: Vec<&'static str>,
    pub packages: Change,
    pub servers: Change,
    /// Whether the project has resources of its own.
    pub own: bool,
}

impl Contents {
    /// The whole file. In one that is there already, only the dependencies
    /// change, and entries that stay keep their comments.
    pub fn text(&self, old: Option<&str>) -> Result<String> {
        let changes = [("apm", &self.packages), ("mcp", &self.servers)];
        let Some(old) = old else {
            let mut out = format!("name: {}\nversion: 1.0.0\n", quoted(&self.name));
            let mut key = |name: &str, value: &Value| {
                out.push_str(&format!("{name}:"));
                emit(&mut out, value, 2, false);
            };
            if !self.targets.is_empty() {
                key("targets", &json!(self.targets));
            }
            if self.own {
                key("includes", &json!("auto"));
            }
            let mut all = Map::new();
            for (name, change) in changes {
                if !change.add.is_empty() {
                    all.insert(name.into(), json!(change.add));
                }
            }
            if !all.is_empty() {
                key("dependencies", &Value::Object(all));
            }
            return Ok(out);
        };
        if changes.iter().all(|(_, change)| change.is_empty()) {
            return Ok(old.into());
        }
        let mut wanted = yaml(old, MANIFEST)?;
        for (name, change) in changes {
            let list = change.apply(&wanted["dependencies"][name]);
            let there = wanted["dependencies"].get(name).is_some();
            if there || list != json!([]) {
                if !wanted["dependencies"].is_object() {
                    wanted["dependencies"] = json!({});
                }
                wanted["dependencies"][name] = list;
            }
        }
        // Nothing else may differ, however the file is written.
        let right = |text: &String| yaml(text, MANIFEST).is_ok_and(|doc| doc == wanted);
        let edited = changes
            .iter()
            .try_fold(old.to_owned(), |text, (name, change)| {
                spliced(&text, name, change)
            });
        let whole = || {
            let (before, after) = around(old, "dependencies:")?;
            let mut block = "dependencies:".to_owned();
            emit(&mut block, &wanted["dependencies"], 2, false);
            Some(before + &block + &after)
        };
        let found = edited.filter(right).or_else(|| whole().filter(right));
        found.with_context(|| {
            format!("RigRune can't change the dependencies in this {MANIFEST}. Edit it by hand")
        })
    }
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

/// Neither a blank line nor a comment.
fn says(line: &str) -> bool {
    !line.trim().is_empty() && !line.trim_start().starts_with('#')
}

/// What is before and after a setting of the file itself. At the end when the
/// file doesn't have it.
fn around(text: &str, key: &str) -> Option<(String, String)> {
    let lines = text.split_inclusive('\n').collect::<Vec<_>>();
    let Some(start) = lines.iter().position(|line| line.starts_with(key)) else {
        let end = if text.is_empty() || text.ends_with('\n') {
            ""
        } else {
            "\n"
        };
        return Some((format!("{text}{end}"), String::new()));
    };
    let end = section(&lines, start);
    Some((lines[..start].concat(), lines[end..].concat()))
}

/// Where what belongs to the line at `start` ends. Comments and blank lines
/// before the next line belong to that one.
fn section(lines: &[&str], start: usize) -> usize {
    let depth = indent(lines[start]);
    let rest = &lines[start + 1..];
    let list = |line: &str| line.trim_start().starts_with('-');
    let out = |line: &&str| {
        let same = indent(line) == depth && list(line) && !list(lines[start]);
        says(line) && indent(line) <= depth && !same
    };
    let end = rest
        .iter()
        .position(out)
        .map_or(lines.len(), |n| start + 1 + n);
    let last = lines[start..end].iter().rposition(|line| says(line));
    start + 1 + last.unwrap_or(0)
}

/// Change a list under `dependencies` where it is, or None when the file has
/// it in a form that this can't follow.
fn spliced(text: &str, name: &str, change: &Change) -> Option<String> {
    if change.is_empty() {
        return Some(text.into());
    }
    let item = |value: &Value, depth: usize| {
        let mut out = format!("{}-", " ".repeat(depth));
        emit(&mut out, value, depth + 2, true);
        out
    };
    let items = |depth: usize| {
        change
            .add
            .iter()
            .map(|v| item(v, depth))
            .collect::<String>()
    };
    let mut text = text.to_owned();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    let lines = text.split_inclusive('\n').collect::<Vec<_>>();
    let Some(start) = lines.iter().position(|l| l.starts_with("dependencies:")) else {
        return Some(format!("{text}dependencies:\n  {name}:\n{}", items(4)));
    };
    let end = section(&lines, start);
    let inside = start + 1..end;
    let first = lines[inside.clone()].iter().find(|line| says(line));
    let depth = first.map_or(2, |line| indent(line));
    let key = inside.clone().find(|i| {
        let line = lines[*i];
        let rest = line.trim_start().strip_prefix(name);
        indent(line) == depth
            && rest.is_some_and(|rest| rest.strip_prefix(':').is_some_and(|r| !says(r)))
    });
    let Some(key) = key else {
        let list = format!("{}{name}:\n{}", " ".repeat(depth), items(depth + 2));
        return Some(lines[..end].concat() + &list + &lines[end..].concat());
    };
    let end = section(&lines, key);
    let first = (key + 1..end).find(|i| says(lines[*i]))?;
    let depth = indent(lines[first]);
    let dashes = (first..end)
        .filter(|i| indent(lines[*i]) == depth && lines[*i].trim_start().starts_with('-'));
    let gone = dashes
        .enumerate()
        .filter(|(place, _)| change.drop.contains(place))
        .flat_map(|(_, i)| i..section(&lines[..end], i))
        .collect::<BTreeSet<_>>();
    let kept = (0..end).filter(|i| !gone.contains(i)).map(|i| lines[i]);
    let mut out = kept.collect::<String>() + &items(depth);
    let empty = change.add.is_empty() && (first..end).all(|i| gone.contains(&i) || !says(lines[i]));
    if empty {
        // A key without a value isn't a list.
        let head = lines[..key].concat() + &" ".repeat(indent(lines[key])) + name + ": []\n";
        out = head + &lines[key + 1..first].concat();
    }
    Some(out + &lines[end..].concat())
}

/// What the library calls a server that a registry lists, such as
/// `io.github.github/github-mcp-server` or `com.example/mcp`.
pub fn short(name: &str) -> &str {
    let mut parts = name.rsplit('/');
    let short = parts.next().filter(|part| !matches!(*part, "mcp" | ""));
    let owner = parts.next().unwrap_or(name);
    short.unwrap_or_else(|| owner.rsplit('.').next().unwrap_or(owner))
}

/// The folder a project is in, for a path to it or to its file.
pub fn folder(path: &Path) -> Result<PathBuf> {
    let path = match path.file_name() {
        Some(name) if name == MANIFEST => path.parent().unwrap_or(path),
        _ => path,
    };
    ensure!(path.is_dir(), "There is no folder {}", path.display());
    Ok(path.canonicalize()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Take out the first package and add another, and a server.
    fn change(old: &str) -> Result<String> {
        let source = Source {
            repo: Some("new/repo".into()),
            reference: Some("1".repeat(40)),
            path: "skills/new".into(),
            skills: None,
        };
        let contents = Contents {
            packages: Change {
                drop: BTreeSet::from([0]),
                add: vec![package(&source)],
            },
            servers: Change {
                drop: BTreeSet::new(),
                add: vec![defined(
                    "docs",
                    &json!({"command": "docs", "args": ["--port", "80"]}),
                )],
            },
            ..Contents::default()
        };
        contents.text(Some(old))
    }

    #[test]
    fn edits_leave_the_rest_of_a_manifest_alone() {
        let block = "# Ours\nname: shop\ndependencies:\n  # Skills\n  apm:\n  - old/one # goes\n  # Keep this one\n  - old/two   # stays\n  mcp: # Servers\n    - io.github.x/y\n\nscripts:\n  start: \"run: it\" # as it is\n";
        let after = change(block).unwrap();
        let lines = after.lines().collect::<Vec<_>>();
        for line in block.lines().filter(|line| !line.contains("old/one")) {
            assert!(lines.contains(&line), "{line:?} is gone from\n{after}");
        }
        assert!(!after.contains("old/one"));
        // Other ways to write the same.
        let shapes = [
            "name: a\ndependencies: {apm: [old/one, old/two], mcp: []}\nscripts: {a: b}\n",
            "name: a\ndependencies:\n  apm: [old/one,\n    old/two]\n",
            "dependencies:\n    apm:\n        - git: old/one\n          skills:\n            - x\n        - old/two\nname: a",
            "name: a\r\ndependencies:\r\n  apm:\r\n    - old/one\r\n    - old/two\r\n",
            "name: a\ndependencies:\n  apm:\n    - \"old/one\"\n    - |\n      old/two\n",
            "name: a\ndependencies:\n  mcp:\n  apm:\n    - old/one\n",
        ];
        for old in shapes {
            let after = change(old).unwrap();
            let (packages, servers) = entries(&after, None).unwrap();
            let names = packages.iter().map(Entry::title).collect::<Vec<_>>();
            assert!(names.contains(&"new/repo/skills/new".into()), "{after}");
            assert!(!names.contains(&"old/one".into()), "{after}");
            assert_eq!(servers.last().unwrap().title(), "docs", "{after}");
        }
        // Better no edit than two settings with the same name.
        assert!(change("\"dependencies\":\n  \"apm\":\n    - old/one\n").is_err());
    }

    #[test]
    fn locked_commits_count_only_for_what_the_manifest_asks() {
        let (a, b, c) = ("a".repeat(40), "b".repeat(40), "c".repeat(40));
        let lock = format!(
            "dependencies:\n- repo_url: team/base\n  resolved_commit: {a}\n  resolved_ref: main\n- repo_url: team/extra\n  resolved_commit: {b}\n  depth: 2\n  resolved_by: team/base\n- repo_url: team/left\n  resolved_commit: {c}\n  depth: 2\n  resolved_by: team/gone\n"
        );
        let read = |manifest: &str| {
            let project = read(manifest, Some(&lock)).unwrap();
            let all = project.sources.into_iter();
            all.map(|s| (s.repo.unwrap(), s.reference))
                .collect::<Vec<_>>()
        };
        let base = "dependencies:\n  apm:\n  - team/base#main\n";
        assert_eq!(
            read(base),
            [
                ("team/base".into(), Some(a)),
                ("team/extra".into(), Some(b))
            ]
        );
        // The manifest moved on, and the lock file isn't updated yet.
        let newer = read(&base.replace("main", "v2"));
        assert_eq!(newer[0], ("team/base".into(), Some("v2".into())));
    }
}
