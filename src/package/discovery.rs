use crate::package::{Package, safe_path};
use anyhow::{Context, Result, ensure};
use flate2::read::GzDecoder;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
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
        anyhow::bail!("Download exceeds the {limit} byte limit.");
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

pub fn search(query: &str, mcp: bool, source: Option<&str>, page: u32) -> Result<Value> {
    ensure!(
        (2..=96).contains(&query.len()),
        "Enter a search term between 2 and 96 bytes"
    );
    let q = query
        .bytes()
        .map(|c| format!("%{c:02X}"))
        .collect::<String>();
    if let Some(source) = source {
        ensure!(!mcp && page <= 10_000, "Invalid search options");
        match source {
            "aitmpl" => return templates(query, page),
            "claudeskills" => return components(&q, page),
            _ => {}
        }
        let url = match source {
            "skillsmp" => format!(
                "https://skillsmp.com/api/v1/skills/search?q={q}&limit=50&page={}",
                page + 1
            ),
            "agentskills" => format!(
                "https://www.agentskills.in/api/skills?search={q}&limit=100&offset={}",
                page * 100
            ),
            _ => anyhow::bail!("Unknown skill source"),
        };
        let doc: Value = serde_json::from_slice(&fetch(&url, 3_000_000)?)?;
        return directory(source, page, &doc);
    }
    let url = if mcp {
        format!(
            "https://registry.modelcontextprotocol.io/v0.1/servers?search={q}&limit=100&version=latest"
        )
    } else {
        format!("https://skills.sh/api/search?q={q}&limit=200")
    };
    let doc: Value = serde_json::from_slice(&fetch(&url, 3_000_000)?)?;
    let mut results = Vec::new();
    if mcp {
        for item in doc["servers"]
            .as_array()
            .context("Invalid registry response")?
        {
            let server = &item["server"];
            let remote = server["remotes"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|v| v["type"] == "streamable-http");
            let url = remote.and_then(|v| v["url"].as_str());
            if let Some(name) = server["name"].as_str() {
                results.push(json!({
                    "name": name,
                    "description": server["description"].as_str().unwrap_or_default(),
                    "url": url,
                    "setup": match (url, remote) {
                        (Some(url), Some(remote)) => super::registry::remote(name, url, remote),
                        _ => super::registry::local(server),
                    },
                }));
            }
        }
    } else {
        for item in doc["skills"].as_array().context("Invalid skill index")? {
            if let (Some(name), Some(repo)) = (item["skillId"].as_str(), item["source"].as_str())
                && valid_repo(repo)
            {
                results.push(json!({"name":name,"repo":repo,"installs":item["installs"].as_u64().unwrap_or(0)}))
            }
        }
    }
    Ok(json!({"results":results}))
}

/// aitmpl.com publishes its catalog as static JSON with no search endpoint.
/// Keep it for a while and match locally, so recommendations stay cheap.
fn templates(query: &str, page: u32) -> Result<Value> {
    type Catalog = Arc<Vec<(&'static str, Value)>>;
    static CATALOG: Mutex<Option<(std::time::Instant, Catalog)>> = Mutex::new(None);
    let cached = CATALOG
        .lock()
        .unwrap()
        .as_ref()
        .filter(|(at, _)| at.elapsed().as_secs() < 900)
        .map(|(_, catalog)| catalog.clone());
    let catalog = match cached {
        Some(catalog) => catalog,
        None => {
            let mut items = Vec::new();
            for (kind, file) in [
                ("Agent", "agents"),
                ("Command", "commands"),
                ("Hook", "hooks"),
            ] {
                let url = format!("https://www.aitmpl.com/api/v1/catalog/{file}.json");
                let mut doc: Value = serde_json::from_slice(&fetch(&url, 6_000_000)?)?;
                let list = doc["components"]
                    .as_array_mut()
                    .context("Invalid catalog response")?;
                items.extend(list.drain(..).map(|item| (kind, item)));
            }
            let catalog = Arc::new(items);
            *CATALOG.lock().unwrap() = Some((std::time::Instant::now(), catalog.clone()));
            catalog
        }
    };
    let terms = query.to_lowercase();
    let terms = terms.split_whitespace().collect::<Vec<_>>();
    let mut found = catalog
        .iter()
        .filter(|(_, item)| {
            let text = [&item["name"], &item["category"], &item["description"]]
                .iter()
                .filter_map(|v| v.as_str())
                .chain(
                    item["keywords"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str),
                )
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase();
            terms.iter().all(|term| text.contains(term))
        })
        .filter_map(|(kind, item)| {
            let mut entry = github_document(item["urls"]["source"].as_str(), kind)?;
            if let Some(text) = summary(item["description"].as_str()) {
                entry["description"] = json!(text);
            }
            entry["installs"] = json!(item["downloads"].as_u64().unwrap_or(0));
            Some(entry)
        })
        .collect::<Vec<_>>();
    found.sort_by_key(|entry| std::cmp::Reverse(entry["installs"].as_u64()));
    let start = page as usize * 100;
    let more = found.len() > start + 100;
    let results = found.into_iter().skip(start).take(100).collect::<Vec<_>>();
    Ok(json!({"source":"aitmpl","results":results,"more":more}))
}

/// claudeskills.info searches one type at a time.
fn components(q: &str, page: u32) -> Result<Value> {
    let mut results = Vec::new();
    let mut more = false;
    for (kind, ty) in [("Agent", "subagent"), ("Command", "command")] {
        let url = format!(
            "https://claudeskills.info/api/v1/search?type={ty}&q={q}&limit=100&offset={}",
            page * 100
        );
        let doc: Value = serde_json::from_slice(&fetch(&url, 3_000_000)?)?;
        let items = doc["results"]
            .as_array()
            .context("Invalid directory response")?;
        more |= !items.is_empty()
            && doc["total"]
                .as_u64()
                .is_some_and(|n| n > u64::from(page) * 100 + items.len() as u64);
        for item in items {
            let Some(mut entry) = github_document(item["source"]["url"].as_str(), kind) else {
                continue;
            };
            if let Some(title) = item["name"].as_str().map(str::trim)
                && !title.is_empty()
                && title.len() <= 200
                && !title.chars().any(char::is_control)
            {
                entry["title"] = json!(title);
            }
            if let Some(text) = summary(item["description"].as_str()) {
                entry["description"] = json!(text);
            }
            results.push(entry);
        }
    }
    Ok(json!({"source":"claudeskills","results":results,"more":more}))
}

// Directory URLs identify folders only. Always read the actual files from
// GitHub through the same revision and archive checks as manual browsing.
fn indexed_skill(item: &Value) -> Option<Value> {
    let name = item["name"].as_str()?.trim();
    if name.is_empty() || name.len() > 256 || name.chars().any(char::is_control) {
        return None;
    }
    let url = item["githubUrl"]
        .as_str()?
        .strip_prefix("https://github.com/")?
        .trim_end_matches('/');
    let (repo, location) = url.split_once("/tree/")?;
    if !valid_repo(repo) {
        return None;
    }
    let (branch, folder) = location.split_once('/').unwrap_or((location, "."));
    if branch.is_empty() {
        return None;
    }
    let decoded = percent_encoding::percent_decode_str(folder)
        .decode_utf8()
        .ok()?;
    let path = decoded.strip_suffix("/SKILL.md").unwrap_or(&decoded);
    if !valid_folder(path) {
        return None;
    }
    let mut result = json!({"name":name,"repo":repo,"path":path});
    if let Some(text) = item["description"].as_str() {
        // AgentSkills.in cuts them in the middle of a word.
        let cut = text.chars().count() == 120 && !text.ends_with(['.', '!', '?', '…']);
        result["description"] = json!(if cut { whole(text) } else { clip(text) });
    }
    Some(result)
}

fn directory(source: &str, page: u32, doc: &Value) -> Result<Value> {
    let data = if source == "skillsmp" {
        &doc["data"]
    } else {
        doc
    };
    let skills = data["skills"]
        .as_array()
        .context("Invalid skill directory response")?;
    let more = if source == "skillsmp" {
        data["pagination"]["hasNext"] == true
    } else {
        data["total"]
            .as_u64()
            .is_some_and(|n| n > u64::from(page) * 100 + skills.len() as u64)
    };
    let results = skills.iter().filter_map(indexed_skill).collect::<Vec<_>>();
    Ok(json!({"source":source,"results":results,"more":more && !skills.is_empty()}))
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

fn valid_folder(path: &str) -> bool {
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

fn valid_repo(repo: &str) -> bool {
    repo.split('/').count() == 2 && repo.split('/').all(crate::deploy::valid_name)
}

fn valid_revision(rev: &str) -> bool {
    rev.len() == 40 && rev.bytes().all(|c| c.is_ascii_hexdigit())
}

fn folder(path: &str, repo: &str) -> String {
    let path = if path == "." { repo } else { path };
    path.rsplit('/').next().unwrap().to_owned()
}

/// An agent or command in a repository: a Markdown file in a folder named
/// `agents` or `commands`, or one category below it. This covers `.claude/`,
/// Claude Code plugins and the larger collections. Hooks are JSON files in a
/// `hooks` folder, as in a plugin's `hooks/hooks.json`.
fn document_kind(path: &str) -> Option<&'static str> {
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

/// Cut a long description after a whole word.
fn clip(text: &str) -> String {
    let Some((end, _)) = text.char_indices().nth(600) else {
        return text.into();
    };
    whole(&text[..end])
}

fn whole(cut: &str) -> String {
    let cut = cut.rsplit_once(' ').map_or(cut, |(words, _)| words);
    format!("{}…", cut.trim_end_matches([' ', ',', '.', ';', ':']))
}

/// Keep the first paragraph of a directory's description. Some include long
/// examples, and some escape their line breaks.
fn summary(text: Option<&str>) -> Option<String> {
    let text = text?.replace("\\n", "\n");
    let end = [text.find("<example>"), text.find("\n\n")]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or(text.len());
    let text = text[..end].split_whitespace().collect::<Vec<_>>().join(" ");
    (!text.is_empty()).then(|| clip(&text))
}

/// A directory entry for an agent or command file on GitHub. As with skill
/// directories, the URL only locates the file. RigRune reads it from GitHub.
fn github_document(url: Option<&str>, kind: &str) -> Option<Value> {
    let (repo, location) = url?
        .strip_prefix("https://github.com/")?
        .split_once("/blob/")?;
    let (_, path) = location.split_once('/')?;
    let path = percent_encoding::percent_decode_str(path)
        .decode_utf8()
        .ok()?;
    if !valid_repo(repo) || !valid_folder(&path) || document_kind(&path) != Some(kind) {
        return None;
    }
    let file = path.rsplit('/').next()?;
    let name = file
        .strip_suffix(".md")
        .or_else(|| file.strip_suffix(".json"))?;
    Some(json!({"name":name,"repo":repo,"path":path,"kind":kind}))
}

/// Point every command in a hooks object at scripts in the library.
fn relocate(value: &mut Value, moves: &[(String, String)]) {
    match value {
        Value::Object(map) => {
            for (key, v) in map.iter_mut() {
                if key == "command"
                    && let Some(command) = v.as_str()
                {
                    *v = json!(crate::hooks::relocate(command, moves));
                } else {
                    relocate(v, moves)
                }
            }
        }
        Value::Array(list) => list.iter_mut().for_each(|v| relocate(v, moves)),
        _ => (),
    }
}

// The fast path holds just a Git tree. An archive supplies the same index
// plus file contents for installation or resolving nonstandard folder names.
#[derive(Default)]
struct Repository {
    repo: String,
    revision: String,
    paths: BTreeSet<String>,
    files: BTreeMap<String, Option<u64>>,
    contents: BTreeMap<String, Vec<u8>>,
    executables: BTreeSet<String>,
}

/// Files an agent could run: executables, scripts and native binaries.
/// Reviewers see these called out before installing a skill.
fn runnable(path: &str, executable: bool) -> bool {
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
            if ty.is_file() && file.size() <= 2_000_000 {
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
        Ok(tree)
    }

    fn read(&self, path: &str, file: &str) -> Result<Vec<u8>> {
        let key = if path == "." {
            file.into()
        } else {
            format!("{path}/{file}")
        };
        ensure!(
            matches!(self.files.get(&key), Some(Some(0..=2_000_000))),
            "Missing, linked or oversized file"
        );
        if let Some(data) = self.contents.get(&key) {
            return Ok(data.clone());
        }
        let encoded = encode_path(&key);
        fetch(
            &format!(
                "https://raw.githubusercontent.com/{}/{}/{encoded}",
                self.repo, self.revision
            ),
            2_000_000,
        )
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

    // A nested SKILL.md starts a separate skill, including in root-level repositories.
    fn members<'a>(&'a self, path: &str) -> impl Iterator<Item = (&'a str, Option<u64>)> {
        let prefix = if path == "." {
            String::new()
        } else {
            format!("{path}/")
        };
        self.files.iter().filter_map(move |(key, size)| {
            let sub = key.strip_prefix(&prefix)?;
            if sub
                .match_indices('/')
                .any(|(i, _)| self.paths.contains(&key[..prefix.len() + i]))
            {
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

    /// A hook file in a catalog's format: Claude Code's, with the scripts it
    /// installs listed under `supportingFiles`, relative to the file.
    fn hook(&self, path: &str) -> Result<(Value, Vec<(String, String)>)> {
        let text = String::from_utf8(self.read(".", path)?)
            .ok()
            .context("Hooks must be UTF-8 text")?;
        crate::hooks::parse_library(&text)?;
        let doc: Value = serde_json::from_str(&text)?;
        let mut scripts = Vec::new();
        for item in doc["supportingFiles"].as_array().into_iter().flatten() {
            let source = item["source"].as_str().context("Missing script path")?;
            ensure!(
                safe_path(source) && crate::hooks::quote(source) == source,
                "Unsupported script path: {source}"
            );
            let destination = item["destination"].as_str().unwrap_or_default();
            scripts.push((source.to_owned(), destination.to_owned()));
        }
        ensure!(scripts.len() <= 64, "Too many hook scripts");
        Ok((doc, scripts))
    }

    fn hook_preview(&self, path: &str, file: Option<&str>, mut result: Value) -> Result<Value> {
        let file_name = path.rsplit('/').next().unwrap_or(path);
        let dir = path.rsplit_once('/').map_or(".", |(dir, _)| dir);
        let (doc, scripts) = self.hook(path)?;
        let mut files = vec![file_name.to_owned()];
        files.extend(scripts.iter().map(|(source, _)| source.clone()));
        let document =
            match file {
                None => serde_json::to_string_pretty(&doc)?,
                Some(f) if f == file_name => serde_json::to_string_pretty(&doc)?,
                Some(f) if files.iter().any(|s| s == f) => String::from_utf8(self.read(dir, f)?)
                    .ok()
                    .context("Hook scripts must be UTF-8 text")?,
                Some(_) => anyhow::bail!("Unknown hook file"),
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
        const TOTAL_LIMIT: u64 = 64 * 1024 * 1024;
        const PORTABLE_LIMIT: u64 = 6 * 1024 * 1024;
        let mut remaining = TOTAL_LIMIT;
        let mut count = 0;
        for dir in &pack.paths {
            if self.document(dir) == Some("Hook") {
                let file = dir.rsplit('/').next().unwrap_or(dir);
                let stem = file.trim_end_matches(".json");
                let folder = dir.rsplit_once('/').map_or(".", |(d, _)| d);
                let (mut doc, scripts) = self.hook(dir)?;
                let mut moves = Vec::new();
                for (source, destination) in scripts {
                    let size = self
                        .files
                        .get(&format!("{folder}/{source}"))
                        .copied()
                        .flatten();
                    remaining = remaining
                        .checked_sub(size.unwrap_or_default())
                        .context("Selection exceeds 64 MiB")?;
                    let body = String::from_utf8(self.read(folder, &source)?)
                        .ok()
                        .filter(|s| !s.contains('\0'))
                        .context("Hook scripts must be text")?;
                    let target = format!("${{CLAUDE_PLUGIN_ROOT}}/hooks/{stem}/{source}");
                    if !destination.is_empty() {
                        moves.push((destination, target));
                    }
                    pack.hook_files.insert(format!("{stem}/{source}"), body);
                }
                if let Some(map) = doc.as_object_mut() {
                    map.remove("supportingFiles");
                }
                relocate(&mut doc["hooks"], &moves);
                let text = serde_json::to_string_pretty(&doc)? + "\n";
                ensure!(
                    pack.hooks.insert(file.to_owned(), text).is_none(),
                    "Two selected hooks are named {stem}"
                );
                continue;
            }
            if let Some(kind) = self.document(dir) {
                let name = dir.rsplit('/').next().unwrap_or(dir).to_owned();
                remaining = remaining
                    .checked_sub(self.files[dir].unwrap_or_default())
                    .context("Selection exceeds 64 MiB")?;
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
                ensure!(
                    safe_path(sub) && size.is_some(),
                    "Selected skill contains a link or unsafe file: {sub}"
                );
                count += 1;
                ensure!(count <= 4096, "Too many skill files");
                remaining = remaining
                    .checked_sub(size.unwrap())
                    .context("Selection exceeds 64 MiB")?;
                let bytes = self.read(dir, sub)?;
                let text = std::str::from_utf8(&bytes)
                    .ok()
                    .filter(|s| !s.contains('\0'));
                if sub == "SKILL.md" {
                    files.insert(sub.into(), skill_text(text)?.to_owned());
                } else if let Some(text) = text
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
    // A small skill in a very large repository does not need a full archive.
    // Bound the number of raw requests for larger, asset-heavy skills.
    if paths.len() == 1
        && let Some(path) = paths.first()
        && path != "."
        && let Ok(tree) = Repository::tree(repo, rev, Some(index_folder(path)))
        && (tree.document(path).is_some() || tree.members(path).take(7).count() <= 6)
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
    repository(repo, rev, true)
}

pub fn download(
    repo: &str,
    revision: Option<String>,
    mut paths: BTreeSet<String>,
    name: Option<String>,
) -> Result<Package> {
    let rev = revision.as_deref().unwrap_or("HEAD");
    let tree = selection_tree(repo, rev, &paths)?;
    if paths.is_empty() {
        paths.insert(tree.resolve(&name.context("Choose a skill")?)?.0);
    }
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
    fn directories_keep_github_paths_and_page_independently() -> Result<()> {
        let item = json!({"name":"panel","description":"Make panels","githubUrl":"https://github.com/Org/Tools/tree/main/.agents/skills/panel%20ui"});
        let items = json!([item,{"name":"unsafe","githubUrl":"https://github.com/org/tools/tree/main/%2E%2E/file"},{"name":"external","githubUrl":"https://github.com.example/org/tools/tree/main/folder"}]);
        let mp = directory(
            "skillsmp",
            0,
            &json!({"data":{"skills":items,"pagination":{"hasNext":true}}}),
        )?;
        let agent = directory("agentskills", 1, &json!({"skills":items,"total":103}))?;
        assert_eq!(
            mp["results"],
            json!([{"name":"panel","repo":"Org/Tools","path":".agents/skills/panel ui","description":"Make panels"}])
        );
        assert_eq!(mp["results"], agent["results"]);
        assert_eq!(mp["more"], true);
        assert_eq!(agent["more"], false);
        assert!(directory("skillsmp", 0, &json!({"success":false})).is_err());
        Ok(())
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
        let mut tree = fixture(&[
            ("skills/taste-skill/SKILL.md", doc),
            ("skills/taste-skill/assets/image.png", data),
            ("skills/taste-skill/sub/SKILL.md", b"Nested"),
            ("other/SKILL.md", b"Sibling"),
        ])?;
        let name = "design-taste-frontend";
        let preview = tree.preview(Some(name), &BTreeSet::new(), None)?;
        assert_eq!(preview["path"], "skills/taste-skill");
        assert_eq!(preview["files"], json!(["SKILL.md", "assets/image.png"]));
        assert_eq!(preview["document"], std::str::from_utf8(doc)?);
        let paths = BTreeSet::from(["skills/taste-skill".into()]);
        assert!(tree.preview(Some(name), &paths, Some("assets/image.png"))?["document"].is_null());
        assert!(tree.resolve("removed").is_err());
        let root = tempfile::tempdir()?;
        let mut state = crate::State::default();
        let pack = tree.package(paths.clone())?;
        let dir = crate::package::record(root.path(), &pack, "Test", &mut state)?;
        assert_eq!(fs::read(dir.join("taste-skill/assets/image.png"))?, data);
        assert!(!dir.join("other").exists());
        assert!(!dir.join("taste-skill/sub").exists());
        assert_eq!(state.imported[&dir].paths, paths);
        let inventory = crate::inventory::scan_source(&dir)?;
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
    fn root_skill_isolated_from_nested_skills_and_invalid_selections_rejected() -> Result<()> {
        let mut tree = fixture(&[
            ("SKILL.md", b"---\nname: custom\n---"),
            ("child/SKILL.md", b"---\nname: custom\n---"),
            ("broken/SKILL.md", b"\xff"),
            ("unsafe/SKILL.md", b"test"),
            ("unsafe/.env", b"private"),
        ])?;
        assert!(tree.resolve("custom").is_err());
        assert_eq!(tree.resolve("tools")?.0, ".");
        let pack = tree.package(BTreeSet::from([".".into()]))?;
        assert_eq!(pack.skills["tools"].len(), 1);
        for path in ["broken", "unsafe", "unknown"] {
            assert!(tree.package(BTreeSet::from([path.into()])).is_err());
        }
        tree.add("child/link".into(), None)?;
        assert!(tree.package(BTreeSet::from(["child".into()])).is_err());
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

    #[test]
    fn agent_directories_point_at_github_files_of_the_same_kind() {
        let source =
            Some("https://github.com/Org/Agents/blob/main/cli/agents/quality/code%20review.md");
        assert!(github_document(source, "Agent").is_none());
        let source = Some("https://github.com/Org/Agents/blob/main/cli/agents/quality/reviewer.md");
        assert_eq!(
            github_document(source, "Agent"),
            Some(
                json!({"name":"reviewer","repo":"Org/Agents","path":"cli/agents/quality/reviewer.md","kind":"Agent"})
            )
        );
        assert!(github_document(source, "Command").is_none());
        assert!(
            github_document(
                Some("https://github.com/Org/Agents/tree/main/agents"),
                "Agent"
            )
            .is_none()
        );
        assert_eq!(
            summary(Some(
                "Use for reviews. Specifically:\\n\\n<example>user: hi</example>"
            ))
            .as_deref(),
            Some("Use for reviews. Specifically:")
        );
    }
}
