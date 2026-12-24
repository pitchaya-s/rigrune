//! Lists that publish a whole file and have no search of their own. RigRune
//! keeps each one for a while and searches it here, so these sites never see
//! what someone looks for.
use super::{directories::*, discovery::*, registry};
use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::{
    cmp::Reverse,
    sync::{Arc, Mutex, PoisonError},
    time::Instant,
};

const FRESH_SECONDS: u64 = 900;
const PAGE: usize = 100;
/// Anthropic reviews both. The first is its own selection.
const PLUGINS: [&str; 2] = [
    "anthropics/claude-plugins-official",
    "anthropics/claude-plugins-community",
];

struct Listing {
    /// What a search looks through, in lower case.
    text: String,
    entry: Value,
}
type Listings = Arc<Vec<Listing>>;
type Load = fn() -> Result<Vec<Listing>>;
/// The lock stays held while a list downloads. Two topics are often searched
/// at once, and the second waits for the same download.
type Held = Mutex<Option<(Instant, Listings)>>;

pub(super) fn search(source: &str, query: &str, page: u32) -> Option<Result<Value>> {
    static TEMPLATES: Held = Mutex::new(None);
    static PLUGINS: Held = Mutex::new(None);
    static COPILOT: Held = Mutex::new(None);
    static DOCKER: Held = Mutex::new(None);
    let (held, load): (&Held, Load) = match source {
        "aitmpl" => (&TEMPLATES, templates),
        "plugins" => (&PLUGINS, plugins),
        "copilot" => (&COPILOT, copilot),
        "docker" => (&DOCKER, docker),
        _ => return None,
    };
    Some(list(held, load).map(|listings| find(source, &listings, query, page as usize)))
}

fn list(held: &Held, load: Load) -> Result<Listings> {
    let mut held = held.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((at, listings)) = held.as_ref()
        && at.elapsed().as_secs() < FRESH_SECONDS
    {
        return Ok(listings.clone());
    }
    let listings = Arc::new(load()?);
    *held = Some((Instant::now(), listings.clone()));
    Ok(listings)
}

fn find(source: &str, listings: &[Listing], query: &str, page: usize) -> Value {
    let query = query.to_lowercase();
    let terms = query.split_whitespace().collect::<Vec<_>>();
    let mut found = listings
        .iter()
        .filter(|item| terms.iter().all(|term| item.text.contains(term)))
        .map(|item| &item.entry)
        .collect::<Vec<_>>();
    // What someone types is most often a name.
    found.sort_by_cached_key(|entry| {
        let named = ["name", "title"]
            .iter()
            .filter_map(|key| entry[*key].as_str())
            .any(|name| {
                let name = name.to_lowercase();
                terms.iter().all(|term| name.contains(term))
            });
        (Reverse(named), Reverse(entry["installs"].as_u64()))
    });
    let start = page * PAGE;
    let more = found.len() > start + PAGE;
    let results = found.into_iter().skip(start).take(PAGE).collect::<Vec<_>>();
    json!({"source": source, "results": results, "more": more})
}

fn listing(entry: Value, fields: &[&Value]) -> Listing {
    let mut words = vec![];
    for field in [&entry["name"], &entry["title"], &entry["description"]]
        .into_iter()
        .chain(fields.iter().copied())
    {
        words.extend(field.as_str());
        words.extend(
            field
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str),
        );
    }
    Listing {
        text: words.join(" ").to_lowercase(),
        entry,
    }
}

fn read(url: &str, limit: usize) -> Result<Value> {
    Ok(serde_json::from_slice(&fetch(url, limit)?)?)
}

/// aitmpl.com's agents, commands and hooks.
fn templates() -> Result<Vec<Listing>> {
    let mut listings = Vec::new();
    for (kind, file) in [
        ("Agent", "agents"),
        ("Command", "commands"),
        ("Hook", "hooks"),
    ] {
        let url = format!("https://www.aitmpl.com/api/v1/catalog/{file}.json");
        let doc = read(&url, 6_000_000)?;
        let items = doc["components"]
            .as_array()
            .context("Invalid catalog response")?;
        listings.extend(items.iter().filter_map(|item| {
            let mut entry = github_document(item["urls"]["source"].as_str(), kind)?;
            if let Some(text) = summary(item["description"].as_str()) {
                entry["description"] = json!(text);
            }
            entry["installs"] = json!(item["downloads"].as_u64().unwrap_or(0));
            Some(listing(entry, &[&item["category"], &item["keywords"]]))
        }));
    }
    Ok(listings)
}

/// The plugins in Anthropic's two marketplaces for Claude Code. A plugin is a
/// folder of skills, agents, commands, hooks and MCP servers.
fn plugins() -> Result<Vec<Listing>> {
    let load = |marketplace: &str| -> Result<Vec<Listing>> {
        let url = format!(
            "https://raw.githubusercontent.com/{marketplace}/HEAD/.claude-plugin/marketplace.json"
        );
        let doc = read(&url, 8_000_000)?;
        let items = doc["plugins"]
            .as_array()
            .context("Invalid marketplace response")?;
        Ok(items
            .iter()
            .filter_map(|item| plugin(marketplace, item))
            .collect())
    };
    let [first, second] = PLUGINS.map(load);
    // One of them is better than none.
    let mut listings = match (first, second) {
        (Ok(mut first), Ok(second)) => {
            first.extend(second);
            first
        }
        (Ok(one), _) | (_, Ok(one)) => one,
        (Err(error), _) => return Err(error),
    };
    let mut seen = std::collections::BTreeSet::new();
    listings.retain(|item| {
        seen.insert([&item.entry["repo"], &item.entry["path"]].map(Value::to_string))
    });
    Ok(listings)
}

fn plugin(marketplace: &str, item: &Value) -> Option<Listing> {
    // Language servers only work in Claude Code.
    if item.get("lspServers").is_some() {
        return None;
    }
    let source = &item["source"];
    let (repo, path) = match source.as_str() {
        Some(folder) => (marketplace, folder),
        None => (
            source["repo"].as_str().or_else(|| source["url"].as_str())?,
            source["path"].as_str().unwrap_or_default(),
        ),
    };
    let repo = repo
        .trim_start_matches("https://github.com/")
        .trim_end_matches('/')
        .trim_end_matches(".git");
    let path = match path.trim_start_matches("./").trim_matches('/') {
        "" => ".",
        path => path,
    };
    if !valid_repo(repo) || !valid_folder(path) {
        return None;
    }
    let mut entry = json!({
        "kind": "Plugin",
        "name": title(&item["name"])?,
        "repo": repo,
        "path": path,
    });
    if let Some(title) = title(&item["displayName"]) {
        entry["title"] = json!(title);
    }
    if let Some(text) = summary(item["description"].as_str()) {
        entry["description"] = json!(text);
    }
    // Anthropic reviewed this commit. Later ones may differ.
    if let Some(commit) = source["sha"].as_str().filter(|sha| valid_revision(sha)) {
        entry["revision"] = json!(commit);
    }
    Some(listing(
        entry,
        &[&item["category"], &item["tags"], &item["keywords"]],
    ))
}

/// GitHub's own collection of skills for Copilot, which any harness can use.
fn copilot() -> Result<Vec<Listing>> {
    let doc = read(
        "https://awesome-copilot.github.com/data/skills.json",
        6_000_000,
    )?;
    let items = doc["items"]
        .as_array()
        .context("Invalid catalog response")?;
    Ok(items
        .iter()
        .filter_map(|item| {
            let path = item["path"].as_str().filter(|path| valid_folder(path))?;
            let mut entry = json!({
                "name": path.rsplit('/').next()?,
                "repo": "github/awesome-copilot",
                "path": path,
            });
            if let Some(text) = summary(item["description"].as_str()) {
                entry["description"] = json!(text);
            }
            Some(listing(entry, &[&item["title"]]))
        })
        .collect())
}

/// Docker's catalog of MCP servers, most of them in containers it builds.
fn docker() -> Result<Vec<Listing>> {
    let body = fetch(
        "https://desktop.docker.com/mcp/catalog/v3/catalog.yaml",
        4_000_000,
    )?;
    let doc: Value = serde_saphyr::from_str(std::str::from_utf8(&body)?)?;
    let servers = doc["registry"]
        .as_object()
        .context("Invalid catalog response")?;
    Ok(servers
        .iter()
        .filter_map(|(key, item)| {
            let mut entry = registry::docker(key, item)?;
            if let Some(title) = title(&item["title"]) {
                entry["title"] = json!(title);
            }
            if let Some(text) = summary(item["description"].as_str()) {
                entry["description"] = json!(text);
            }
            Some(listing(
                entry,
                &[&item["metadata"]["category"], &item["metadata"]["tags"]],
            ))
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugins_point_at_a_folder_on_github() {
        let read = |source: Value| {
            let item = json!({"name": "helper", "source": source});
            plugin(PLUGINS[0], &item).map(|listing| {
                let [repo, path, revision] =
                    ["repo", "path", "revision"].map(|key| listing.entry[key].clone());
                json!([repo, path, revision])
            })
        };
        let commit = "a".repeat(40);
        assert_eq!(
            read(json!("./plugins/helper")),
            Some(json!([PLUGINS[0], "plugins/helper", null]))
        );
        assert_eq!(
            read(
                json!({"source": "git-subdir", "url": "https://github.com/org/tools.git",
                "path": "/kits/helper/", "ref": "main", "sha": commit})
            ),
            Some(json!(["org/tools", "kits/helper", commit]))
        );
        assert_eq!(
            read(json!({"source": "url", "url": "https://github.com/org/tools", "sha": "main"})),
            Some(json!(["org/tools", ".", null]))
        );
        for unsafe_source in [
            json!("./plugins/../../etc"),
            json!({"source": "url", "url": "https://gitlab.com/org/tools"}),
            json!({"source": "url", "url": "https://github.com.example/org/tools"}),
            json!({"source": "npm", "package": "helper"}),
        ] {
            assert_eq!(read(unsafe_source), None);
        }
    }
}
