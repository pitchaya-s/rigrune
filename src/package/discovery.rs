mod bundle;

pub(super) use bundle::{Bundle, github, local};

use crate::deploy::files::{MAX_BYTES, MAX_FILES};
use crate::package::{
    Package,
    abilities::{self, Ability},
    plain_path, safe_path,
};
use anyhow::{Context, Result, ensure};
use flate2::read::GzDecoder;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    path::Path,
    process::{Command, Stdio},
    sync::{Arc, Mutex},
};

/// A GitHub token for API requests, from GH_TOKEN, GITHUB_TOKEN or the
/// GitHub CLI. Without one, GitHub allows only 60 API requests an hour.
fn github_token() -> Option<String> {
    static TOKEN: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    TOKEN
        .get_or_init(|| {
            let valid = |t: &str| {
                (20..=255).contains(&t.len())
                    && t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            };
            for key in ["GH_TOKEN", "GITHUB_TOKEN"] {
                if let Some(t) = std::env::var(key).ok().filter(|t| valid(t.trim())) {
                    return Some(t.trim().to_owned());
                }
            }
            let home = std::path::PathBuf::from(std::env::var_os("HOME")?);
            let gh = crate::library::accounts::binary(&home, "gh")?;
            let out = crate::system::limited(&gh, 1, 4)
                .args(["auth", "token", "--hostname", "github.com"])
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .ok()?;
            let token = String::from_utf8(out.stdout).ok()?;
            (out.status.success() && valid(token.trim())).then(|| token.trim().to_owned())
        })
        .clone()
}

// Renamed repositories redirect from /repos/owner/name to /repositories/id.
// Only retry the same API operation, including the revision and query string.
// Never send the authorization header to a location chosen by a redirect.
fn github_repository_move(from: &str, to: &str) -> bool {
    let Some(operation) = from
        .strip_prefix("https://api.github.com/repos/")
        .and_then(|path| path.splitn(3, '/').nth(2))
    else {
        return false;
    };
    to.strip_prefix("https://api.github.com/repositories/")
        .and_then(|path| path.split_once('/'))
        .is_some_and(|(id, rest)| {
            !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) && rest == operation
        })
}

pub(crate) fn fetch(url: &str, limit: usize) -> Result<Vec<u8>> {
    // The token goes to api.github.com only, through curl's stdin config so
    // it never appears on a command line.
    let token = url
        .starts_with("https://api.github.com/")
        .then(github_token)
        .flatten();
    let mut child = Command::new(crate::system::tool("curl"))
        .args([
            "-q",
            "--fail",
            "--silent",
            "--proto",
            "=https",
            "--connect-timeout",
            "6",
            "--max-time",
            "25",
            "--max-filesize",
            &limit.to_string(),
            "--user-agent",
            "RigRune",
            "--write-out",
            "%{stderr}%{http_code} %{redirect_url}",
            "--config",
            "-",
            "--",
            url,
        ])
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .context("Install curl to browse online sources")?;
    {
        let mut config = child.stdin.take().unwrap();
        if let Some(token) = &token {
            use std::io::Write;
            writeln!(config, "header = \"Authorization: Bearer {token}\"")?;
        }
    }
    let mut stderr = child.stderr.take().unwrap();
    let status = std::thread::spawn(move || {
        let mut metadata = String::new();
        let _ = stderr.read_to_string(&mut metadata);
        metadata
    });
    let mut bytes = Vec::new();
    child
        .stdout
        .take()
        .unwrap()
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    let exit = child.wait()?;
    let metadata = status.join().unwrap_or_default();
    let (code, redirect) = metadata.split_once(' ').unwrap_or_default();
    let code = code.parse::<u16>().unwrap_or(0);
    if bytes.len() > limit || exit.code() == Some(63) {
        anyhow::bail!("The download is larger than {} MB.", limit / 1_000_000);
    }
    if exit.code() == Some(28) {
        anyhow::bail!("Download timed out. Check your connection and retry.");
    }
    if exit.success() && code == 301 && github_repository_move(url, redirect) {
        // The numeric destination can never match the named source above.
        return fetch(redirect, limit);
    }
    if !exit.success() || !(200..=299).contains(&code) {
        let github = url.starts_with("https://api.github.com/");
        anyhow::bail!(match code {
            403 | 429 if github && token.is_none() =>
                "GitHub rate limit reached. Set GH_TOKEN or sign in with the GitHub CLI (gh auth login), then retry.",
            403 | 429 if github => "GitHub rate limit reached. Wait a few minutes and retry.",
            429 => "This source is rate limiting requests. Wait a few minutes and retry.",
            404 => "Not found. Check the repository, path or revision.",
            0 => "Network unavailable or the source did not respond.",
            200..=299 => "Download stopped before the transfer completed. Retry the download.",
            300..=399 => "The source moved. Check the repository or source address.",
            _ => "Download failed. Check the repository, network or source status.",
        });
    }
    Ok(bytes)
}

/// Whether everyone can read this file on GitHub, in the repository and at the
/// commit of `origin`. Nobody signs in for this.
pub(crate) fn public(origin: &str, path: &str) -> bool {
    let Some((repo, revision)) = origin.split_once('@') else {
        return false;
    };
    if cfg!(test) {
        return repo.starts_with("public/");
    }
    let asked = Command::new(crate::system::tool("curl"))
        .args(["-q", "--fail", "--silent", "--head", "--proto", "=https"])
        .args(["--connect-timeout", "6", "--max-time", "25"])
        .args(["--user-agent", "RigRune", "--output", "/dev/null", "--"])
        .arg(raw(repo, revision, path))
        .stdin(Stdio::null())
        .status();
    asked.is_ok_and(|status| status.success())
}

fn raw(repo: &str, revision: &str, path: &str) -> String {
    let path = encode_path(path);
    format!("https://raw.githubusercontent.com/{repo}/{revision}/{path}")
}

fn encode_path(key: &str) -> String {
    key.bytes()
        .map(|c| {
            if c.is_ascii_alphanumeric() || b"/-._".contains(&c) {
                (c as char).to_string()
            } else {
                format!("%{c:02X}")
            }
        })
        .collect::<String>()
}

pub(crate) fn valid_folder(path: &str) -> bool {
    path == "."
        || (path.len() <= 4096
            && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
            && !path.contains('\\')
            && !path.chars().any(char::is_control))
}

fn skill_text(text: Option<&str>) -> Result<&str> {
    let text = text.context("SKILL.md must be UTF-8 text")?;
    // Some directories retain the old SKILL.md as a redirect after a move.
    ensure!(
        !(text.contains("archived copy of this skill")
            && text.contains("not an installable skill")),
        "This listing points to an archived skill. Search for another source."
    );
    Ok(text)
}

pub(crate) fn valid_repo(repo: &str) -> bool {
    repo.split('/').count() == 2 && repo.split('/').all(crate::deploy::valid_name)
}

pub(crate) fn valid_revision(rev: &str) -> bool {
    rev.len() == 40 && rev.bytes().all(|c| c.is_ascii_hexdigit())
}

/// The folders from this one up to the repository and its owner.
fn upward<'a>(path: &'a str, repo: &'a str) -> impl Iterator<Item = &'a str> {
    let parts = path.rsplit('/').chain(repo.rsplit('/'));
    parts.filter(|part| *part != ".")
}

/// What to call the skill in this folder. `skill` alone says nothing, so such
/// a folder takes the name above it.
pub(crate) fn folder(path: &str, repo: &str) -> String {
    let general = |part: &str| matches!(part, "skill" | "skills");
    let own = upward(path, repo).next().unwrap_or_default();
    upward(path, repo)
        .find(|part| !general(part) && (*part == own || !part.starts_with('.')))
        .unwrap_or(own)
        .into()
}

/// Imports from before skills took the name above a `skill` folder still have
/// that folder, and an update goes to the same place.
pub fn keep_names(pack: &mut Package, source: &Path) {
    let Some((repo, _)) = pack.origin.as_deref().and_then(|o| o.split_once('@')) else {
        return;
    };
    for path in &pack.paths {
        let (old, new) = (
            upward(path, repo).next().unwrap_or_default(),
            folder(path, repo),
        );
        if old == new || !source.join(old).join("SKILL.md").is_file() {
            continue;
        }
        let Some(files) = pack.skills.remove(&new) else {
            continue;
        };
        pack.skills.insert(old.into(), files);
        let inside = format!("{new}/");
        for (file, body) in std::mem::take(&mut pack.assets) {
            let file = match file.strip_prefix(&inside) {
                Some(rest) => format!("{old}/{rest}"),
                None => file,
            };
            pack.assets.insert(file, body);
        }
    }
}

/// An agent or command in a repository: a Markdown file in a folder named
/// `agents` or `commands`, or one category below it. This covers `.claude/`,
/// Claude Code plugins and the larger collections. Hooks are JSON files in a
/// `hooks` folder, as in a plugin's `hooks/hooks.json`.
pub(super) fn document_kind(path: &str) -> Option<&'static str> {
    let (dirs, file) = path.rsplit_once('/')?;
    if !crate::deploy::valid_name(file) {
        return None;
    }
    let parents = || dirs.rsplit('/').take(2);
    if let Some(stem) = file.strip_suffix(".json") {
        let config = matches!(
            stem,
            "" | "package" | "package-lock" | "tsconfig" | "jsconfig" | "settings"
        );
        return (!config && parents().any(|dir| dir == "hooks")).then_some("Hook");
    }
    let stem = file.strip_suffix(".md")?.to_ascii_lowercase();
    // What APM calls a command.
    if stem.ends_with(".prompt") && dirs.split('/').any(|dir| dir == ".apm") {
        return parents().any(|dir| dir == "prompts").then_some("Command");
    }
    if matches!(
        stem.as_str(),
        "" | "readme" | "changelog" | "contributing" | "license" | "index" | "claude" | "agents"
    ) {
        return None;
    }
    parents().find_map(|dir| match dir {
        "agents" => Some("Agent"),
        "commands" => Some("Command"),
        _ => None,
    })
}

/// The folder to index for a selection. A single file needs only its own.
fn index_folder(path: &str) -> &str {
    match document_kind(path) {
        Some(_) => path.rsplit_once('/').map_or(".", |(dir, _)| dir),
        None => path,
    }
}

/// The largest file to read from a repository.
const READ_LIMIT: u64 = 2_000_000;
/// The largest file in a skill. Some bring a program or a font.
pub(crate) const FILE_LIMIT: u64 = 32_000_000;

/// A script that comes with a hook.
struct Script {
    /// As the review lists it. The library keeps it at `hooks/NAME/` this.
    name: String,
    file: String,
    /// Where a catalog expects the script, for commands that say so.
    destination: String,
}

/// A path that needs no quotes and stays in its folder.
fn plain(path: &str) -> bool {
    safe_path(path) && crate::hooks::quote(path) == path
}

fn within(folder: &str, path: &str) -> String {
    match folder {
        "." => path.into(),
        _ => format!("{folder}/{path}"),
    }
}

/// The plugin that a file in its `hooks` folder belongs to.
fn plugin_root(path: &str) -> Option<&str> {
    let (dir, _) = path.rsplit_once('/')?;
    match dir {
        "hooks" => Some("."),
        _ => dir.strip_suffix("/hooks"),
    }
}

/// What to call a hook. Every plugin names its file `hooks/hooks.json`, so
/// that one takes the plugin's name.
fn hook_name(path: &str, repo: &str) -> String {
    let file = path.rsplit('/').next().unwrap_or(path);
    let stem = file.trim_end_matches(".json");
    match plugin_root(path).filter(|_| stem == "hooks") {
        Some(root) => folder(root, repo),
        None => stem.into(),
    }
}

/// What the resource at this path is called once it's installed.
pub(super) fn called(kind: &str, path: &str, repo: &str) -> String {
    let file = path.rsplit('/').next().unwrap_or(path);
    match kind {
        "Skill" => folder(path, repo),
        "Hook" => hook_name(path, repo),
        _ => {
            // APM's own folders name them `review.agent.md`.
            let mut ends = [".agent.md", ".prompt.md"].iter();
            let stem = ends.find_map(|end| file.strip_suffix(end));
            let stem = stem.filter(|_| path.split('/').any(|part| part == ".apm"));
            stem.map_or(file.into(), |stem| format!("{stem}.md"))
        }
    }
}

// The fast path holds just a Git tree. An archive supplies the same index
// plus file contents for installation or resolving nonstandard folder names.
#[derive(Clone, Default)]
struct Repository {
    repo: String,
    revision: String,
    paths: BTreeSet<String>,
    files: BTreeMap<String, Option<u64>>,
    contents: BTreeMap<String, Vec<u8>>,
    executables: BTreeSet<String>,
    /// Links to a file in the same repository, and that file.
    links: BTreeMap<String, String>,
}

/// Files an agent could run: executables, scripts and native binaries.
/// Reviewers see these called out before installing a skill.
pub(super) fn runnable(path: &str, executable: bool) -> bool {
    const EXTENSIONS: [&str; 24] = [
        "sh", "bash", "zsh", "fish", "py", "js", "mjs", "cjs", "ts", "mts", "rb", "pl", "php",
        "lua", "ps1", "bat", "cmd", "exe", "so", "dylib", "dll", "bin", "jar", "wasm",
    ];
    const NAMES: [&str; 4] = ["Makefile", "Dockerfile", "package.json", "justfile"];
    let name = path.rsplit('/').next().unwrap_or(path);
    executable
        || NAMES.contains(&name)
        || name
            .rsplit_once('.')
            .is_some_and(|(_, ext)| EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
}

impl Repository {
    fn add(&mut self, path: String, size: Option<u64>) -> Result<()> {
        ensure!(
            path.len() < 4096 && self.files.len() < 40_000,
            "Repository is too large"
        );
        if size.is_some() {
            if path == "SKILL.md" {
                self.paths.insert(".".into());
            } else if let Some(dir) = path.strip_suffix("/SKILL.md") {
                self.paths.insert(dir.into());
            }
        }
        ensure!(self.files.insert(path, size).is_none(), "Duplicate file");
        Ok(())
    }

    // If the recursive index is truncated, GitHub can still return one
    // complete folder. Resolve HEAD first because the folder SHA is a tree,
    // not the commit needed for raw file reads and subsequent updates.
    fn tree(repo: &str, rev: &str, folder: Option<&str>) -> Result<Self> {
        ensure!(
            valid_repo(repo) && (rev == "HEAD" || valid_revision(rev)),
            "Invalid GitHub reference"
        );
        let base = format!("https://api.github.com/repos/{repo}");
        let mut revision = rev.to_owned();
        let mut prefix = String::new();
        let mut reference = revision.clone();
        if let Some(path) = folder {
            ensure!(valid_folder(path) && path != ".", "Invalid skill folder");
            if rev == "HEAD" {
                let commit: Value =
                    serde_json::from_slice(&fetch(&format!("{base}/commits/HEAD"), 3_000_000)?)?;
                revision = commit["sha"].as_str().context("Missing commit")?.to_owned();
                ensure!(valid_revision(&revision), "Invalid GitHub commit");
            }
            reference = format!("{revision}:{}", encode_path(path));
            prefix = format!("{path}/");
        }
        let url = format!("{base}/git/trees/{reference}?recursive=1");
        let doc: Value = serde_json::from_slice(&fetch(&url, 12_000_000)?)?;
        let sha = doc["sha"].as_str().context("Missing Git tree hash")?;
        ensure!(
            valid_revision(sha) && doc["truncated"] == false,
            "Incomplete Git tree"
        );
        if folder.is_none() {
            ensure!(rev == "HEAD" || sha == rev, "Git revision mismatch");
            revision = sha.into();
        }
        let mut tree = Self {
            repo: repo.into(),
            revision,
            ..Default::default()
        };
        for entry in doc["tree"].as_array().context("Missing Git tree")? {
            if entry["type"] == "tree" {
                continue;
            }
            let regular = matches!(entry["mode"].as_str(), Some("100644" | "100755"));
            let path = prefix.clone() + entry["path"].as_str().context("Missing path")?;
            if entry["mode"] == "100755" {
                tree.executables.insert(path.clone());
            }
            tree.add(path, entry["size"].as_u64().filter(|_| regular))?;
        }
        Ok(tree)
    }

    fn unpack(repo: &str, rev: &str, body: &[u8]) -> Result<Self> {
        let mut archive = tar::Archive::new(GzDecoder::new(body).take(96 * 1024 * 1024));
        let mut tree = Self {
            repo: repo.into(),
            ..Default::default()
        };
        let mut remaining = 96u64 * 1024 * 1024;
        let mut links = Vec::new();
        for (i, entry) in archive.entries()?.enumerate() {
            ensure!(i < 40_000, "Repository contains too many files");
            let mut file = entry?;
            let ty = file.header().entry_type();
            if i == 0 && ty.is_pax_global_extensions() {
                // git archive records the resolved commit in the global PAX header.
                for field in file.pax_extensions()?.context("Missing archive metadata")? {
                    let field = field?;
                    if field.key()? == "comment" {
                        tree.revision = field.value()?.to_owned();
                    }
                }
                continue;
            }
            if ty.is_dir() {
                continue;
            }
            let full = file.path()?;
            let (_, rel) = full
                .to_str()
                .context("Unsupported path encoding")?
                .split_once('/')
                .context("Invalid repository path")?;
            let path = rel.to_owned();
            if ty.is_file() && file.header().mode()? & 0o111 != 0 {
                tree.executables.insert(path.clone());
            }
            tree.add(path.clone(), ty.is_file().then_some(file.size()))?;
            if ty.is_symlink()
                && let Some(target) = file.link_name()?
                && let Some(target) = target.to_str()
            {
                links.push((path.clone(), target.to_owned()));
            }
            if ty.is_file() && file.size() <= FILE_LIMIT {
                remaining = remaining
                    .checked_sub(file.size())
                    .context("Repository is too large")?;
                let mut bytes = Vec::new();
                file.read_to_end(&mut bytes)?;
                ensure!(bytes.len() as u64 == file.size(), "Incomplete archive");
                tree.contents.insert(path, bytes);
            }
        }
        ensure!(
            archive.into_inner().limit() > 0,
            "Repository exceeds 96 MiB"
        );
        ensure!(
            valid_revision(&tree.revision) && (rev == "HEAD" || rev == tree.revision),
            "Archive commit mismatch"
        );
        for (link, target) in links {
            tree.follow(link, &target);
        }
        Ok(tree)
    }

    /// Remember the file a link leads to, or put the files of a folder in its
    /// place. Links to other links and out of the repository don't count.
    fn follow(&mut self, link: String, target: &str) {
        let mut parts = link.split('/').collect::<Vec<_>>();
        parts.pop();
        for part in target.split('/') {
            match part {
                "." => {}
                ".." if !parts.is_empty() => _ = parts.pop(),
                "" | ".." => return,
                part => parts.push(part),
            }
        }
        let target = parts.join("/");
        if matches!(self.files.get(&target), Some(Some(_))) {
            self.links.insert(link, target);
            return;
        }
        let folder = format!("{target}/");
        let inside = |(file, size): (&String, &Option<u64>)| {
            let rest = size.and(file.strip_prefix(&folder))?;
            Some((format!("{link}/{rest}"), file.clone()))
        };
        let copies = self.files.iter().filter_map(inside).collect::<Vec<_>>();
        if !copies.is_empty() && self.files.len() + copies.len() < 40_000 {
            self.files.remove(&link);
            for (copy, file) in copies {
                self.files.insert(copy.clone(), None);
                self.links.insert(copy, file);
            }
        }
    }

    fn read(&self, path: &str, file: &str) -> Result<Vec<u8>> {
        self.read_up_to(READ_LIMIT, path, file)
    }

    fn read_up_to(&self, limit: u64, path: &str, file: &str) -> Result<Vec<u8>> {
        let key = if path == "." {
            file.into()
        } else {
            format!("{path}/{file}")
        };
        let key = self.links.get(&key).cloned().unwrap_or(key);
        ensure!(
            matches!(self.files.get(&key), Some(Some(size)) if *size <= limit),
            "Missing, linked or oversized file: {key}"
        );
        if let Some(data) = self.contents.get(&key) {
            return Ok(data.clone());
        }
        fetch(&self.raw(&key), limit as usize)
    }

    /// Download only the files of a selection, several at a time.
    fn fill(mut self, paths: &BTreeSet<String>) -> Result<Self> {
        let mut wanted = BTreeMap::new();
        for path in paths {
            if self.document(path).is_some() {
                wanted.insert(path.clone(), self.files[path]);
            } else {
                let members = self.members(path);
                wanted.extend(members.map(|(file, size)| (within(path, file), size)));
            }
        }
        let links = wanted.iter().filter(|(_, size)| size.is_none());
        for link in links.map(|(link, _)| link.clone()).collect::<Vec<_>>() {
            // GitHub answers with where it leads. Submodules have no answer.
            let target = fetch(&self.raw(&link), 4096).unwrap_or_default();
            self.follow(link, &String::from_utf8_lossy(&target));
        }
        let targets = self.links.values();
        wanted.extend(targets.map(|file| (file.clone(), self.files[file])));
        wanted.retain(|_, size| size.is_some_and(|size| size <= FILE_LIMIT));
        let dir = tempfile::tempdir()?;
        let mut list = String::new();
        for (i, path) in wanted.keys().enumerate() {
            let url = self.raw(path);
            let file = dir.path().join(i.to_string());
            let file = file.to_str().context("Unsupported temporary folder")?;
            list += &format!("url = {url:?}\noutput = {file:?}\n");
        }
        let mut child = Command::new(crate::system::tool("curl"))
            .args(["-q", "--fail", "--silent", "--proto", "=https"])
            .args(["--connect-timeout", "6", "--max-time", "60"])
            .args(["--retry", "2", "--user-agent", "RigRune"])
            .args(["--parallel", "--parallel-max", "24", "--config", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .context("Install curl to browse online sources")?;
        {
            use std::io::Write;
            let mut config = child.stdin.take().unwrap();
            config.write_all(list.as_bytes())?;
        }
        child.wait()?;
        for (i, (path, size)) in wanted.into_iter().enumerate() {
            let bytes = std::fs::read(dir.path().join(i.to_string())).unwrap_or_default();
            ensure!(
                Some(bytes.len() as u64) == size,
                "Couldn't download {path}. Check your connection and retry."
            );
            self.contents.insert(path, bytes);
        }
        Ok(self)
    }

    fn raw(&self, path: &str) -> String {
        raw(&self.repo, &self.revision, path)
    }

    /// The MCP servers a plugin sets up, from `.mcp.json` or its manifest.
    fn servers(&self, folder: &str) -> Vec<Value> {
        let read = |file: &str| -> Option<Value> {
            let known = self.files.get(&within(folder, file))?.is_some();
            let bytes = known.then(|| self.read(folder, file).ok())??;
            serde_json::from_slice(&bytes).ok()
        };
        let doc = read(".mcp.json").or_else(|| {
            let manifest = read(".claude-plugin/plugin.json")?;
            match &manifest["mcpServers"] {
                Value::String(file) => read(file.trim_start_matches("./")),
                Value::Object(servers) => Some(json!({"mcpServers": servers})),
                _ => None,
            }
        });
        let doc = doc.unwrap_or_default();
        let servers = doc.get("mcpServers").unwrap_or(&doc).as_object();
        servers
            .into_iter()
            .flatten()
            .filter(|(name, config)| crate::deploy::valid_name(name) && config.is_object())
            .map(|(name, config)| super::registry::bundled(name, config))
            .collect()
    }

    /// The kind of an agent or command file at this revision.
    fn document(&self, path: &str) -> Option<&'static str> {
        matches!(self.files.get(path), Some(Some(_)))
            .then(|| document_kind(path))
            .flatten()
    }

    /// Agents and commands to list beside skills. One inside a skill folder
    /// belongs to that skill.
    fn documents(&self) -> BTreeMap<&str, &'static str> {
        self.files
            .keys()
            .filter_map(|path| Some((path.as_str(), self.document(path)?)))
            .filter(|(path, _)| {
                !self.paths.contains(".")
                    && !path
                        .match_indices('/')
                        .any(|(i, _)| self.paths.contains(&path[..i]))
            })
            .collect()
    }

    fn exact(&self, name: &str) -> Option<&String> {
        let mut matches = self.paths.iter().filter(|p| folder(p, &self.repo) == name);
        let first = matches.next()?;
        matches.next().is_none().then_some(first)
    }

    // A single candidate only needs one raw document read. When several
    // folders could match, inspect their declarations in the pinned archive.
    fn resolve(&self, name: &str) -> Result<(String, Option<Vec<u8>>)> {
        if let Some(path) = self.exact(name) {
            return Ok((path.clone(), None));
        }
        let mut found = None;
        for path in &self.paths {
            let key = if path == "." {
                "SKILL.md".into()
            } else {
                format!("{path}/SKILL.md")
            };
            let doc = if self.contents.is_empty() {
                ensure!(self.paths.len() == 1, "Need skill metadata");
                self.read(path, "SKILL.md")?
            } else {
                let Some(bytes) = self.contents.get(&key) else {
                    continue;
                };
                bytes.clone()
            };
            if std::str::from_utf8(&doc)
                .ok()
                .and_then(crate::inventory::declared_name)
                == Some(name)
            {
                ensure!(
                    found.is_none(),
                    "Multiple skills named {name}. Choose a folder in GitHub."
                );
                found = Some((path.clone(), Some(doc)));
            }
        }
        found.with_context(|| {
            format!(
                "No current skill named {name} in {}. The search index may be out of date.",
                self.repo
            )
        })
    }

    // A skill has everything in its folder, with the skills it opens from there.
    // One at the top of a repository stands beside the others in it, and one
    // with links is the same skill again, laid out for a plugin.
    fn members<'a>(&'a self, path: &str) -> impl Iterator<Item = (&'a str, Option<u64>)> {
        let prefix = if path == "." {
            String::new()
        } else {
            format!("{path}/")
        };
        let apart: Vec<_> = self
            .paths
            .iter()
            .filter(|skill| *skill != "." && skill.starts_with(&prefix))
            .map(|skill| format!("{skill}/"))
            .filter(|skill| {
                let mut files = self.files.iter();
                path == "." || files.any(|(key, size)| size.is_none() && key.starts_with(skill))
            })
            .collect();
        self.files.iter().filter_map(move |(key, size)| {
            let sub = key.strip_prefix(&prefix)?;
            // Hidden files such as `.gitignore` are for the repository, and so
            // are links such as `CLAUDE.md` when all of it is one skill.
            if sub.split('/').any(|part| part.starts_with('.')) || path == "." && size.is_none() {
                return None;
            }
            if apart.iter().any(|skill| key.starts_with(skill)) {
                return None;
            }
            Some((sub, *size))
        })
    }

    fn preview(
        &self,
        name: Option<&str>,
        paths: &BTreeSet<String>,
        file: Option<&str>,
    ) -> Result<Value> {
        let documents = self.documents();
        let mut listed = self.paths.clone();
        listed.extend(documents.keys().map(|path| path.to_string()));
        let mut result = json!({"revision":self.revision,"paths":listed,"kinds":documents});
        let Some(name) = name else { return Ok(result) };
        let (path, document) = match paths.first() {
            Some(path) => (path.clone(), None),
            None => self.resolve(name)?,
        };
        if self.document(&path) == Some("Hook") {
            return self.hook_preview(&path, file, result);
        }
        if let Some(kind) = self.document(&path) {
            let file_name = path.rsplit('/').next().unwrap_or(&path);
            ensure!(
                file.is_none_or(|f| f == file_name),
                "Unknown {} file",
                kind.to_lowercase()
            );
            let bytes = self.read(".", &path)?;
            let text = std::str::from_utf8(&bytes)
                .ok()
                .context("The file must be UTF-8 text")?;
            crate::native::translate::inspect(kind, text)?;
            let runs = kind == "Command" && crate::native::translate::runs_shell(text);
            result["path"] = json!(path);
            result["kind"] = json!(kind);
            result["files"] = json!([file_name]);
            result["code"] = json!(if runs { vec![file_name] } else { vec![] });
            result["document"] = json!(text);
            return Ok(result);
        }
        ensure!(
            self.paths.contains(&path),
            "Skill is missing at this revision"
        );
        let file = file.unwrap_or("SKILL.md");
        let files = self.members(&path).map(|(key, _)| key).collect::<Vec<_>>();
        ensure!(files.contains(&file), "Unknown skill file");
        let bytes = match document {
            Some(doc) if file == "SKILL.md" => doc,
            _ => self.read(&path, file)?,
        };
        let text = std::str::from_utf8(&bytes)
            .ok()
            .filter(|s| !s.contains('\0'));
        if file == "SKILL.md" {
            skill_text(text)?;
        }
        let prefix = if path == "." {
            String::new()
        } else {
            format!("{path}/")
        };
        let code = files
            .iter()
            .filter(|f| runnable(f, self.executables.contains(&format!("{prefix}{f}"))))
            .collect::<Vec<_>>();
        result["path"] = json!(path);
        result["files"] = json!(files);
        result["code"] = json!(code);
        result["document"] = json!(text);
        Ok(result)
    }

    /// A hook file and the scripts it runs. Catalogs list theirs under
    /// `supportingFiles`, relative to the file. A plugin's hooks name them
    /// from the plugin's own folder.
    fn hook(&self, path: &str) -> Result<(Value, Vec<Script>)> {
        let text = String::from_utf8(self.read(".", path)?)
            .ok()
            .context("Hooks must be UTF-8 text")?;
        crate::hooks::parse_library(&text)?;
        let mut doc: Value = serde_json::from_str(&text)?;
        crate::hooks::rewrite(&mut doc["hooks"], &crate::hooks::no_fallback);
        let dir = path.rsplit_once('/').map_or(".", |(dir, _)| dir);
        let mut scripts = Vec::new();
        for item in doc["supportingFiles"].as_array().into_iter().flatten() {
            let source = item["source"].as_str().context("Missing script path")?;
            ensure!(plain(source), "Unsupported script path: {source}");
            let destination = item["destination"].as_str().unwrap_or_default();
            scripts.push(Script {
                name: source.to_owned(),
                file: within(dir, source),
                destination: destination.to_owned(),
            });
        }
        scripts.extend(self.plugin_scripts(path, &doc["hooks"])?);
        ensure!(scripts.len() <= 64, "Too many hook scripts");
        Ok((doc, scripts))
    }

    /// The scripts a plugin's hooks run, and the files beside them that they
    /// may load.
    fn plugin_scripts(&self, path: &str, hooks: &Value) -> Result<Vec<Script>> {
        let (mut named, mut loose) = (BTreeSet::new(), Vec::new());
        crate::hooks::each(hooks, &mut |command| {
            named.extend(crate::hooks::plugin_files(command).map(str::to_owned));
            loose.extend(crate::hooks::loose_files(command).map(str::to_owned));
        });
        let Some(root) = plugin_root(path) else {
            return Ok(vec![]);
        };
        let file = |name: &String| plain(name) && self.files.contains_key(&within(root, name));
        named.extend(loose.into_iter().filter(file));
        if named.is_empty() {
            return Ok(vec![]);
        }
        for name in &named {
            ensure!(plain(name), "Unsupported script path: {name}");
            ensure!(
                self.files
                    .get(&within(root, name))
                    .is_some_and(Option::is_some),
                "This hook runs {name}, which isn't a file in the repository"
            );
        }
        let folders: BTreeSet<_> = named
            .iter()
            .map(|name| name.rsplit_once('/').map_or(".", |(dir, _)| dir))
            .collect();
        let beside = |folder: &str, deep: bool| {
            let prefix = match (root, folder) {
                (".", ".") => String::new(),
                (_, ".") => format!("{root}/"),
                _ => within(root, folder) + "/",
            };
            self.files
                .iter()
                .filter(|(file, size)| *file != path && size.is_some_and(|size| size <= READ_LIMIT))
                .filter_map(|(file, _)| Some((file, file.strip_prefix(&prefix)?)))
                .filter(|(_, rest)| deep || !rest.contains('/'))
                .filter(|(file, _)| self.loadable(file))
                .map(|(_, rest)| within(folder, rest))
                .filter(|name| plain(name))
                .collect::<BTreeSet<_>>()
        };
        // Folders before the ones they are in, whose files can be too many.
        let mut found = named.clone();
        for folder in folders.into_iter().rev() {
            for deep in [true, false] {
                let more: BTreeSet<_> = found.union(&beside(folder, deep)).cloned().collect();
                if more.len() <= 40 {
                    found = more;
                    break;
                }
            }
        }
        Ok(found
            .into_iter()
            .map(|name| Script {
                file: within(root, &name),
                destination: String::new(),
                name,
            })
            .collect())
    }

    /// Whether a script could load this file from the folder it is in.
    fn loadable(&self, file: &str) -> bool {
        let data = [".json", ".yaml", ".yml", ".toml", ".txt", ".jq", ".awk"];
        runnable(file, self.executables.contains(file))
            || data.iter().any(|end| file.ends_with(end))
    }

    fn hook_preview(&self, path: &str, file: Option<&str>, mut result: Value) -> Result<Value> {
        let file_name = path.rsplit('/').next().unwrap_or(path);
        let (doc, scripts) = self.hook(path)?;
        let mut files = vec![file_name.to_owned()];
        files.extend(scripts.iter().map(|script| script.name.clone()));
        let document = match file.filter(|f| *f != file_name) {
            None => serde_json::to_string_pretty(&doc)?,
            Some(f) => {
                let script = scripts.iter().find(|script| script.name == f);
                let script = script.context("Unknown hook file")?;
                String::from_utf8(self.read(".", &script.file)?)
                    .ok()
                    .context("Hook scripts must be UTF-8 text")?
            }
        };
        result["path"] = json!(path);
        result["kind"] = json!("Hook");
        result["code"] = json!(files);
        result["files"] = json!(files);
        result["document"] = json!(document);
        Ok(result)
    }

    fn package(&self, paths: BTreeSet<String>) -> Result<Package> {
        ensure!(
            !paths.is_empty()
                && paths
                    .iter()
                    .all(|p| self.paths.contains(p) || self.document(p).is_some()),
            "Invalid selection"
        );
        let mut pack = Package {
            format: 1,
            origin: Some(format!("{}@{}", self.repo, self.revision)),
            paths,
            ..Default::default()
        };
        const TOTAL_LIMIT: u64 = MAX_BYTES as u64;
        const PORTABLE_LIMIT: u64 = 6 * 1024 * 1024;
        let mut remaining = TOTAL_LIMIT;
        let mut count = 0;
        for dir in &pack.paths {
            if self.document(dir) == Some("Hook") {
                let stem = hook_name(dir, &self.repo);
                let (mut doc, scripts) = self.hook(dir)?;
                let mut moves = Vec::new();
                let mut reads_root = false;
                for Script {
                    name,
                    file,
                    destination,
                } in scripts
                {
                    let size = self.files.get(&file).copied().flatten();
                    remaining = remaining
                        .checked_sub(size.unwrap_or_default())
                        .context("Selection exceeds 256 MB")?;
                    let body = String::from_utf8(self.read(".", &file)?)
                        .ok()
                        .filter(|s| !s.contains('\0'))
                        .context("Hook scripts must be text")?;
                    reads_root |= body.contains("CLAUDE_PLUGIN_ROOT");
                    if !destination.is_empty() {
                        let target = format!("${{CLAUDE_PLUGIN_ROOT}}/hooks/{stem}/{name}");
                        moves.push((destination, target));
                    }
                    pack.hook_files.insert(format!("{stem}/{name}"), body);
                }
                if let Some(map) = doc.as_object_mut() {
                    map.remove("supportingFiles");
                }
                if plugin_root(dir).is_some() {
                    crate::hooks::rewrite(&mut doc["hooks"], &|command| {
                        crate::hooks::replant(command, &stem, reads_root)
                    });
                }
                crate::hooks::rewrite(&mut doc["hooks"], &|command| {
                    crate::hooks::relocate(command, &moves)
                });
                let text = serde_json::to_string_pretty(&doc)? + "\n";
                ensure!(
                    pack.hooks.insert(format!("{stem}.json"), text).is_none(),
                    "Two selected hooks are named {stem}"
                );
                continue;
            }
            if let Some(kind) = self.document(dir) {
                let name = called(kind, dir, &self.repo);
                remaining = remaining
                    .checked_sub(self.files[dir].unwrap_or_default())
                    .context("Selection exceeds 256 MB")?;
                let text = String::from_utf8(self.read(".", dir)?)
                    .ok()
                    .context("Agents and commands must be UTF-8 text")?;
                let documents = if kind == "Agent" {
                    &mut pack.agents
                } else {
                    &mut pack.commands
                };
                ensure!(
                    documents.insert(name.clone(), text).is_none(),
                    "Two selected {}s are named {name}",
                    kind.to_lowercase()
                );
                continue;
            }
            let name = folder(dir, &self.repo);
            let mut files = BTreeMap::new();
            for (sub, size) in self.members(dir) {
                let linked = self.links.get(&within(dir, sub));
                let size = linked.map_or(size, |file| self.files[file]);
                ensure!(
                    plain_path(sub) && size.is_some(),
                    "Selected skill contains a link or unsafe file: {sub}"
                );
                count += 1;
                ensure!(count <= MAX_FILES, "Too many skill files");
                remaining = remaining
                    .checked_sub(size.unwrap())
                    .context("Selection exceeds 256 MB")?;
                let bytes = self.read_up_to(FILE_LIMIT, dir, sub)?;
                let text = std::str::from_utf8(&bytes)
                    .ok()
                    .filter(|s| !s.contains('\0'));
                if sub == "SKILL.md" {
                    files.insert(sub.into(), skill_text(text)?.to_owned());
                } else if let Some(text) = text
                    && text.len() as u64 <= READ_LIMIT
                    && files.len() < 511
                    && remaining >= TOTAL_LIMIT - PORTABLE_LIMIT
                {
                    // Preserve the existing portable format for small text skills.
                    files.insert(sub.into(), text.to_owned());
                } else {
                    pack.assets.insert(format!("{name}/{sub}"), bytes);
                }
            }
            ensure!(
                pack.skills.insert(name, files).is_none(),
                "Duplicate skill name"
            );
        }
        Ok(pack)
    }
}

impl Repository {
    /// The skills and documents in a plugin's folder that a harness reads.
    fn usual(&self, folder: &str) -> BTreeSet<&str> {
        let documents = self.documents();
        let inside = |path: &str| match folder {
            "." => Some(path.to_owned()),
            _ if path == folder => Some(".".into()),
            _ => path
                .strip_prefix(folder)
                .and_then(|rest| rest.strip_prefix('/'))
                .map(str::to_owned),
        };
        let all = self
            .paths
            .iter()
            .map(String::as_str)
            .chain(documents.keys().copied())
            .filter_map(|path| Some((path, inside(path)?)))
            .collect::<Vec<_>>();
        // Claude Code reads these folders. Others hold tests and examples, unless
        // the plugin says otherwise.
        let usual = |path: &str| {
            path == "."
                || ["skills/", "agents/", "commands/", "hooks/"]
                    .iter()
                    .any(|dir| path.starts_with(dir))
        };
        let any = all.iter().any(|(_, path)| usual(path));
        // Hook files beside this one are for other tools, in their own format.
        let hooks = all.iter().any(|(_, path)| path == "hooks/hooks.json");
        let other = |path: &str| hooks && path.starts_with("hooks/") && path != "hooks/hooks.json";
        all.iter()
            .filter(|(_, path)| (!any || usual(path)) && !other(path))
            .map(|(path, _)| *path)
            .collect()
    }

    /// What the resources at `paths` can do, by their place in the repository.
    fn abilities(&self, paths: &BTreeSet<String>) -> Result<Vec<Ability>> {
        let mut found = Vec::new();
        for path in paths {
            let pack = self.package(BTreeSet::from([path.clone()]))?;
            let executable = |file: &str| {
                let inside = file.split_once('/').map_or(file, |(_, rest)| rest);
                let file = within(path, inside);
                self.executables
                    .contains(self.links.get(&file).unwrap_or(&file))
            };
            for ability in pack.abilities(executable)? {
                let file = self.place(path, &ability.file);
                found.push(Ability {
                    file: format!("{path}\0{file}"),
                    ..ability
                });
            }
        }
        Ok(found)
    }

    /// What the review calls a file of the resource at `path`.
    fn place(&self, path: &str, file: &str) -> String {
        let (_, rest) = file.split_once('/').unwrap_or_default();
        match self.document(path) {
            Some("Hook") if rest.contains('/') => rest.split_once('/').unwrap().1.into(),
            Some(_) => path.rsplit('/').next().unwrap_or(path).into(),
            None => rest.into(),
        }
    }
}

/// What the selected paths can do. With `source`, only what the files
/// installed there can't do yet.
pub fn abilities(
    repo: &str,
    revision: Option<String>,
    paths: BTreeSet<String>,
    name: Option<String>,
    source: Option<&Path>,
) -> Result<Value> {
    let (tree, paths) = selected(repo, revision, paths, name)?;
    let mut found = tree.abilities(&paths)?;
    if let Some(source) = source {
        found = abilities::added(&abilities::installed(source)?, found);
    }
    let groups = abilities::group(found, |file| {
        let (path, file) = file.split_once('\0').unwrap_or(("", file));
        (Some(path.into()), file.into())
    });
    Ok(json!({"revision": tree.revision, "paths": paths, "can": groups}))
}

// Keep at most the most recent revision in this process. Never reuse HEAD
// for update checks. A reviewed commit can always be fetched again over SSH.
static CACHE: Mutex<Option<Arc<Repository>>> = Mutex::new(None);
fn repository(repo: &str, rev: &str, full: bool) -> Result<Arc<Repository>> {
    ensure!(valid_repo(repo), "Use a GitHub owner/repository pair");
    ensure!(rev == "HEAD" || valid_revision(rev), "Invalid Git revision");
    if let Some(tree) = CACHE.lock().unwrap().as_ref()
        && tree.repo == repo
        && tree.revision == rev
        && (!full || !tree.contents.is_empty())
    {
        return Ok(tree.clone());
    }
    let tree = if full {
        let body = fetch(
            &format!("https://codeload.github.com/{repo}/tar.gz/{rev}"),
            32 * 1024 * 1024,
        )?;
        Repository::unpack(repo, rev, &body)?
    } else {
        Repository::tree(repo, rev, None)?
    };
    let tree = Arc::new(tree);
    *CACHE.lock().unwrap() = Some(tree.clone());
    Ok(tree)
}

// Path-only previews and installs should use the same bounded download.
fn selection_tree(repo: &str, rev: &str, paths: &BTreeSet<String>) -> Result<Arc<Repository>> {
    // A plugin's hooks can run scripts from anywhere in the plugin.
    if paths.iter().all(|path| document_kind(path) == Some("Hook"))
        && paths.len() <= 4
        && !paths.is_empty()
        && let Ok(tree) = repository(repo, rev, false)
    {
        return Ok(tree);
    }
    // A small skill in a very large repository does not need a full archive.
    // Bound the number of raw requests for larger, asset-heavy skills.
    if paths.len() == 1
        && let Some(path) = paths.first()
        && path != "."
        && let Ok(tree) = Repository::tree(repo, rev, Some(index_folder(path)))
        && (tree.document(path).is_some()
            || tree.members(path).take(7).count() <= 6
                && tree.members(path).all(|(_, size)| size.is_some()))
    {
        return Ok(Arc::new(tree));
    }
    // Agents and commands are single files. A few need no archive either.
    if (1..=20).contains(&paths.len())
        && paths.iter().all(|path| document_kind(path).is_some())
        && let Ok(tree) = repository(repo, rev, false)
    {
        return Ok(tree);
    }
    // Images and videos can make an archive too large to unpack here.
    const LARGE: u64 = 24 * 1024 * 1024;
    if !paths.is_empty()
        && let Ok(tree) = repository(repo, rev, false)
        && tree.contents.is_empty()
        && tree.files.values().flatten().sum::<u64>() > LARGE
    {
        // Some paths may be gone. Packaging says which.
        let known = |path: &&String| tree.files.contains_key(*path) || tree.paths.contains(*path);
        let known = paths.iter().filter(known).cloned().collect();
        return Ok(Arc::new(Repository::clone(&tree).fill(&known)?));
    }
    repository(repo, rev, true)
}

/// The selection by path, or the one skill with this name.
fn selected(
    repo: &str,
    revision: Option<String>,
    mut paths: BTreeSet<String>,
    name: Option<String>,
) -> Result<(Arc<Repository>, BTreeSet<String>)> {
    let rev = revision.as_deref().unwrap_or("HEAD");
    if !paths.is_empty() {
        return Ok((selection_tree(repo, rev, &paths)?, paths));
    }
    let name = name.context("Choose a skill")?;
    // Only a skill whose folder has another name needs every file.
    let mut tree = repository(repo, rev, false)
        .ok()
        .filter(|tree| tree.exact(&name).is_some())
        .map_or_else(|| repository(repo, rev, true), Ok)?;
    paths.insert(tree.resolve(&name)?.0);
    if tree.contents.is_empty() {
        tree = selection_tree(repo, &tree.revision, &paths)?;
    }
    Ok((tree, paths))
}

pub fn download(
    repo: &str,
    revision: Option<String>,
    paths: BTreeSet<String>,
    name: Option<String>,
) -> Result<Package> {
    let (tree, paths) = selected(repo, revision, paths, name)?;
    tree.package(paths)
}

/// The selected paths at `revision`, or at the latest commit.
pub fn revision(
    repo: &str,
    revision: Option<String>,
    paths: BTreeSet<String>,
) -> Result<(String, Package)> {
    let tree = selection_tree(repo, revision.as_deref().unwrap_or("HEAD"), &paths)?;
    Ok((tree.revision.clone(), tree.package(paths)?))
}

/// What a Claude Code plugin in `folder` has: what RigRune can install, and
/// the MCP servers it sets up.
pub fn plugin(repo: &str, revision: Option<String>, folder: &str) -> Result<Value> {
    ensure!(valid_folder(folder), "Invalid plugin folder");
    let rev = revision.as_deref().unwrap_or("HEAD");
    let tree = repository(repo, rev, false)
        .or_else(|error| match folder {
            "." => Err(error),
            _ => Repository::tree(repo, rev, Some(folder)).map(Arc::new),
        })
        .or_else(|_| repository(repo, rev, true))?;
    let documents = tree.documents();
    let paths = tree.usual(folder);
    let kinds = documents
        .iter()
        .filter(|(path, _)| paths.contains(*path))
        .collect::<BTreeMap<_, _>>();
    Ok(json!({
        "revision": tree.revision,
        "paths": paths,
        "kinds": kinds,
        "servers": tree.servers(folder),
    }))
}

pub fn browse(
    repo: &str,
    revision: Option<String>,
    paths: BTreeSet<String>,
    name: Option<String>,
    file: Option<String>,
) -> Result<Value> {
    let rev = revision.as_deref().unwrap_or("HEAD");
    if name.is_none() && !paths.is_empty() {
        let tree = selection_tree(repo, rev, &paths)?;
        let pack = tree.package(paths)?;
        pack.check()?;
        if pack.assets.is_empty() {
            return Ok(json!({"package":pack}));
        }
        return Ok(
            json!({"revision":tree.revision,"paths":pack.paths,"skills":pack.skills,"assets":pack.assets.keys().collect::<Vec<_>>()}),
        );
    }
    let tree = repository(repo, rev, false)
        .or_else(|error| match paths.first() {
            Some(path) if index_folder(path) != "." => {
                Repository::tree(repo, rev, Some(index_folder(path))).map(Arc::new)
            }
            _ => Err(error),
        })
        .or_else(|_| repository(repo, rev, true))?;
    let tree = if let Some(name) = name.as_deref()
        && paths.is_empty()
        && tree.paths.len() > 1
        && tree.exact(name).is_none()
    {
        repository(repo, &tree.revision, true)?
    } else {
        tree
    };
    tree.preview(name.as_deref(), &paths, file.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn renamed_repository_keeps_the_same_github_api_request() {
        for operation in [
            "commits/HEAD",
            "git/trees/HEAD?recursive=1",
            "git/trees/abc:.kiro/agents?recursive=1",
        ] {
            let from = format!("https://api.github.com/repos/owner/old/{operation}");
            let to = format!("https://api.github.com/repositories/123/{operation}");
            assert!(github_repository_move(&from, &to));
            assert!(!github_repository_move(&to, &to));
            for invalid in [
                to.replace("api.github.com", "api.github.com.example.org"),
                to.replace("https:", "http:"),
                to.replace("/123/", "/../"),
                to.replace("/123/", "//"),
                format!("{to}&other=1"),
                to.replace(operation, "contents/other"),
            ] {
                assert!(!github_repository_move(&from, &invalid));
            }
        }
    }

    #[test]
    fn review_lists_files_an_agent_could_run() -> Result<()> {
        let mut tree = fixture(&[
            (
                "tool/SKILL.md",
                b"---\nname: tool\ndescription: Use tools\n---\nRun it.",
            ),
            ("tool/scripts/setup.sh", b"echo hi"),
            ("tool/notes.md", b"notes"),
            ("tool/run", b"binary"),
        ])?;
        tree.executables.insert("tool/run".into());
        let paths = BTreeSet::from(["tool".into()]);
        let preview = tree.preview(Some("tool"), &paths, None)?;
        assert_eq!(preview["code"], json!(["run", "scripts/setup.sh"]));
        assert!(runnable("lib/Makefile", false) && !runnable("README.md", false));
        Ok(())
    }

    #[test]
    fn archived_placeholders_cannot_be_installed() -> Result<()> {
        let tree=fixture(&[("frontend/SKILL.md", b"This page used to hold an archived copy of this skill. It is not an installable skill.")])?;
        let paths = BTreeSet::from(["frontend".into()]);
        assert!(tree.preview(Some("frontend"), &paths, None).is_err());
        assert!(tree.package(paths).is_err());
        Ok(())
    }

    fn fixture(entries: &[(&str, &[u8])]) -> Result<Repository> {
        let mut tree = Repository {
            repo: "example/tools".into(),
            revision: "a".repeat(40),
            ..Default::default()
        };
        for &(key, body) in entries {
            tree.add(key.into(), Some(body.len() as u64))?;
            tree.contents.insert(key.into(), body.to_vec());
        }
        Ok(tree)
    }

    #[test]
    fn review_matches_frontmatter_and_keeps_binary_assets_out_of_json() -> Result<()> {
        let doc = b"---\nname: 'design-taste-frontend'\n---\nDesign";
        let data = b"\x89PNG\x00\xff";
        let program = vec![b' '; READ_LIMIT as usize + 1];
        let mut tree = fixture(&[
            ("skills/taste-skill/SKILL.md", doc),
            ("skills/taste-skill/assets/image.png", data),
            ("skills/taste-skill/assets/program.js", &program),
            ("skills/taste-skill/sub/SKILL.md", b"Nested"),
            ("other/SKILL.md", b"Sibling"),
        ])?;
        // The same skill again, as a link in a plugin's folder.
        tree.add("skills/taste-skill/plugin/SKILL.md".into(), Some(0))?;
        tree.add("skills/taste-skill/plugin/assets".into(), None)?;
        let name = "design-taste-frontend";
        let preview = tree.preview(Some(name), &BTreeSet::new(), None)?;
        assert_eq!(preview["path"], "skills/taste-skill");
        assert_eq!(
            preview["files"],
            json!([
                "SKILL.md",
                "assets/image.png",
                "assets/program.js",
                "sub/SKILL.md"
            ])
        );
        assert_eq!(preview["document"], std::str::from_utf8(doc)?);
        let paths = BTreeSet::from(["skills/taste-skill".into()]);
        assert!(tree.preview(Some(name), &paths, Some("assets/image.png"))?["document"].is_null());
        assert!(tree.resolve("removed").is_err());
        let root = tempfile::tempdir()?;
        let mut state = crate::State::default();
        let pack = tree.package(paths.clone())?;
        let dir = crate::package::record(root.path(), &pack, "Test", &mut state)?;
        assert_eq!(fs::read(dir.join("taste-skill/assets/image.png"))?, data);
        assert_eq!(
            fs::read(dir.join("taste-skill/assets/program.js"))?,
            program
        );
        assert!(!dir.join("other").exists());
        assert!(dir.join("taste-skill/sub/SKILL.md").exists());
        assert_eq!(state.imported[&dir].paths, paths);
        let inventory = crate::inventory::scan_source(&dir)?;
        assert_eq!(inventory.items.len(), 1);
        assert_eq!(inventory.declared_names[&inventory.items[0].id], name);
        assert_eq!(
            crate::package::record(root.path(), &pack, "Test", &mut state)?,
            dir
        );
        tree.contents.insert(
            "skills/taste-skill/assets/image.png".into(),
            b"\xffchanged".to_vec(),
        );
        let changed = tree.package(paths)?;
        assert_ne!(pack.check()?, changed.check()?);
        fs::write(dir.join("taste-skill/assets/image.png"), b"\xffedited")?;
        assert!(crate::package::update(root.path(), &dir, changed, &mut state).is_err());
        Ok(())
    }

    #[test]
    fn a_skill_folder_takes_the_name_above_it_and_old_imports_keep_theirs() -> Result<()> {
        for (path, name) in [
            ("skills/pdf", "pdf"),
            (".", "tools"),
            ("skill", "tools"),
            ("skills/icons/skill", "icons"),
            (".claude/skills", "tools"),
        ] {
            assert_eq!(folder(path, "example/tools"), name);
        }
        assert_eq!(folder(".", "example/skills"), "example");

        let mut tree = fixture(&[("skill/SKILL.md", b"One"), ("skill/icon.png", b"\xff1")])?;
        let paths = BTreeSet::from(["skill".to_owned()]);
        let root = tempfile::tempdir()?;
        let mut state = crate::State::default();
        // As versions before this one saved it.
        let mut old = tree.package(paths.clone())?;
        let files = old.skills.remove("tools").unwrap();
        old.skills.insert("skill".into(), files);
        let icon = old.assets.remove("tools/icon.png").unwrap();
        old.assets.insert("skill/icon.png".into(), icon);
        let dir = crate::package::record(root.path(), &old, "Test", &mut state)?;

        tree.contents
            .insert("skill/SKILL.md".into(), b"Two".to_vec());
        let mut new = tree.package(paths)?;
        assert!(new.skills.contains_key("tools"));
        keep_names(&mut new, &dir);
        crate::package::update(root.path(), &dir, new, &mut state)?;
        let (now, _) = state.imported.iter().next().unwrap();
        assert_eq!(fs::read(now.join("skill/SKILL.md"))?, b"Two");
        assert!(now.join("skill/icon.png").is_file());
        Ok(())
    }

    #[test]
    fn a_plugin_hook_brings_the_scripts_it_runs() -> Result<()> {
        let hook = json!({"hooks": {"Stop": [{"hooks": [
            {"type": "command", "command": "\"${CLAUDE_PLUGIN_ROOT}\"/hooks/stop.sh --all"},
            {"type": "command", "command": "a=1; node ${CLAUDE_PLUGIN_ROOT}/scripts/note.mjs"},
        ]}]}})
        .to_string();
        let files: [(&str, &[u8]); 6] = [
            ("kit/hooks/hooks.json", hook.as_bytes()),
            (
                "kit/hooks/stop.sh",
                b"#!/bin/sh\n. $CLAUDE_PLUGIN_ROOT/hooks/lib/log.sh\n",
            ),
            ("kit/hooks/lib/log.sh", b"echo\n"),
            ("kit/hooks/README.md", b"About\n"),
            ("kit/scripts/note.mjs", b"1\n"),
            ("kit/other/run.sh", b"echo\n"),
        ];
        let pack = fixture(&files)?.package(["kit/hooks/hooks.json".into()].into())?;
        pack.check()?;
        assert_eq!(
            pack.hook_files.keys().collect::<Vec<_>>(),
            [
                "kit/hooks/lib/log.sh",
                "kit/hooks/stop.sh",
                "kit/scripts/note.mjs"
            ]
        );
        let doc: Value = serde_json::from_str(&pack.hooks["kit.json"])?;
        let commands = &doc["hooks"]["Stop"][0]["hooks"];
        assert_eq!(
            commands[0]["command"],
            "CLAUDE_PLUGIN_ROOT=\"${CLAUDE_PLUGIN_ROOT}/hooks/kit\" \"${CLAUDE_PLUGIN_ROOT}\"/hooks/kit/hooks/stop.sh --all"
        );
        assert_eq!(
            commands[1]["command"],
            "a=1; node ${CLAUDE_PLUGIN_ROOT}/hooks/kit/scripts/note.mjs"
        );
        // A script at the plugin's top, with a bundle as large as a build makes.
        let hook = json!({"hooks": {"Stop": [{"hooks": [
            {"type": "command", "command": "node \"${CLAUDE_PLUGIN_ROOT:-.}/guard.js\""},
        ]}]}})
        .to_string();
        let bundle = vec![b' '; 500_000];
        let pack = fixture(&[
            ("kit/hooks/hooks.json", hook.as_bytes()),
            ("kit/guard.js", b"require('./lib/rules')\n"),
            ("kit/lib/rules.js", &bundle),
            ("other/run.sh", b"echo\n"),
        ])?
        .package(["kit/hooks/hooks.json".into()].into())?;
        assert_eq!(
            pack.hook_files.keys().collect::<Vec<_>>(),
            ["kit/guard.js", "kit/lib/rules.js"]
        );
        assert!(pack.hooks["kit.json"].contains("${CLAUDE_PLUGIN_ROOT}/hooks/kit/guard.js"));
        // A command that reads the plugin's folder itself, as ponytail's does.
        let node = "node -e \"require(path.join(process.env.CLAUDE_PLUGIN_ROOT,process.argv[1]))\"";
        let hook = json!({"hooks": {"Stop": [{"hooks": [
            {"type": "command", "command": format!("{node} hooks/stop.js")},
        ]}]}})
        .to_string();
        let pack = fixture(&[
            ("hooks/hooks.json", hook.as_bytes()),
            ("hooks/stop.js", b"require('./lib')\n"),
            ("hooks/lib.js", b"1\n"),
        ])?
        .package(["hooks/hooks.json".into()].into())?;
        assert_eq!(
            pack.hook_files.keys().collect::<Vec<_>>(),
            ["tools/hooks/lib.js", "tools/hooks/stop.js"]
        );
        let doc: Value = serde_json::from_str(&pack.hooks["tools.json"])?;
        assert_eq!(
            doc["hooks"]["Stop"][0]["hooks"][0]["command"],
            format!(
                "CLAUDE_PLUGIN_ROOT=\"${{CLAUDE_PLUGIN_ROOT}}/hooks/tools\" {node} hooks/stop.js"
            )
        );
        // A script that isn't there would fail each time the hook runs.
        let missing = fixture(&files[..1])?.package(["kit/hooks/hooks.json".into()].into());
        assert!(missing.is_err());
        Ok(())
    }

    #[test]
    fn root_skill_isolated_from_nested_skills_and_invalid_selections_rejected() -> Result<()> {
        let mut tree = fixture(&[
            ("SKILL.md", b"---\nname: custom\n---"),
            (".github/workflows/ci.yml", b"on: push"),
            ("child/SKILL.md", b"---\nname: custom\n---"),
            ("child/.env", b"private"),
            ("broken/SKILL.md", b"\xff"),
            ("unsafe/SKILL.md", b"test"),
            ("unsafe/server.key", b"private"),
        ])?;
        assert!(tree.resolve("custom").is_err());
        assert_eq!(tree.resolve("tools")?.0, ".");
        tree.add("CLAUDE.md".into(), None)?;
        let pack = tree.package(BTreeSet::from([".".into()]))?;
        assert_eq!(pack.skills["tools"].len(), 1);
        let pack = tree.package(BTreeSet::from(["unsafe".into()]))?;
        assert_eq!(pack.skills["unsafe"].len(), 2);
        for path in ["broken", "unknown"] {
            assert!(tree.package(BTreeSet::from([path.into()])).is_err());
        }
        let pack = tree.package(BTreeSet::from(["child".into()]))?;
        assert_eq!(pack.skills["child"].len(), 1);
        tree.add("child/link".into(), None)?;
        for outside in ["/etc/passwd", "../../x", "../nowhere", "link"] {
            tree.follow("child/link".into(), outside);
            assert!(tree.package(BTreeSet::from(["child".into()])).is_err());
        }
        tree.follow("child/link".into(), "../unsafe/SKILL.md");
        let pack = tree.package(BTreeSet::from(["child".into()]))?;
        assert_eq!(pack.skills["child"]["link"], "test");
        tree.links.clear();
        tree.follow("child/link".into(), "../unsafe");
        let pack = tree.package(BTreeSet::from(["child".into()]))?;
        assert_eq!(pack.skills["child"]["link/SKILL.md"], "test");
        Ok(())
    }
    #[test]
    fn agents_and_commands_are_found_beside_skills_but_not_inside_them() {
        for (path, kind) in [
            (".claude/agents/reviewer.md", Some("Agent")),
            (
                "cli-tool/components/agents/quality/reviewer.md",
                Some("Agent"),
            ),
            ("plugins/release/commands/ship.md", Some("Command")),
            ("agents/README.md", None),
            ("agents/one/two/deep.md", None),
            ("docs/guide.md", None),
            (".gemini/commands/ship.toml", None),
            ("reviewer.md", None),
        ] {
            assert_eq!(document_kind(path), kind, "{path}");
        }
        assert_eq!(
            index_folder("plugins/release/commands/ship.md"),
            "plugins/release/commands"
        );
        assert_eq!(index_folder("skills/one"), "skills/one");
    }

    #[test]
    fn a_single_agent_or_command_reviews_and_installs_as_one_file() -> Result<()> {
        let agent = b"---\nname: reviewer\ndescription: Reviews diffs\n---\nRead the diff.";
        let command = b"---\ndescription: Ship it\n---\nRun !`git status` then ship $ARGUMENTS.";
        let tree = fixture(&[
            ("skills/one/SKILL.md", b"---\nname: one\n---\nOne"),
            ("skills/one/agents/helper.md", agent),
            ("plugin/agents/reviewer.md", agent),
            ("plugin/commands/ship.md", command),
            ("plugin/agents/empty.md", b"---\nname: empty\n---\n"),
        ])?;
        let listing = tree.preview(None, &BTreeSet::new(), None)?;
        assert_eq!(
            listing["paths"],
            json!([
                "plugin/agents/empty.md",
                "plugin/agents/reviewer.md",
                "plugin/commands/ship.md",
                "skills/one"
            ])
        );
        assert_eq!(listing["kinds"]["plugin/commands/ship.md"], "Command");
        assert!(
            listing["kinds"]
                .get("skills/one/agents/helper.md")
                .is_none()
        );

        let one = |path: &str| BTreeSet::from([path.to_owned()]);
        let preview = tree.preview(Some("ship"), &one("plugin/commands/ship.md"), None)?;
        assert_eq!(preview["kind"], "Command");
        assert_eq!(preview["files"], json!(["ship.md"]));
        assert_eq!(preview["code"], json!(["ship.md"]));
        assert_eq!(preview["document"], std::str::from_utf8(command)?);
        let preview = tree.preview(Some("reviewer"), &one("plugin/agents/reviewer.md"), None)?;
        assert_eq!(preview["code"], json!([]));
        assert!(
            tree.preview(Some("empty"), &one("plugin/agents/empty.md"), None)
                .is_err()
        );

        let pack = tree.package(BTreeSet::from([
            "plugin/agents/reviewer.md".into(),
            "plugin/commands/ship.md".into(),
            "skills/one".into(),
        ]))?;
        assert_eq!(pack.agents["reviewer.md"].as_bytes(), agent);
        assert_eq!(pack.commands["ship.md"].as_bytes(), command);
        assert!(pack.skills["one"].contains_key("agents/helper.md"));
        let root = tempfile::tempdir()?;
        let mut state = crate::State::default();
        let dir = crate::package::record(root.path(), &pack, "Review", &mut state)?;
        assert_eq!(fs::read(dir.join("agents/reviewer.md"))?, agent);
        let inventory = crate::inventory::scan_source(&dir)?;
        let found = inventory
            .items
            .iter()
            .map(|item| (item.kind, item.name.as_str(), item.description.as_str()))
            .collect::<BTreeSet<_>>();
        assert_eq!(
            found,
            BTreeSet::from([
                ("Agent", "reviewer.md", "Reviews diffs"),
                ("Command", "ship.md", "Ship it"),
                ("Skill", "one", ""),
            ])
        );
        for item in &inventory.items {
            assert!(
                state.catalog.labels[&item.id].groups.contains("Review"),
                "{}",
                item.name
            );
        }
        assert!(
            tree.package(one("plugin/agents/empty.md"))
                .is_ok_and(|p| p.check().is_err())
        );
        Ok(())
    }
}
