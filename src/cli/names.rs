//! Lets people name a resource, collection or project the way they think of
//! it. Scripts can keep using the IDs from `--json`.
use super::client::{Client, safe, text};
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::path::Path;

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

/// Shorten home, and the digests that library folders are named after.
pub(super) fn compact(message: &str, home: &str) -> String {
    let message = message.replace(&format!("{home}/"), "~/");
    let mut parts = message.split("/bundles/");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        out += "/bundles/";
        let digest = part.bytes().take_while(u8::is_ascii_hexdigit).count();
        if digest == 64 {
            out = out + &part[..8] + "…" + &part[64..];
        } else {
            out += part;
        }
    }
    out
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

/// A scan, for looking names up in.
pub(super) struct Names<'a> {
    scan: &'a Value,
    pub home: &'a str,
    local: bool,
}

impl<'a> Names<'a> {
    pub fn new(c: &Client, scan: &'a Value) -> Self {
        Self {
            scan,
            home: text(&scan["home"]),
            local: c.host.is_none(),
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
            .map_or_else(|| short(id, self.home), |item| text(&item["name"]).into())
    }

    /// The ID of one resource, from its ID, its path or its name.
    pub fn resource(&self, word: &str) -> Result<String> {
        self.among(word, "", &|_| true)
    }

    pub fn server(&self, word: &str) -> Result<String> {
        self.among(word, " is an MCP server", &|item| item["kind"] == "MCP")
    }

    pub fn member(&self, word: &str, group: &str) -> Result<String> {
        let members = &self.scan["memberships"][group];
        self.among(word, &format!(" is in {group}"), &|item| {
            members.get(text(&item["id"])).is_some()
        })
    }

    fn among(&self, word: &str, limit: &str, fits: &dyn Fn(&Value) -> bool) -> Result<String> {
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
            let name = text(&item["name"]);
            name.eq_ignore_ascii_case(word)
                || name
                    .strip_suffix(".md")
                    .is_some_and(|name| name.eq_ignore_ascii_case(word))
        };
        let find = |matches: &dyn Fn(&Value) -> bool| {
            let found = self.items().filter(|item| fits(item) && matches(item));
            found.collect::<Vec<_>>()
        };
        let mut found = find(&is_path);
        if found.is_empty() {
            found = find(&is_name);
        }
        match found.as_slice() {
            [item] => Ok(text(&item["id"]).into()),
            [] => {
                let close = word.to_lowercase();
                let close = self
                    .items()
                    .filter(|item| fits(item))
                    .map(|item| text(&item["name"]))
                    .find(|name| name.to_lowercase().contains(&close));
                match close {
                    Some(name) => bail!("No resource called {word}{limit}. Did you mean {name}?"),
                    None => bail!("No resource called {word}{limit}. See rigrune list"),
                }
            }
            many => {
                let choices = many.iter().map(|item| {
                    let id = short(text(&item["id"]), self.home);
                    format!("\n  {:12} {}", text(&item["kind"]), safe(&id))
                });
                bail!(
                    "{} resources are called {word}. Use the path of the one you mean:{}",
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
            Ok(path) if self.local && relative => path,
            _ => word.into(),
        };
        // The scan lists resources where they really are.
        let real = absolute.canonicalize().ok().filter(|_| self.local);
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
            (Some(name), None) => Ok((*name).into()),
            _ if groups.is_empty() => bail!(
                "No collection called {word}. Create it with rigrune collection create {}",
                typed(word)
            ),
            _ => {
                let names = groups.iter().map(|s| safe(s)).collect::<Vec<_>>();
                bail!("No collection called {word}. You have {}", listed(&names))
            }
        }
    }

    /// The registered project at `path`.
    pub fn project(&self, path: &Path) -> Result<String> {
        // A remote path can't be resolved here, and neither can a deleted one.
        let path = match path.canonicalize() {
            Ok(real) if self.local => real,
            _ if self.local => std::path::absolute(path)?,
            _ => path.to_owned(),
        };
        let path = path.to_string_lossy().into_owned();
        ensure!(
            self.scan["catalog"]["projects"]
                .as_array()
                .is_some_and(|list| list.iter().any(|v| *v == path)),
            "{path} isn't a registered project. Run rigrune path project {}",
            typed(&path)
        );
        Ok(path)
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
        "catalog": {"groups": ["Core"], "projects": ["/srv/shop"]},
        "inventory": {"items": [
            {"id": "/home/me/.claude/skills/review", "path": "/home/me/.claude/skills/review", "name": "review", "kind": "Skill"},
            {"id": "/home/me/.codex/skills/review", "path": "/home/me/.codex/skills/review", "name": "review", "kind": "Skill"},
            {"id": "native:/home/me/.claude/agents/checker.md", "path": "/home/me/.claude/agents/checker.md", "name": "checker.md", "kind": "Agent"},
            {"id": "mcp:/home/me/.claude.json#docs", "path": "/home/me/.claude.json", "name": "docs", "kind": "MCP"},
            {"id": "mcp:/home/me/.claude.json#web", "path": "/home/me/.claude.json", "name": "web", "kind": "MCP"},
        ]},
    });
    let names = Names {
        scan: &scan,
        home: "/home/me",
        local: false,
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
}
