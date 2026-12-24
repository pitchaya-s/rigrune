use super::{
    client::*,
    deploy::columns,
    names::{counted, listed, typed},
    *,
};
use anyhow::{Context, ensure};
use serde_json::json;
use std::collections::BTreeMap;

#[derive(Subcommand)]
pub(super) enum Discover {
    /// Search directories of skills and agents, or the MCP registry
    Search {
        query: String,
        #[arg(long,value_parser=["skills.sh","skillsmp","agentskills","aitmpl","claudeskills","mcp"])]
        source: Option<String>,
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
        #[arg(long)]
        source: Option<PathBuf>,
        #[arg(long)]
        version: Option<u64>,
    },
    /// Add an MCP server by its address
    InstallMcp {
        name: String,
        url: String,
        #[arg(long, default_value = "")]
        group: String,
    },
}

fn terms(scan: &Value) -> Result<(Vec<String>, Vec<Value>)> {
    let rules: BTreeMap<String, Vec<String>> =
        serde_json::from_str(include_str!("../catalog/topics.json"))?;
    let mut scores = BTreeMap::<String, usize>::new();
    let mut suggestions = Vec::new();
    for item in scan["inventory"]["items"]
        .as_array()
        .context("No inventory")?
    {
        if !matches!(text(&item["kind"]), "Skill" | "MCP") {
            continue;
        }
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
        let suggestions = terms(&scan)?.1;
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
        return write_line(format!(
            "\nTo use one, run rigrune collection create {topic}, then rigrune collection add {topic} {name}"
        ));
    }
    let recommend = matches!(cmd, Discover::Recommend { .. });
    let (queries, specific, page, hide, similar, limit) = match cmd {
        Discover::Recommend { limit } => (terms(&scan)?.0, None, 0, true, None, Some(limit)),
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
            if mcp { Some("mcp".into()) } else { source },
            page - 1,
            hide_owned || prefs["discover:hideOwned"] == true,
            similar,
            limit,
        ),
        _ => unreachable!(),
    };
    let inventory = &scan["inventory"];
    let items = inventory["items"].as_array().context("Invalid inventory")?;
    let related = items
        .iter()
        .filter(|r| matches!(text(&r["kind"]), "Skill" | "MCP"))
        .flat_map(|r| words(text(&r["name"])))
        .collect::<BTreeSet<_>>();
    let mut results = Vec::new();
    let mut errors = Vec::new();
    let mut more = false;
    let mut successes = 0;
    let jobs = std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for (source, pref) in [
            ("skills.sh", "skills.sh"),
            ("skillsmp", "skillsmp"),
            ("agentskills", "agentskills"),
            ("aitmpl", "aitmpl"),
            ("claudeskills", "claudeskills"),
            ("mcp", "mcpRegistry"),
        ] {
            let mcp = source == "mcp";
            let directory = !matches!(source, "skills.sh" | "mcp");
            if let Some(selected) = &specific {
                if selected != source {
                    continue;
                }
            } else if prefs[format!("discover:{pref}")] == false || mcp && !recommend {
                continue;
            }
            if page > 0 && !directory {
                continue;
            }
            let topics = if queries.is_empty() {
                vec![if mcp { "tools".into() } else { "skill".into() }]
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
                ("Hook", _) => ("Hook", name.into()),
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
        successes > 0,
        "No search source available. {}",
        errors.join(" · ")
    );
    results.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut seen = BTreeSet::new();
    let mut publishers = BTreeSet::new();
    let mut found = results
        .into_iter()
        .map(|(_, _, entry)| entry)
        .filter(|v| {
            let repo = text(&v["repo"]).to_ascii_lowercase();
            let publisher = if repo.is_empty() {
                text(&v["url"]).split('/').nth(2).unwrap_or("").into()
            } else {
                repo.clone()
            };
            seen.insert((repo, v["name"].to_string(), v["url"].to_string()))
                && (!recommend || publishers.insert(publisher))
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
        return show(&found, &errors, (more && !recommend).then_some(page + 2));
    }
    c.print(&json!({"results":found,"errors":errors,"more":more}))
}

fn show(found: &[Value], errors: &[String], next: Option<u32>) -> Result<()> {
    for result in found {
        let repo = text(&result["repo"]);
        let from = if repo.is_empty() {
            text(&result["url"])
        } else {
            repo
        };
        let installs = result["installs"].as_u64().filter(|n| *n > 0);
        let installs = installs.map(|n| format!("  {}", counted(n as usize, "install")));
        write_line(safe(&format!(
            "{}  {from}{}",
            text(&result["name"]),
            installs.unwrap_or_default()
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
            let name = typed(text(&first["name"]));
            write_line(match first["repo"].as_str() {
                Some(repo) => {
                    format!("\nRead one first with rigrune browse {repo} --name {name}")
                }
                None => format!(
                    "\nAdd one with rigrune install-mcp {name} {}",
                    typed(text(&first["url"]))
                ),
            })?;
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

/// One skill, agent, command or hook, or what a repository has.
fn browse(c: &Client, repo: &str, preview: &Value) -> Result<()> {
    if let Some(file) = preview["text"].as_str() {
        return write_line(file);
    }
    let names = |list: &Value| {
        let names = list.as_array().into_iter().flatten().map(text).map(safe);
        names.collect::<Vec<_>>()
    };
    if let Some(document) = preview["document"].as_str() {
        write_line(document.trim_end())?;
        write_line(format!("\nFiles: {}", names(&preview["files"]).join(", ")))?;
        let code = names(&preview["code"]);
        if !code.is_empty() {
            write_line(format!("It can run: {}", code.join(", ")))?;
        }
        return Ok(());
    }
    let paths = names(&preview["paths"]);
    if paths.is_empty() {
        return c.print(preview);
    }
    for path in &paths {
        write_line(path)?;
    }
    write_line(format!(
        "\nRead one with rigrune browse {repo} --path {0}\nInstall it with rigrune install {repo} --path {0}",
        paths[0]
    ))
}
pub(super) fn run(c: &Client, cmd: Discover) -> Result<()> {
    match cmd {
        Discover::Browse {
            repo,
            revision,
            path,
            name,
            file,
            source,
        } => {
            // A person reads the document. A script gets the whole package.
            let last = path.first().filter(|_| path.len() == 1 && c.words());
            let last = last.and_then(|path| path.trim_end_matches('/').rsplit('/').next());
            let name = match last.filter(|_| source.is_none()) {
                Some(last) => name.or_else(|| Some(last.trim_end_matches(".md").to_owned())),
                None => name,
            };
            let found = c.call(Request::Browse {
                source,
                repo: repo.clone(),
                revision,
                paths: path.into_iter().collect(),
                name,
                file,
            })?;
            if c.words() {
                browse(c, &repo, &found)
            } else {
                c.print(&found)
            }
        }
        Discover::Install {
            repo,
            revision,
            path,
            name,
            source,
            version,
            group,
        } => {
            let before = c.call(Request::Scan)?;
            let update = source.is_some();
            let after = c.call(Request::Install {
                repo: repo.clone(),
                revision,
                paths: path.into_iter().collect(),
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
                    .map(|item| safe(text(&item["name"])))
                    .collect::<Vec<_>>();
                match (update, new.is_empty()) {
                    (true, _) => format!("Updated from {repo}."),
                    (false, true) => format!("You already have this from {repo}."),
                    (false, false) => format!("Installed {} from {repo}.", listed(&new)),
                }
            })
        }
        Discover::InstallMcp { name, url, group } => {
            let done = format!("Added {}.", safe(&name));
            let after = c.call(Request::Import {
                version: c.version(None)?,
                group,
                package: serde_json::from_value(
                    json!({"format":1,"origin":format!("MCP registry / {name}"),"skills":{},"servers":{name:{"type":"http","url":url}}}),
                )?,
            })?;
            c.say(&after, || done)
        }
        _ => directory(c, cmd),
    }
}
