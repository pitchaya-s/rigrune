use super::{
    client::*,
    deploy::columns,
    names::{counted, listed, typed},
    *,
};
use crate::stack::Level;
use anyhow::{Context, ensure};
use serde_json::json;
use std::collections::BTreeMap;

/// Where to search, and the setting that turns each one on.
const SOURCES: [(&str, &str); 10] = [
    ("skills.sh", "discover:skills.sh"),
    ("skillsmp", "discover:skillsmp"),
    ("agentskills", "discover:agentskills"),
    ("copilot", "discover:copilot"),
    ("plugins", "discover:plugins"),
    ("aitmpl", "discover:aitmpl"),
    ("claudeskills", "discover:claudeskills"),
    ("mcp", "discover:mcpRegistry"),
    ("github", "discover:githubMcp"),
    ("docker", "discover:docker"),
];
const SERVERS: [&str; 3] = ["mcp", "github", "docker"];

#[derive(Subcommand)]
pub(super) enum Discover {
    /// Search directories of skills, agents, plugins and MCP servers
    Search {
        query: String,
        #[arg(long,value_parser=SOURCES.map(|(name, _)| name))]
        source: Option<String>,
        /// Search the directories of MCP servers
        #[arg(long, conflicts_with = "source")]
        mcp: bool,
        #[arg(long,default_value_t=1,value_parser=clap::value_parser!(u32).range(1..=10001))]
        page: u32,
        #[arg(long)]
        hide_owned: bool,
        #[arg(long)]
        similar: Option<String>,
        #[arg(long)]
        limit: Option<usize>,
    },
    /// Suggest resources close to what you have
    Recommend {
        #[arg(long, default_value_t = 12)]
        limit: usize,
    },
    /// Suggest topics for what isn't in a collection
    Organize,
    /// See what a GitHub repository has, and read it first
    Browse {
        repo: String,
        #[arg(long)]
        revision: Option<String>,
        #[arg(long)]
        path: Vec<String>,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        file: Option<String>,
        /// List what the Claude Code plugin in this folder has
        #[arg(long, value_name = "FOLDER", conflicts_with_all = ["path", "name", "file"])]
        plugin: Option<String>,
        /// Show what would change in this import, as listed by `rigrune imports`
        #[arg(long, requires = "path", conflicts_with_all = ["name", "file"])]
        source: Option<PathBuf>,
    },
    /// Install from a GitHub repository, or update what you installed
    Install {
        repo: String,
        #[arg(long, default_value = "")]
        group: String,
        #[arg(long)]
        revision: Option<String>,
        #[arg(long)]
        path: Vec<String>,
        #[arg(long)]
        name: Option<String>,
        /// Install everything the Claude Code plugin in this folder has
        #[arg(long, value_name = "FOLDER", conflicts_with_all = ["path", "name", "source"])]
        plugin: Option<String>,
        #[arg(long)]
        source: Option<PathBuf>,
        #[arg(long)]
        version: Option<u64>,
        /// Install without asking
        #[arg(long, short)]
        yes: bool,
    },
    /// Add an MCP server by its address
    InstallMcp {
        name: String,
        url: String,
        #[arg(long, default_value = "")]
        group: String,
    },
}

/// What harnesses load. Most of a large library says little about someone, so
/// it only counts when nothing is in use.
fn in_use(scan: &Value) -> Vec<&Value> {
    let items = scan["inventory"]["items"].as_array().into_iter().flatten();
    let items = items.filter(|item| matches!(text(&item["kind"]), "Skill" | "MCP"));
    let items = items.collect::<Vec<_>>();
    let assignments = scan["assignments"].as_array().into_iter().flatten();
    let claims = assignments.flat_map(|a| a["claims"].as_object().into_iter().flatten());
    let claims = claims.flat_map(|(_, ids)| ids.as_array().into_iter().flatten());
    let deployed = claims.map(text).collect::<BTreeSet<_>>();
    let used = items.iter().copied().filter(|item| {
        let stored = matches!(text(&item["scope"]), "Source" | "Managed" | "Paused");
        !stored || deployed.contains(text(&item["id"]))
    });
    let used = used.collect::<Vec<_>>();
    if used.is_empty() { items } else { used }
}

/// What public projects with the technologies of these projects choose, without
/// what is here already.
fn choices(c: &Client) -> Result<Vec<Value>> {
    let report = c.call(Request::Suggest {
        folders: None,
        level: Level::default(),
    })?;
    let projects = report["projects"].as_array().into_iter().flatten();
    let all = projects.chain([&report["everywhere"]]);
    let all = all.flat_map(|place| place["absent"].as_array().into_iter().flatten());
    let mut all = all.collect::<Vec<_>>();
    let share = |one: &Value| one["share"].as_f64().unwrap_or(0.);
    all.sort_by(|a, b| share(b).total_cmp(&share(a)));
    let mut seen = BTreeSet::new();
    let mut from = BTreeMap::<_, usize>::new();
    all.retain(|one| {
        let repo = text(&one["from"]);
        let of = from.entry(repo).or_default();
        let new = seen.insert((repo, text(&one["name"])));
        *of += usize::from(new);
        new && (repo.is_empty() || *of <= 2)
    });
    let entries = all.into_iter().map(|one| {
        let args = one["args"].as_array();
        json!({
            "name": one["name"],
            "repo": one["from"],
            "path": one["path"],
            "url": one["url"],
            "description": one["about"],
            "setup": args.map(|args| {
                let args = [json!("-y")].iter().chain(args).cloned().collect::<Vec<_>>();
                json!({"config": {"command": "npx", "args": args}, "variables": []})
            }),
            "share": super::suggest::share(one),
        })
    });
    Ok(entries.collect())
}

fn terms(scan: &Value, items: &[&Value]) -> Result<(Vec<String>, Vec<Value>)> {
    let rules: BTreeMap<String, Vec<String>> =
        serde_json::from_str(include_str!("../catalog/topics.json"))?;
    let mut scores = BTreeMap::<String, usize>::new();
    let mut suggestions = Vec::new();
    for item in items {
        let id = text(&item["id"]);
        let labels = &scan["catalog"]["labels"][id];
        let mut fields = vec![text(&item["name"])];
        if item["kind"] == "Skill" {
            fields.push(text(&item["description"]))
        }
        for field in ["tags", "groups"] {
            fields.extend(labels[field].as_array().into_iter().flatten().map(text))
        }
        let words = format!(
            " {} ",
            fields
                .join(" ")
                .to_lowercase()
                .split(|c: char| !c.is_ascii_alphanumeric())
                .collect::<Vec<_>>()
                .join(" ")
        );
        for (topic, keywords) in &rules {
            if let Some(term) = keywords.iter().find(|k| words.contains(&format!(" {k} "))) {
                *scores.entry(topic.clone()).or_default() +=
                    if labels["favorite"] == true { 3 } else { 1 };
                if labels["groups"].as_array().is_none_or(Vec::is_empty) {
                    suggestions
                        .push(json!({"id":id,"name":item["name"],"topic":topic,"reason":term}))
                }
            }
        }
    }
    let mut topics = scores.into_iter().collect::<Vec<_>>();
    topics.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    Ok((
        topics.into_iter().take(2).map(|(name, _)| name).collect(),
        suggestions,
    ))
}
fn words(s: &str) -> BTreeSet<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| {
            w.len() > 2
                && !matches!(
                    *w,
                    "the"
                        | "for"
                        | "and"
                        | "skill"
                        | "skills"
                        | "mcp"
                        | "agent"
                        | "server"
                        | "tools"
                )
        })
        .map(str::to_owned)
        .collect()
}

fn directory(c: &Client, cmd: Discover) -> Result<()> {
    let prefs = preferences()?;
    let scan = c.call(Request::Scan)?;
    if matches!(cmd, Discover::Organize) {
        let all = scan["inventory"]["items"].as_array().into_iter().flatten();
        let all = all.filter(|item| matches!(text(&item["kind"]), "Skill" | "MCP"));
        let suggestions = terms(&scan, &all.collect::<Vec<_>>())?.1;
        if !c.words() {
            return c.print(&json!({ "suggestions": suggestions }));
        }
        if suggestions.is_empty() {
            return write_line("Nothing to suggest. Everything known is in a collection.");
        }
        let table = suggestions
            .iter()
            .map(|s| [text(&s["topic"]).to_owned(), text(&s["name"]).to_owned()]);
        columns(&table.collect::<Vec<_>>())?;
        let topic = typed(text(&suggestions[0]["topic"]));
        let name = typed(text(&suggestions[0]["name"]));
        return write_line(c.hint(format!(
            "\nTo use one, run rigrune collection create {topic}, then rigrune collection add {topic} {name}"
        )));
    }
    let recommend = matches!(cmd, Discover::Recommend { .. });
    let used = in_use(&scan);
    let choices = match recommend {
        // An older RigRune on another machine has none.
        true => choices(c).unwrap_or_default(),
        false => vec![],
    };
    let (queries, specific, page, hide, similar, limit) = match cmd {
        Discover::Recommend { limit } => (terms(&scan, &used)?.0, None, 0, true, None, Some(limit)),
        Discover::Search {
            query,
            source,
            mcp,
            page,
            hide_owned,
            similar,
            limit,
        } => (
            vec![query],
            match source {
                Some(source) => Some(vec![source]),
                None => mcp.then(|| SERVERS.map(str::to_owned).to_vec()),
            },
            page - 1,
            hide_owned || prefs["discover:hideOwned"] == true,
            similar,
            limit,
        ),
        _ => unreachable!(),
    };
    let inventory = &scan["inventory"];
    let items = inventory["items"].as_array().context("Invalid inventory")?;
    let related = used.iter().flat_map(|r| words(text(&r["name"])));
    let related = related.collect::<BTreeSet<_>>();
    let mut results = Vec::new();
    let mut errors = Vec::new();
    let mut more = false;
    let mut successes = 0;
    let jobs = std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for (source, setting) in SOURCES {
            let mcp = source == "mcp";
            let servers = SERVERS.contains(&source);
            let directory = !matches!(source, "skills.sh" | "mcp");
            let chosen = specific
                .as_ref()
                .map(|names| names.iter().any(|n| n == source));
            // Only a search for one source alone looks at one that is off.
            let alone = specific.as_ref().is_some_and(|names| names.len() == 1);
            if chosen == Some(false)
                || !alone && prefs[setting] == false
                || chosen.is_none() && servers && !recommend
                || page > 0 && matches!(source, "skills.sh" | "mcp" | "github")
            {
                continue;
            }
            let topics = if queries.is_empty() {
                vec![if servers {
                    "tools".into()
                } else {
                    "skill".into()
                }]
            } else {
                queries.clone()
            };
            for query in topics {
                handles.push(scope.spawn(move || {
                    let result = c.call(Request::Search {
                        query: query.clone(),
                        mcp,
                        source: directory.then(|| source.into()),
                        page,
                    });
                    (source, query, result)
                }));
            }
        }
        handles
            .into_iter()
            .map(|h| h.join().expect("directory worker"))
            .collect::<Vec<_>>()
    });
    for (source, query, result) in jobs {
        let data = match result {
            Ok(data) => data,
            Err(e) => {
                errors.push(format!("{source} · {e}"));
                continue;
            }
        };
        successes += 1;
        more |= data["more"] == true;
        for (rank, mut entry) in data["results"]
            .as_array()
            .context("Missing results")?
            .clone()
            .into_iter()
            .enumerate()
        {
            let repo = text(&entry["repo"]);
            let name = text(&entry["name"]);
            // Agents and commands are listed by file name in the library.
            let (kind, candidate) = match (text(&entry["kind"]), repo.is_empty()) {
                (kind @ ("Agent" | "Command"), _) => (kind, format!("{name}.md")),
                (kind @ ("Hook" | "Plugin"), _) => (kind, name.into()),
                (_, true) => ("MCP", name.rsplit('/').next().unwrap_or(name).into()),
                _ => ("Skill", name.into()),
            };
            if hide
                && items.iter().any(|item| {
                    let id = text(&item["id"]);
                    (item["name"] == candidate.as_str()
                        || inventory["declared_names"][id] == candidate.as_str())
                        && item["kind"] == kind
                })
            {
                continue;
            }
            let terms = words(name);
            let mut score = 0.;
            if recommend {
                if repo.is_empty() && !text(&entry["url"]).starts_with("https://") {
                    continue;
                }
                score = terms.intersection(&related).count().min(2) as f64
                    + if terms.contains(&query) { 2. } else { 0. }
                    + (1. + entry["installs"].as_f64().unwrap_or(0.)).log10()
                    + 1. / (rank + 1) as f64;
                entry["topic"] = json!(query);
            } else if let Some(original) = &similar {
                if repo == original || repo.is_empty() {
                    continue;
                }
                score = terms.intersection(&words(&query)).count() as f64;
                if score == 0. {
                    continue;
                }
            }
            entry["source"] = json!(source);
            results.push((score, rank, entry))
        }
    }
    ensure!(
        // Choices are here without a network, but not when every source is off.
        successes > 0 || !choices.is_empty() && !errors.is_empty(),
        "No search source available. {}",
        errors.join(" · ")
    );
    results.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut seen = BTreeSet::new();
    let mut publishers = BTreeSet::new();
    // What projects like these have comes first, and leaves room for others.
    let first = limit.map_or(0, |limit| limit.div_ceil(2));
    let first = choices.into_iter().take(first);
    let mut found = first
        .chain(results.into_iter().map(|(_, _, entry)| entry))
        .filter(|v| {
            let repo = text(&v["repo"]).to_ascii_lowercase();
            let publisher = if repo.is_empty() {
                text(&v["url"]).split('/').nth(2).unwrap_or("").into()
            } else {
                repo.clone()
            };
            let key = ["kind", "name", "url"].map(|key| v[key].to_string());
            let chosen = v["share"].is_string();
            seen.insert((repo, key)) && (!recommend || publishers.insert(publisher) || chosen)
        })
        .collect::<Vec<_>>();
    if !recommend && similar.is_none() {
        match text(&prefs["discover:sort"]) {
            "name" => found.sort_by_key(|r| r["name"].to_string()),
            "publisher" => found.sort_by_key(|r| r["repo"].to_string()),
            "installs" => {
                found.sort_by_key(|r| std::cmp::Reverse(r["installs"].as_u64().unwrap_or_default()))
            }
            _ => {}
        }
    }
    if let Some(n) = limit
        .or_else(|| similar.map(|_| prefs["discover:relatedCount"].as_u64().unwrap_or(6) as usize))
    {
        found.truncate(n)
    }
    if c.words() {
        return show(c, &found, &errors, (more && !recommend).then_some(page + 2));
    }
    c.print(&json!({"results":found,"errors":errors,"more":more}))
}

fn show(c: &Client, found: &[Value], errors: &[String], next: Option<u32>) -> Result<()> {
    for result in found {
        let repo = text(&result["repo"]);
        let from = if repo.is_empty() {
            text(&result["url"])
        } else {
            repo
        };
        let installs = result["installs"].as_u64().filter(|n| *n > 0);
        let installs = installs.map(|n| counted(n as usize, "install"));
        let share = result["share"].as_str().map(str::to_owned);
        let often = share.or(installs).map(|often| format!("  {often}"));
        let kind = match (result["kind"].as_str(), repo.is_empty()) {
            (Some(kind), _) => format!("  {}", kind.to_lowercase()),
            (None, true) => "  MCP server".into(),
            (None, false) => String::new(),
        };
        let from = if from.is_empty() {
            ""
        } else {
            &format!("  {from}")
        };
        write_line(safe(&format!(
            "{}{kind}{from}{}",
            text(&result["name"]),
            often.unwrap_or_default()
        )))?;
        let about = safe(text(&result["description"]));
        if !about.is_empty() {
            let short: String = about.chars().take(110).collect();
            let end = if short.len() < about.len() { "…" } else { "" };
            write_line(format!("  {}{end}", short.trim_end()))?;
        }
    }
    match found.first() {
        None => write_line("Nothing found.")?,
        Some(first) => {
            write_line(c.hint(format!("\n{}", next_step(first))))?;
        }
    }
    if let Some(page) = next {
        write_line(format!("More with --page {page}"))?;
    }
    for error in errors {
        eprintln!("{}", safe(error));
    }
    Ok(())
}

/// The command that looks at a search result, or adds it.
fn next_step(entry: &Value) -> String {
    let name = typed(text(&entry["name"]));
    if let Some(repo) = entry["repo"].as_str() {
        let path = typed(text(&entry["path"]));
        let revision = entry["revision"].as_str();
        let revision = revision.map(|commit| format!(" --revision {commit}"));
        return match entry["kind"].as_str() {
            Some("Plugin") => format!(
                "See what one has with rigrune browse {repo} --plugin {path}{}",
                revision.unwrap_or_default()
            ),
            None if path == "''" => {
                format!("Read one first with rigrune browse {repo} --name {name}")
            }
            _ => format!("Read one first with rigrune browse {repo} --path {path}"),
        };
    }
    let config = &entry["setup"]["config"];
    let Some(command) = config["command"].as_str() else {
        return match entry["url"].as_str() {
            Some(url) => format!("Add one with rigrune install-mcp {name} {}", typed(url)),
            None => format!("{name} needs manual setup. Its page says how to start it."),
        };
    };
    let args = config["args"].as_array().into_iter().flatten().map(text);
    let line = std::iter::once(command).chain(args).map(typed);
    let short = text(&entry["name"]).rsplit('/').next().map(typed);
    let short = short.unwrap_or_default();
    let needs = entry["setup"]["variables"].as_array().into_iter().flatten();
    let needs = needs
        .filter(|variable| variable["required"] == true)
        .map(|variable| format!(" --env {}", typed(text(&variable["name"]))));
    format!(
        "Add one with rigrune mcp add --name {short}{} -- {}",
        needs.collect::<String>(),
        line.collect::<Vec<_>>().join(" ")
    )
}

/// One skill, agent, command or hook, or what a repository has.
fn browse(c: &Client, repo: &str, plugin: Option<&str>, preview: &Value) -> Result<()> {
    if let Some(file) = preview["text"].as_str() {
        return write_line(file);
    }
    let names = |list: &Value| {
        let names = list.as_array().into_iter().flatten().map(text).map(safe);
        names.collect::<Vec<_>>()
    };
    if let Some(document) = preview["document"].as_str() {
        write_line(document.trim_end())?;
        return write_line(format!("\nFiles: {}", names(&preview["files"]).join(", ")));
    }
    let paths = names(&preview["paths"]);
    let servers = preview["servers"].as_array().into_iter().flatten();
    let servers = servers.collect::<Vec<_>>();
    if paths.is_empty() && servers.is_empty() {
        return match plugin {
            Some(_) => write_line("This plugin has nothing RigRune can install."),
            None => c.print(preview),
        };
    }
    for path in &paths {
        write_line(path)?;
    }
    for server in &servers {
        write_line(format!("{}  MCP server", safe(text(&server["name"]))))?;
    }
    if let Some(path) = paths.first() {
        let path = typed(path);
        let (all, what) = match plugin {
            Some(folder) => (format!("--plugin {}", typed(folder)), "all of it"),
            None => (format!("--path {path}"), "it"),
        };
        let revision = plugin.and(preview["revision"].as_str());
        let revision = revision.map(|commit| format!(" --revision {commit}"));
        let revision = revision.unwrap_or_default();
        write_line(c.hint(format!(
            "\nRead one with rigrune browse {repo} --path {path}{revision}\nInstall {what} with rigrune install {repo} {all}{revision}"
        )))?;
    }
    for server in &servers {
        write_line(c.hint(next_step(server).replace("Add one", "Add the server")))?;
    }
    Ok(())
}
pub(super) fn run(c: &Client, cmd: Discover) -> Result<()> {
    match cmd {
        Discover::Browse {
            repo,
            revision,
            path,
            name,
            file,
            plugin,
            source,
        } => {
            // A person reads the document. A script gets the whole package.
            let last = path.first().filter(|_| path.len() == 1 && c.words());
            let last = last.and_then(|path| path.trim_end_matches('/').rsplit('/').next());
            let paths = path.iter().cloned().collect::<BTreeSet<_>>();
            let one = file.is_none() && plugin.is_none() && (name.is_some() || !paths.is_empty());
            let update = source.is_some();
            let name = match last.filter(|_| source.is_none()) {
                Some(last) => name.or_else(|| Some(last.trim_end_matches(".md").to_owned())),
                None => name,
            };
            let mut found = c.call(Request::Browse {
                source: source.clone(),
                repo: repo.clone(),
                revision: revision.clone(),
                paths: paths.clone(),
                name: name.clone(),
                file,
                plugin: plugin.clone(),
            })?;
            let can = one.then(|| {
                c.call(Request::Abilities {
                    package: None,
                    repo: repo.clone(),
                    revision: found["revision"].as_str().map(str::to_owned).or(revision),
                    paths,
                    name,
                    source,
                })
            });
            if !c.words() {
                match can {
                    Some(Ok(mut can)) => found["can"] = can["can"].take(),
                    // Installing it would fail the same way.
                    Some(Err(error)) => found["problem"] = json!(error.to_string()),
                    None => {}
                }
                return c.print(&found);
            }
            if update {
                super::review::differences(&found["differences"]);
            } else {
                browse(c, &repo, plugin.as_deref(), &found)?;
            }
            match can {
                Some(can) => super::abilities::show(
                    &can?,
                    if update {
                        "What this update adds"
                    } else {
                        "What this can do"
                    },
                    "Nothing here runs or goes online on its own.",
                ),
                None => Ok(()),
            }
        }
        Discover::Install {
            repo,
            revision,
            path,
            name,
            plugin,
            source,
            version,
            group,
            yes,
        } => {
            let before = c.call(Request::Scan)?;
            let update = source.is_some();
            let (mut revision, mut path) = (revision, path);
            let mut servers = vec![];
            if let Some(plugin) = plugin {
                let mut found = c.call(Request::Browse {
                    source: None,
                    repo: repo.clone(),
                    revision,
                    paths: BTreeSet::new(),
                    name: None,
                    file: None,
                    plugin: Some(plugin),
                })?;
                path = serde_json::from_value(found["paths"].take())?;
                revision = serde_json::from_value(found["revision"].take())?;
                servers = serde_json::from_value(found["servers"].take())?;
                ensure!(
                    !path.is_empty(),
                    "This plugin only has MCP servers. Add them with rigrune mcp add"
                );
            }
            let mut paths = path.into_iter().collect::<BTreeSet<_>>();
            if c.words() {
                let request = Request::Abilities {
                    package: None,
                    repo: repo.clone(),
                    revision,
                    paths,
                    name: name.clone(),
                    source: source.clone(),
                };
                let mut found = super::abilities::review(c, yes, update, request)?;
                paths = serde_json::from_value(found["paths"].take())?;
                revision = serde_json::from_value(found["revision"].take())?;
            }
            let after = c.call(Request::Install {
                repo: repo.clone(),
                revision,
                paths,
                name,
                source,
                group,
                version: match version {
                    Some(version) => version,
                    None => before["version"].as_u64().context("Missing version")?,
                },
            })?;
            c.say(&after, || {
                let ids = |scan: &Value| {
                    let items = scan["inventory"]["items"].as_array().cloned();
                    items.unwrap_or_default()
                };
                let had = ids(&before);
                let had = had.iter().map(|item| text(&item["id"])).collect::<Vec<_>>();
                let items = ids(&after);
                let new = items
                    .iter()
                    .filter(|item| !had.contains(&text(&item["id"])));
                let new = new
                    .map(|item| safe(super::names::title(item)))
                    .collect::<BTreeSet<_>>();
                let new = new.into_iter().collect::<Vec<_>>();
                match (update, new.is_empty()) {
                    (true, _) => format!("Updated from {repo}."),
                    (false, true) => format!("You already have this from {repo}."),
                    (false, false) => format!("Installed {} from {repo}.", listed(&new)),
                }
            })?;
            for server in servers.iter().filter(|_| c.words()) {
                write_line(next_step(server).replace("Add one", "Add its MCP server"))?;
            }
            Ok(())
        }
        Discover::InstallMcp { name, url, group } => {
            let done = format!("Added {}.", safe(&name));
            let host = url.split_once("://").map_or(&*url, |(_, rest)| rest);
            let host = host.split(['/', '?', '#']).next().unwrap_or_default();
            let host = host.rsplit('@').next().unwrap_or_default();
            let after = c.call(Request::Import {
                version: c.version(None)?,
                group,
                package: serde_json::from_value(
                    json!({"format":1,"origin":format!("{host} / {name}"),"skills":{},"servers":{name:{"type":"http","url":url}}}),
                )?,
            })?;
            c.say(&after, || done)
        }
        _ => directory(c, cmd),
    }
}
