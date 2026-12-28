//! Lets people name a resource, collection or project the way they think of
//! it. Scripts can keep using the IDs from `--json`.
use super::client::{Client, safe, text};
use anyhow::{Context, Result, bail};
use serde_json::Value;
use std::{collections::BTreeMap, path::Path};

/// `~/.claude.json#docs` for `mcp:/home/me/.claude.json#docs`.
pub(super) fn short(id: &str, home: &str) -> String {
    let path = ["native:", "mcp:", "hook:"]
        .iter()
        .find_map(|kind| id.strip_prefix(kind))
        .unwrap_or(id);
    match path.strip_prefix(home) {
        Some("") => "~".into(),
        Some(rest) if rest.starts_with('/') => format!("~{rest}"),
        _ => path.into(),
    }
}

/// What people call a resource. Agents and commands are used by name, as in
/// `/deploy`, so their file endings are left out.
pub(super) fn title(item: &Value) -> &str {
    let name = text(&item["name"]);
    if item["kind"] != "Agent" && item["kind"] != "Command" {
        return name;
    }
    let endings = [".md", ".toml", ".json", ".yaml", ".yml"];
    let Some(stem) = endings.iter().find_map(|end| name.strip_suffix(end)) else {
        return name;
    };
    let copilot = [".agent", ".prompt"];
    let short = copilot.iter().find_map(|end| stem.strip_suffix(end));
    short.unwrap_or(stem)
}

/// Shorten home, and the digests that library folders are named after.
pub(super) fn compact(message: &str, home: &str) -> String {
    let mut message = message.replace(&format!("{home}/"), "~/");
    for folder in ["/bundles/", "/skills/"] {
        let mut parts = message.split(folder);
        let mut out = parts.next().unwrap_or_default().to_owned();
        for part in parts {
            out += folder;
            let digest = part.bytes().take_while(u8::is_ascii_hexdigit).count();
            if digest == 64 {
                out = out + &part[..8] + "…" + &part[64..];
            } else {
                out += part;
            }
        }
        message = out;
    }
    message
}

/// "review", "review and ship", "review, ship and 3 more".
pub(super) fn listed(names: &[String]) -> String {
    match names {
        [] => "nothing".into(),
        [one] => one.clone(),
        [first @ .., last] if names.len() <= 4 => format!("{} and {last}", first.join(", ")),
        _ => format!("{} and {} more", names[..3].join(", "), names.len() - 3),
    }
}

/// A name as someone would type it in a shell.
pub(super) fn typed(name: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._-+@:~".contains(c);
    if !name.is_empty() && name.chars().all(plain) {
        return name.into();
    }
    format!("'{}'", safe(name).replace('\'', "'\\''"))
}

pub(super) fn counted(n: usize, noun: &str) -> String {
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
}

/// A shared MCP server is one resource, however many harnesses have an entry
/// for it. Keep the entry the server goes by, or the first one.
pub(super) fn one_per_server<'a>(scan: &Value, items: &mut Vec<&'a Value>) {
    let server = |item: &'a Value| scan["inventory"]["shared"][text(&item["id"])].as_str();
    let mut kept = BTreeMap::<_, &str>::new();
    for item in items.iter() {
        if let Some(server) = server(item) {
            let id = text(&item["id"]);
            let entry = kept.entry(server).or_insert(id);
            if id == server {
                *entry = id;
            }
        }
    }
    items.retain(|item| server(item).is_none_or(|server| kept[server] == text(&item["id"])));
}

/// A scan, for looking names up in.
pub(super) struct Names<'a> {
    scan: &'a Value,
    pub home: &'a str,
    c: &'a Client,
}

impl<'a> Names<'a> {
    pub fn new(c: &'a Client, scan: &'a Value) -> Self {
        Self {
            scan,
            home: text(&scan["home"]),
            c,
        }
    }

    fn items(&self) -> impl Iterator<Item = &'a Value> {
        self.scan["inventory"]["items"]
            .as_array()
            .into_iter()
            .flatten()
    }

    pub fn of(&self, id: &str) -> String {
        self.items()
            .find(|item| item["id"] == id)
            .map_or_else(|| short(id, self.home), |item| title(item).into())
    }

    /// The ID of one resource, from its ID, its path or its name.
    pub fn resource(&self, word: &str) -> Result<String> {
        self.among(word, "resource", "", "list", &|_| true)
    }

    pub fn server(&self, word: &str) -> Result<String> {
        let server = |item: &Value| item["kind"] == "MCP";
        self.among(word, "MCP server", "", "mcp list", &server)
    }

    pub fn member(&self, word: &str, group: &str) -> Result<String> {
        let members = &self.scan["memberships"][group];
        let list = format!("collections {}", typed(group));
        self.among(word, "resource", &format!(" in {group}"), &list, &|item| {
            members.get(text(&item["id"])).is_some()
        })
    }

    /// `noun` and `place` say what was looked for, and `list` shows it.
    fn among(
        &self,
        word: &str,
        noun: &str,
        place: &str,
        list: &str,
        fits: &dyn Fn(&Value) -> bool,
    ) -> Result<String> {
        if let Some(item) = self.items().find(|item| item["id"] == word) {
            return Ok(text(&item["id"]).into());
        }
        let path = self.path(word);
        let path = path.strip_suffix("/SKILL.md").unwrap_or(&path);
        let is_path = |item: &Value| {
            short(text(&item["id"]), self.home) == path
                || short(text(&item["path"]), self.home) == path
        };
        let is_name = |item: &Value| {
            text(&item["name"]).eq_ignore_ascii_case(word) || title(item).eq_ignore_ascii_case(word)
        };
        let find = |matches: &dyn Fn(&Value) -> bool| {
            let found = self.items().filter(|item| fits(item) && matches(item));
            found.collect::<Vec<_>>()
        };
        let mut found = find(&is_path);
        if found.is_empty() {
            found = find(&is_name);
            // A collection can have one entry of a shared server or several.
            if place.is_empty() {
                one_per_server(self.scan, &mut found);
            }
        }
        match found.as_slice() {
            [item] => Ok(text(&item["id"]).into()),
            [] => {
                let close = word.to_lowercase();
                let close = self
                    .items()
                    .filter(|item| fits(item))
                    .map(title)
                    .find(|name| name.to_lowercase().contains(&close));
                match close {
                    Some(name) => bail!("No {noun} called {word}{place}. Did you mean {name}?"),
                    None => bail!("No {noun} called {word}{place}. See rigrune {list}"),
                }
            }
            many => {
                let choices = many.iter().map(|item| {
                    let id = short(text(&item["id"]), self.home);
                    let shared = &self.scan["inventory"]["shared"][text(&item["id"])];
                    let shared = if shared.is_string() { ", shared" } else { "" };
                    format!("\n  {:12} {}{shared}", text(&item["kind"]), safe(&id))
                });
                bail!(
                    "{} {noun}s are called {word}. Use the path of the one you mean:{}",
                    many.len(),
                    choices.collect::<String>()
                )
            }
        }
    }

    /// A path as `short` writes it. A relative one starts from this folder.
    fn path(&self, word: &str) -> String {
        let relative = word.starts_with('.') || word.contains('/') && !word.starts_with(['/', '~']);
        let absolute = match std::path::absolute(word) {
            Ok(path) if self.c.host.is_none() && relative => path,
            _ => word.into(),
        };
        // The scan lists resources where they really are.
        let real = absolute
            .canonicalize()
            .ok()
            .filter(|_| self.c.host.is_none());
        let path = real.unwrap_or(absolute);
        short(&path.to_string_lossy(), self.home)
    }

    pub fn group(&self, word: &str) -> Result<String> {
        let groups = self.scan["catalog"]["groups"]
            .as_array()
            .context("Missing collections")?
            .iter()
            .map(text)
            .collect::<Vec<_>>();
        if groups.contains(&word) {
            return Ok(word.into());
        }
        let similar = |name: &&&str| name.eq_ignore_ascii_case(word);
        let mut close = groups.iter().filter(similar);
        match (close.next(), close.next()) {
            (Some(name), None) => return Ok((*name).into()),
            (Some(_), Some(_)) => {}
            // One in a folder also goes by its own name.
            _ => {
                let own = |name: &&&str| {
                    let last = name.rsplit_once('/').map(|(_, last)| last);
                    last.is_some_and(|last| last.eq_ignore_ascii_case(word))
                };
                let mut inside = groups.iter().filter(own);
                if let (Some(name), None) = (inside.next(), inside.next()) {
                    return Ok((*name).into());
                }
            }
        }
        if groups.is_empty() {
            bail!(self.c.hint(format!(
                "No collection called {word}. Create it with rigrune collection create {}",
                typed(word)
            )));
        }
        let names = groups.iter().map(|s| safe(s)).collect::<Vec<_>>();
        bail!("No collection called {word}. You have {}", listed(&names))
    }

    /// A project from its path, or from the end of it: `web`, `packages/web`.
    pub fn project(&self, path: &Path) -> Result<String> {
        let projects = self.scan["catalog"]["projects"].as_array();
        let projects = projects.into_iter().flatten().map(text).collect::<Vec<_>>();
        // A remote path can't be resolved here, and neither can a deleted one.
        let real = path.canonicalize().ok().filter(|_| self.c.host.is_none());
        let full = match &real {
            Some(real) => real.to_owned(),
            None if self.c.host.is_none() => std::path::absolute(path)?,
            None => path.to_owned(),
        };
        let full = full.to_string_lossy().into_owned();
        if projects.contains(&&*full) {
            return Ok(full);
        }
        let end = path.is_relative() && !path.as_os_str().is_empty();
        let named = projects
            .iter()
            // A folder that is here stands for itself, not for another project.
            .filter(|project| end && real.is_none() && Path::new(project).ends_with(path))
            .collect::<Vec<_>>();
        match named.as_slice() {
            [project] => Ok((**project).into()),
            [] => bail!(self.c.hint(format!(
                "{} isn't one of your projects. Add it with rigrune path project {}",
                short(&full, self.home),
                typed(&full)
            ))),
            many => {
                let paths = many.iter().map(|path| safe(&short(path, self.home)));
                bail!(
                    "You have {} projects called {}: {}",
                    many.len(),
                    path.display(),
                    listed(&paths.collect::<Vec<_>>())
                )
            }
        }
    }

    /// The innermost project that a resource's file is in.
    pub fn around(&self, id: &str) -> Option<String> {
        let path = text(&self.items().find(|item| item["id"] == id)?["path"]);
        let projects = self.scan["catalog"]["projects"].as_array()?.iter();
        projects
            .map(text)
            .filter(|project| Path::new(path).starts_with(project))
            .max_by_key(|project| project.len())
            .map(Into::into)
    }

    /// A scope that resources are listed under.
    pub fn location(&self, word: String) -> String {
        if ["Home", "Source", "Managed", "Paused"].contains(&&*word) {
            return word;
        }
        self.project(Path::new(&word)).unwrap_or(word)
    }

    pub fn place(&self, project: Option<&str>) -> String {
        project.map_or_else(|| "Home".into(), |path| short(path, self.home))
    }
}

#[test]
fn names_paths_and_ids_find_the_same_resource() {
    use serde_json::json;
    let scan = json!({
        "home": "/home/me",
        "memberships": {"Core": {"/home/me/.claude/skills/review": {}}},
        "catalog": {"groups": ["Core"], "projects": ["/srv/shop", "/srv/shop/packages/web", "/srv/blog/web"]},
        "inventory": {"items": [
            {"id": "/home/me/.claude/skills/review", "path": "/home/me/.claude/skills/review", "name": "review", "kind": "Skill"},
            {"id": "/home/me/.codex/skills/review", "path": "/home/me/.codex/skills/review", "name": "review", "kind": "Skill"},
            {"id": "native:/home/me/.claude/agents/checker.md", "path": "/home/me/.claude/agents/checker.md", "name": "checker.md", "kind": "Agent"},
            {"id": "mcp:/home/me/.claude.json#docs", "path": "/home/me/.claude.json", "name": "docs", "kind": "MCP"},
            {"id": "mcp:/home/me/.claude.json#web", "path": "/home/me/.claude.json", "name": "web", "kind": "MCP"},
        ]},
    });
    let client = Client {
        host: Some("lab".into()),
        identity: None,
        json: false,
    };
    let names = Names {
        scan: &scan,
        home: "/home/me",
        c: &client,
    };
    let review = "/home/me/.claude/skills/review";
    for word in [
        review,
        "~/.claude/skills/review",
        "~/.claude/skills/review/SKILL.md",
    ] {
        assert_eq!(names.resource(word).unwrap(), review);
    }
    // Only one of the two is in the collection.
    assert_eq!(names.member("review", "Core").unwrap(), review);
    let error = names.resource("review").unwrap_err().to_string();
    assert!(error.contains("~/.codex/skills/review"), "{error}");
    let checker = "native:/home/me/.claude/agents/checker.md";
    assert_eq!(names.resource("Checker").unwrap(), checker);
    let docs = "mcp:/home/me/.claude.json#docs";
    assert_eq!(names.server("docs").unwrap(), docs);
    assert_eq!(names.resource("~/.claude.json#docs").unwrap(), docs);
    assert!(names.resource("~/.claude.json").is_err());
    assert!(names.server("review").is_err());
    assert_eq!(names.group("core").unwrap(), "Core");
    assert!(names.group("other").is_err());
    let library = format!("Link · /home/me/x/bundles/{}/tidy", "a".repeat(64));
    assert_eq!(
        compact(&library, "/home/me"),
        "Link · ~/x/bundles/aaaaaaaa…/tidy"
    );

    let project = |word: &str| names.project(Path::new(word)).ok();
    assert_eq!(project("shop").as_deref(), Some("/srv/shop"));
    let web = "/srv/shop/packages/web";
    assert_eq!(project("packages/web").as_deref(), Some(web));
    // Two projects end in web, and none is the folder /web.
    for word in ["web", "/web", "", "sho"] {
        assert_eq!(project(word), None, "{word}");
    }
}
