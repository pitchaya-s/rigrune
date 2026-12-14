use crate::package::{Files, Package, safe_path};
use anyhow::{Context, Result, ensure};
use flate2::read::GzDecoder;
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    io::Read,
    process::{Command, Stdio},
};

fn fetch(url: &str, limit: usize) -> Result<Vec<u8>> {
    let mut child = Command::new("/usr/bin/curl")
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
            "--",
            url,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .context("Install curl to browse online sources")?;
    let mut bytes = Vec::new();
    child
        .stdout
        .take()
        .unwrap()
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        child.wait()?.success() && bytes.len() <= limit,
        "Download failed. Check the repository, network, rate limits or size."
    );
    Ok(bytes)
}

pub fn search(query: &str, mcp: bool) -> Result<Value> {
    ensure!(
        (2..=96).contains(&query.len()),
        "Enter a search term between 2 and 96 bytes"
    );
    let q = query
        .bytes()
        .map(|c| format!("%{c:02X}"))
        .collect::<String>();
    let url = if mcp {
        format!("https://registry.modelcontextprotocol.io/v0.1/servers?search={q}&limit=30")
    } else {
        format!("https://skills.sh/api/search?q={q}&limit=30")
    };
    let doc: Value = serde_json::from_slice(&fetch(&url, 3_000_000)?)?;
    let mut results = Vec::new();
    if mcp {
        for item in doc["servers"]
            .as_array()
            .context("Invalid registry response")?
        {
            let server = &item["server"];
            let url = server["remotes"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|v| v["type"] == "streamable-http")
                .and_then(|v| v["url"].as_str());
            if let Some(name) = server["name"].as_str() {
                results.push(json!({"name":name,"description":server["description"].as_str().unwrap_or_default(),"url":url}));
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

fn valid_repo(repo: &str) -> bool {
    repo.split('/').count() == 2 && repo.split('/').all(crate::deploy::valid_name)
}

pub fn browse(repo: &str, revision: Option<String>, paths: BTreeSet<String>) -> Result<Value> {
    ensure!(valid_repo(repo), "Use a GitHub owner/repository pair");
    let rev = match revision {
        Some(rev) => rev,
        None => {
            let info: Value = serde_json::from_slice(&fetch(
                &format!("https://api.github.com/repos/{repo}/commits/HEAD"),
                5_000_000,
            )?)?;
            info["sha"].as_str().context("Missing commit")?.to_owned()
        }
    };
    ensure!(
        rev.len() == 40 && rev.bytes().all(|c| c.is_ascii_hexdigit()),
        "Invalid Git revision"
    );
    let body = fetch(
        &format!("https://codeload.github.com/{repo}/tar.gz/{rev}"),
        32 * 1024 * 1024,
    )?;
    let mut archive = tar::Archive::new(GzDecoder::new(body.as_slice()).take(96 * 1024 * 1024));
    let mut found = BTreeSet::new();
    let mut pack = Package {
        format: 1,
        origin: Some(format!("{repo}@{rev}")),
        paths: paths.clone(),
        ..Default::default()
    };
    let mut remaining = 6_000_000u64;
    for (i, file) in archive.entries()?.enumerate() {
        ensure!(i < 40_000, "Repository contains too many files");
        let mut file = file?;
        if file.header().entry_type().is_dir() {
            continue;
        }
        let full = file
            .path()?
            .to_str()
            .context("Unsupported path encoding")?
            .to_owned();
        let Some((_, rel)) = full.split_once('/') else {
            continue;
        };
        if let Some(dir) = rel.strip_suffix("/SKILL.md") {
            found.insert(dir.to_owned());
        } else if rel == "SKILL.md" {
            found.insert(".".into());
        }
        for dir in &paths {
            let sub = if dir == "." {
                rel
            } else if let Some(path) = rel.strip_prefix(&format!("{dir}/")) {
                path
            } else {
                continue;
            };
            ensure!(
                file.header().entry_type().is_file() && safe_path(sub),
                "Selected skill contains a link or unsafe file"
            );
            ensure!(file.size() <= 2_000_000, "Skill file exceeds 2 MB");
            remaining = remaining
                .checked_sub(file.size())
                .context("Select fewer resources")?;
            let name = if dir == "." {
                repo.rsplit('/').next().unwrap()
            } else {
                dir.rsplit('/').next().unwrap()
            };
            let mut text = String::new();
            file.read_to_string(&mut text)
                .context("Only text-based skills can be imported")?;
            let files: &mut Files = pack.skills.entry(name.into()).or_default();
            ensure!(
                files.insert(sub.to_owned(), text).is_none(),
                "Overlapping paths or duplicate names"
            );
            break;
        }
    }
    if paths.is_empty() {
        return Ok(json!({"revision":rev,"paths":found}));
    }
    ensure!(
        paths.is_subset(&found) && pack.skills.len() == paths.len(),
        "Invalid or duplicate skill selection"
    );
    pack.check()?;
    Ok(json!({"package":pack}))
}
