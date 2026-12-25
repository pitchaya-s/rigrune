//! Search public directories. They only say where something is. RigRune
//! reads the actual files from GitHub, at a commit it shows.
use super::{catalogs, discovery::*, registry};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};

pub fn search(query: &str, mcp: bool, source: Option<&str>, page: u32) -> Result<Value> {
    ensure!(
        (2..=96).contains(&query.len()),
        "Enter a search term between 2 and 96 bytes"
    );
    let q = query
        .bytes()
        .map(|c| format!("%{c:02X}"))
        .collect::<String>();
    let Some(source) = source else {
        if mcp {
            let url = "https://registry.modelcontextprotocol.io/v0.1/servers";
            let doc = read(&format!("{url}?search={q}&limit=100&version=latest"))?;
            return Ok(json!({"results": servers(&doc)?}));
        }
        let doc = read(&format!("https://skills.sh/api/search?q={q}&limit=200"))?;
        let skills = doc["skills"].as_array().context("Invalid skill index")?;
        let results = skills.iter().filter_map(|item| {
            let (name, repo) = (item["skillId"].as_str()?, item["source"].as_str()?);
            let installs = item["installs"].as_u64().unwrap_or(0);
            valid_repo(repo).then(|| json!({"name": name, "repo": repo, "installs": installs}))
        });
        return Ok(json!({"results": results.collect::<Vec<_>>()}));
    };
    ensure!(!mcp && page <= 10_000, "Invalid search options");
    if let Some(found) = catalogs::search(source, query, page) {
        return found;
    }
    match source {
        "claudeskills" => components(&q, page),
        "github" => {
            let url = "https://api.mcp.github.com/v0.1/servers";
            let doc = read(&format!("{url}?search={q}"))?;
            Ok(json!({"source": source, "results": servers(&doc)?}))
        }
        "skillsmp" => {
            let url = "https://skillsmp.com/api/v1/skills/search";
            let doc = read(&format!("{url}?q={q}&limit=50&page={}", page + 1))?;
            directory(source, page, &doc)
        }
        "agentskills" => {
            let url = "https://www.agentskills.in/api/skills";
            let doc = read(&format!("{url}?search={q}&limit=100&offset={}", page * 100))?;
            directory(source, page, &doc)
        }
        _ => anyhow::bail!("Unknown skill source"),
    }
}

fn read(url: &str) -> Result<Value> {
    Ok(serde_json::from_slice(&fetch(url, 3_000_000)?)?)
}

/// Servers as the MCP Registry lists them. GitHub's registry has the same form.
fn servers(doc: &Value) -> Result<Vec<Value>> {
    let items = doc["servers"]
        .as_array()
        .context("Invalid registry response")?;
    Ok(items
        .iter()
        .filter_map(|item| {
            let server = &item["server"];
            let name = server["name"].as_str()?;
            let remote = server["remotes"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|v| v["type"] == "streamable-http");
            let url = remote.and_then(|v| v["url"].as_str());
            Some(json!({
                "name": name,
                "description": server["description"].as_str().unwrap_or_default(),
                "url": url,
                "setup": match (url, remote) {
                    (Some(url), Some(remote)) => registry::remote(name, url, remote),
                    _ => registry::local(server),
                },
            }))
        })
        .collect())
}

/// A name to show, when it is short and plain.
pub(super) fn title(value: &Value) -> Option<&str> {
    value.as_str().map(str::trim).filter(|title| {
        !title.is_empty() && title.len() <= 200 && !title.chars().any(char::is_control)
    })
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
        let doc = read(&url)?;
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
            if let Some(title) = title(&item["name"]) {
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
        result["description"] = json!(if cut { whole(text) } else { clip(text, 600) });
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

/// The first `length` characters, cut after a whole word.
pub(crate) fn clip(text: &str, length: usize) -> String {
    let Some((end, _)) = text.char_indices().nth(length) else {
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
pub(super) fn summary(text: Option<&str>) -> Option<String> {
    let text = text?.replace("\\n", "\n");
    let end = [text.find("<example>"), text.find("\n\n")]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or(text.len());
    let text = text[..end].split_whitespace().collect::<Vec<_>>().join(" ");
    (!text.is_empty()).then(|| clip(&text, 600))
}

/// A directory entry for an agent or command file on GitHub. As with skill
/// directories, the URL only locates the file. RigRune reads it from GitHub.
pub(super) fn github_document(url: Option<&str>, kind: &str) -> Option<Value> {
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

#[cfg(test)]
mod tests {
    use super::*;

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
