use super::{client::*, *};
use anyhow::{Context, ensure};
use serde_json::json;
use std::collections::BTreeMap;

#[derive(Subcommand)]
pub(super) enum Discover {
    /// Search enabled directories of skills, agents, commands and hooks, or the MCP registry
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
    /// Suggest unowned resources from broad local interests
    Recommend {
        #[arg(long, default_value_t = 12)]
        limit: usize,
    },
    /// Suggest collection memberships without changing the catalog
    Organize,
    /// Review a GitHub repository, or one skill, agent, command, hook or file in it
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
    /// Install skills, agents, commands or hooks, or update an imported source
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
    /// Add an HTTPS MCP server to the library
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
        return c.print(&json!({"suggestions":terms(&scan)?.1}));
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
    c.print(&json!({"results":found,"errors":errors,"more":more}))
}
pub(super) fn run(c: &Client, cmd: Discover) -> Result<()> {
    let req = match cmd {
        Discover::Browse {
            repo,
            revision,
            path,
            name,
            file,
            source,
        } => Request::Browse {
            source,
            repo,
            revision,
            paths: path.into_iter().collect(),
            name,
            file,
        },
        Discover::Install {
            repo,
            revision,
            path,
            name,
            source,
            version,
            group,
        } => Request::Install {
            repo,
            revision,
            paths: path.into_iter().collect(),
            name,
            source,
            group,
            version: c.version(version)?,
        },
        Discover::InstallMcp { name, url, group } => Request::Import {
            version: c.version(None)?,
            group,
            package: serde_json::from_value(
                json!({"format":1,"origin":format!("MCP registry / {name}"),"skills":{},"servers":{name:{"type":"http","url":url}}}),
            )?,
        },
        _ => return directory(c, cmd),
    };
    c.print(&c.call(req)?)
}
