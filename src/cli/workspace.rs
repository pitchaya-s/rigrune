use super::{client::*, *};
use crate::{Catalog, package::Package};
use anyhow::{Context, ensure};
use serde_json::json;
use std::collections::BTreeMap;

#[derive(Subcommand)]
pub(super) enum Workspace {
    /// Filter resources by name, path, #tag, collection, reader or kind
    #[command(alias = "resources")]
    List {
        query: Option<String>,
        #[arg(long)]
        group: Option<String>,
        /// One reader, such as Codex, or several separated by commas
        #[arg(long)]
        reader: Option<String>,
        /// One type, such as Skill, or several separated by commas
        #[arg(long)]
        kind: Option<String>,
        /// A scope such as Home or a project path. Repeat for several
        #[arg(long)]
        location: Vec<String>,
        #[arg(long)]
        favorites: bool,
        #[arg(long)]
        duplicates: bool,
        #[arg(long)]
        filter: Option<String>,
    },
    /// Save or delete a library filter
    Filter {
        name: String,
        #[arg(long)]
        query: Option<String>,
        /// One type, such as Skill, or several separated by commas
        #[arg(long)]
        kind: Option<String>,
        /// One reader, such as Codex, or several separated by commas
        #[arg(long)]
        reader: Option<String>,
        /// A scope such as Home or a project path. Repeat for several
        #[arg(long)]
        location: Vec<String>,
        #[arg(long)]
        delete: bool,
    },
    /// List collection memberships and dependencies
    Collections,
    /// Create or modify a collection
    #[command(subcommand)]
    Collection(Collection),
    /// Update tags, favorite status and artwork
    Label {
        id: String,
        #[arg(long)]
        tag: Vec<String>,
        #[arg(long)]
        untag: Vec<String>,
        #[arg(long)]
        favorite: Option<bool>,
        #[arg(long)]
        icon: Option<String>,
        #[arg(long)]
        color: Option<String>,
    },
    /// Display editable catalog, scan roots, saved filters and revision
    Catalog,
    /// Replace the catalog from stdin with an expected revision
    Save {
        #[arg(long)]
        version: u64,
    },
    /// Add or remove a project or source directory
    Path {
        #[arg(value_parser=["project","source"])]
        kind: String,
        path: PathBuf,
        #[arg(long)]
        remove: bool,
    },
    /// Map a home reader root. Omit path to reset
    Root { key: String, path: Option<PathBuf> },
    /// Choose how future deployments distribute skills
    Deployment {
        #[arg(value_parser=["copy","link"])]
        method: String,
        /// Only for deployments into projects, so you can commit copies
        #[arg(long)]
        projects: bool,
    },
    /// Read document text, revision and structured fields
    Inspect {
        id: String,
        #[arg(long)]
        text: bool,
        /// Also show files with private account state, such as ~/.claude.json
        #[arg(long)]
        private: bool,
        /// Only this MCP server's or hook's entry in its file
        #[arg(long)]
        entry: bool,
    },
    /// Convert a JSON object of fields on stdin to draft text
    Configure {
        id: String,
        #[arg(long)]
        expected: String,
    },
    /// Review edited text on stdin. Repeat with --apply REVIEW
    Edit {
        id: String,
        #[arg(long)]
        expected: String,
        #[arg(long)]
        apply: Option<String>,
        /// The text on stdin is the entry from `inspect --entry`
        #[arg(long)]
        entry: bool,
    },
    /// Restrict imports from other harnesses, or undo it
    /// with --off. Repeat with --apply REVIEW
    Compat {
        #[arg(value_parser=["GitHub Copilot","Grok","Kilo Code","OpenCode"])]
        harness: String,
        #[arg(long)]
        off: bool,
        #[arg(long)]
        apply: Option<String>,
    },
    /// Start a new skill, agent or command in the library and print where it is
    Create {
        #[arg(value_parser=["skill","agent","command"])]
        kind: String,
        /// Lowercase letters, digits and hyphens
        name: String,
        /// When to use it. Only commands can go without one
        #[arg(long, default_value = "")]
        description: String,
        /// Collection to add it to
        #[arg(long, default_value = "")]
        group: String,
    },
    /// Open a local document in the external editor
    External { id: String },
    /// Export selected resource IDs as a portable package
    Export {
        #[arg(required = true)]
        ids: Vec<String>,
    },
    /// Import a portable package from stdin, optionally into a collection
    Import {
        #[arg(default_value = "")]
        group: String,
        #[arg(long)]
        version: Option<u64>,
    },
    /// Replace an imported source with a portable package on stdin
    Update {
        source: PathBuf,
        #[arg(long)]
        version: u64,
    },
    /// Show imported packages, origins and paths
    Imports {
        /// Look for newer files on GitHub
        #[arg(long)]
        check: bool,
    },
    /// Show active deployments, exclusions and expiry
    Assignments,
    /// Review a JSON array of deployment rows from stdin. Repeat with --apply REVIEW
    Batch {
        #[arg(long)]
        version: u64,
        #[arg(long)]
        apply: Option<String>,
    },
    /// Get resource comparison hashes
    Digests {
        #[arg(long)]
        version: Option<u64>,
    },
    /// Show which resources differ on another saved machine
    Compare {
        peer: String,
        #[arg(long)]
        differences: bool,
    },
    /// List journal entries and recovery points
    History,
    /// Check whether a reviewed operation was committed
    Outcome { id: String },
}
#[derive(Subcommand)]
pub(super) enum Collection {
    Rename {
        name: String,
        to: String,
    },
    Create {
        name: String,
    },
    Add {
        name: String,
        #[arg(required = true)]
        ids: Vec<String>,
    },
    Remove {
        name: String,
        #[arg(required = true)]
        ids: Vec<String>,
    },
    /// Replace the recipe with JSON on stdin (includes, filters and omit)
    Recipe {
        name: String,
    },
    /// Set a library icon ID or omit it to restore the folder
    Icon {
        name: String,
        icon: Option<String>,
    },
    /// Set a hex color or omit to clear
    Color {
        name: String,
        color: Option<String>,
    },
    /// Remove a collection and its membership labels without deleting files
    Delete {
        name: String,
    },
}
fn list(c: &Client, cmd: Workspace, scan: &Value) -> Result<()> {
    let Workspace::List {
        query,
        group,
        reader,
        kind,
        location,
        favorites,
        duplicates,
        filter,
    } = cmd
    else {
        unreachable!()
    };
    let catalog = &scan["catalog"];
    let saved = filter
        .as_ref()
        .map(|f| catalog["filters"].get(f).context("Unknown saved filter"))
        .transpose()?
        .unwrap_or(&Value::Null);
    let query = query
        .as_deref()
        .unwrap_or(text(&saved["query"]))
        .to_lowercase();
    let kind = kind.as_deref().unwrap_or(text(&saved["kind"]));
    let reader = reader.as_deref().unwrap_or(text(&saved["reader"]));
    let location = if location.is_empty() {
        text(&saved["location"]).to_owned()
    } else {
        location.join("\n")
    };
    let members = group
        .as_ref()
        .map(|g| scan["memberships"].get(g).context("Unknown collection"))
        .transpose()?;
    let items = scan["inventory"]["items"]
        .as_array()
        .context("Missing inventory")?;
    let key = |v: &Value| {
        (
            text(&v["kind"]).to_owned(),
            text(&v["name"])
                .to_lowercase()
                .replace(['-', '_', '.', ' '], ""),
        )
    };
    let mut counts = BTreeMap::new();
    if duplicates {
        for item in items {
            *counts.entry(key(item)).or_insert(0) += 1
        }
    }
    let mut result = Vec::new();
    for item in items {
        let id = text(&item["id"]);
        let labels = &catalog["labels"][id];
        if favorites && labels["favorite"] != true
            || members.is_some_and(|m| m.get(id).is_none())
            || !kind.is_empty()
                && kind != "All"
                && !kind
                    .split(',')
                    .any(|k| k.trim().eq_ignore_ascii_case(text(&item["kind"])))
            || duplicates && counts[&key(item)] < 2
        {
            continue;
        }
        // Saved scopes are separated by line breaks and readers by commas.
        let readers: Vec<&str> = if location.is_empty() {
            match item["readers"].as_array() {
                Some(list) => list.iter().map(text).collect(),
                None => continue,
            }
        } else {
            let mut found = Vec::new();
            for place in location.split('\n') {
                for r in item["locations"][place].as_array().into_iter().flatten() {
                    if !found.contains(&text(r)) {
                        found.push(text(r));
                    }
                }
            }
            if found.is_empty() {
                continue;
            }
            found
        };
        if !reader.is_empty()
            && !reader.split(',').any(|wanted| {
                readers
                    .iter()
                    .any(|r| r.eq_ignore_ascii_case(wanted.trim()))
            })
        {
            continue;
        }
        let words = format!("{item} {labels}").to_lowercase();
        if !query.split_whitespace().all(|q| match q.strip_prefix('#') {
            Some(tag) => labels["tags"]
                .as_array()
                .is_some_and(|tags| tags.iter().any(|t| text(t).eq_ignore_ascii_case(tag))),
            None => words.contains(q),
        }) {
            continue;
        }
        let mut entry = item.clone();
        entry["labels"] = labels.clone();
        result.push(entry);
    }
    if c.json {
        return c.print(&json!({"version":scan["version"],"items":result}));
    }
    for r in result {
        write_line(format!(
            "{:12} {:30} {}",
            safe(text(&r["kind"])),
            safe(text(&r["name"])),
            safe(text(&r["id"]))
        ))?
    }
    notices(scan);
    Ok(())
}

/// What the scan left out, on stderr so that scripts can keep reading the list.
fn notices(scan: &Value) {
    let warnings = scan["inventory"]["warnings"].as_array();
    let Some(warnings) = warnings.filter(|w| !w.is_empty()) else {
        return;
    };
    eprintln!("\nScan notices:");
    for warning in warnings {
        let mut line = text(warning).to_owned();
        // The interfaces have a button for this.
        if let Some((link, folder)) = line.split_once(". Use Add folder to index ")
            && let Some((_, target)) = link.split_once(" · linked to ")
        {
            let folder = folder.trim_end_matches(" if you trust it.");
            let folder = if folder == "this location" {
                target
            } else {
                folder
            };
            line = format!("{link}. If you trust it: rigrune path source {folder:?}");
        }
        eprintln!("  {}", safe(&line));
    }
}

fn mutate(c: &Client, cmd: Workspace, scan: Value) -> Result<Value> {
    let mut catalog: Catalog = serde_json::from_value(scan["catalog"].clone())?;
    let check = |id: &str| {
        ensure!(
            scan["inventory"]["items"]
                .as_array()
                .is_some_and(|rows| rows.iter().any(|r| r["id"] == id)),
            "Unknown resource ID"
        );
        Ok::<(), anyhow::Error>(())
    };
    match cmd {
        Workspace::Filter {
            name,
            query,
            kind,
            reader,
            location,
            delete,
        } => {
            if delete {
                ensure!(catalog.filters.remove(&name).is_some(), "Unknown filter")
            } else {
                catalog.filters.insert(
                    name,
                    crate::catalog::Filter {
                        query: query.unwrap_or_default(),
                        kind: kind.unwrap_or_else(|| "All".into()),
                        reader: reader.unwrap_or_default(),
                        location: location.join("\n"),
                    },
                );
            }
        }
        Workspace::Collection(op) => {
            use Collection::*;
            let name = match &op {
                Rename { name, .. }
                | Create { name }
                | Add { name, .. }
                | Remove { name, .. }
                | Color { name, .. }
                | Icon { name, .. }
                | Recipe { name }
                | Delete { name } => name,
            };
            ensure!(
                matches!(op, Create { .. }) || catalog.groups.contains(name),
                "Unknown collection"
            );
            match op {
                Rename { name, to } => {
                    return c.call(Request::Rename {
                        version: serde_json::from_value(scan["version"].clone())?,
                        from: name,
                        to,
                    });
                }
                Create { name } => catalog.add_group(&name),
                Add { name, ids } => {
                    for id in ids {
                        check(&id)?;
                        catalog
                            .labels
                            .entry(id)
                            .or_default()
                            .groups
                            .insert(name.clone());
                    }
                }
                Remove { name, ids } => {
                    for id in ids {
                        if let Some(labels) = catalog.labels.get_mut(&id) {
                            labels.groups.remove(&name);
                        }
                    }
                }
                Recipe { name } => {
                    catalog.recipes.insert(name, read_json()?);
                }
                Icon { name, icon } => {
                    if let Some(icon) = icon {
                        catalog.folder_icons.insert(name, icon);
                    } else {
                        catalog.folder_icons.remove(&name);
                    }
                }
                Color { name, color } => {
                    catalog.folder_colors.remove(&name);
                    if let Some(color) = color {
                        catalog.folder_colors.insert(name, color);
                    }
                }
                Delete { name } => {
                    ensure!(
                        !catalog
                            .groups
                            .iter()
                            .any(|g| g.starts_with(&format!("{name}/"))),
                        "Remove child collections first"
                    );
                    catalog.groups.remove(&name);
                    catalog.recipes.remove(&name);
                    catalog.folder_icons.remove(&name);
                    catalog.folder_colors.remove(&name);
                    for label in catalog.labels.values_mut() {
                        label.groups.remove(&name);
                    }
                }
            }
        }
        Workspace::Label {
            id,
            tag,
            untag,
            favorite,
            icon,
            color,
        } => {
            check(&id)?;
            let meta = catalog.labels.entry(id).or_default();
            meta.tags.extend(tag);
            for tag in untag {
                meta.tags.remove(&tag);
            }
            if let Some(f) = favorite {
                meta.favorite = f
            }
            if let Some(v) = icon {
                meta.icon = (!v.is_empty()).then_some(v)
            }
            if let Some(v) = color {
                meta.icon_color = (!v.is_empty()).then_some(v)
            }
        }
        Workspace::Path { kind, path, remove } => {
            let paths = if kind == "project" {
                &mut catalog.projects
            } else {
                &mut catalog.sources
            };
            if remove {
                ensure!(paths.remove(&path), "Path not registered")
            } else {
                paths.insert(path);
            }
        }
        Workspace::Root { key, path } => {
            catalog.roots.remove(&key);
            if let Some(path) = path {
                catalog.roots.insert(key, path);
            }
        }
        Workspace::Deployment { method, projects } => {
            let copy = method == "copy";
            if projects {
                ensure!(
                    copy || !catalog.copy_deployments,
                    "Every deployment is a copy now. Run rigrune deployment link first"
                );
                catalog.copy_into_projects = copy;
            } else {
                catalog.copy_deployments = copy;
            }
        }
        _ => unreachable!(),
    }
    c.call(Request::Save {
        version: scan["version"]
            .as_u64()
            .context("Missing catalog version")?,
        catalog,
    })
}
pub(super) fn run(c: &Client, cmd: Workspace) -> Result<()> {
    use Workspace::*;
    let req = match cmd {
        List { .. } => return list(c, cmd, &c.call(Request::Scan)?),
        Imports { check } => {
            let mut imports = c.call(Request::Scan)?["imports"].take();
            for entry in imports
                .as_array_mut()
                .into_iter()
                .flatten()
                .filter(|_| check)
            {
                let Some((repo, _)) = text(&entry["origin"]).split_once('@') else {
                    continue;
                };
                let result = c.call(Request::Browse {
                    repo: repo.into(),
                    revision: None,
                    paths: serde_json::from_value(entry["paths"].clone())?,
                    source: Some(text(&entry["path"]).into()),
                    name: None,
                    file: None,
                });
                match result {
                    Ok(update) => {
                        entry["latest"] = update["revision"].clone();
                        entry["changed"] = update["differences"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|file| file["path"].clone())
                            .collect();
                    }
                    Err(e) => entry["error"] = json!(e.to_string()),
                }
            }
            return c.print(&imports);
        }
        Collections | Catalog | Assignments | History => {
            let s = c.call(Request::Scan)?;
            return c.print(&match cmd{
                Collections=>json!({"groups":s["catalog"]["groups"],"recipes":s["catalog"]["recipes"],"memberships":s["memberships"]}),
                Catalog=>json!({"version":s["version"],"catalog":s["catalog"],"rootChoices":s["rootChoices"],"rootReaders":s["rootReaders"]}),
                Assignments=>s["assignments"].clone(),_=>s["history"].clone()
            });
        }
        Filter { .. }
        | Collection(_)
        | Label { .. }
        | Path { .. }
        | Root { .. }
        | Deployment { .. } => {
            let after = mutate(c, cmd, c.call(Request::Scan)?)?;
            return c.print(
                &json!({"version":after["version"],"warnings":after["inventory"]["warnings"]}),
            );
        }
        Save { version } => Request::Save {
            version,
            catalog: read_json()?,
        },
        Inspect {
            id,
            text: true,
            private,
            entry,
        } => {
            let result = c.call(Request::Inspect { id, private, entry })?;
            std::io::stdout().write_all(text(&result["text"]).as_bytes())?;
            return Ok(());
        }
        Inspect {
            id, private, entry, ..
        } => Request::Inspect { id, private, entry },
        Configure { id, expected } => Request::Configure {
            id,
            expected,
            fields: read_json()?,
        },
        Edit {
            id,
            expected,
            apply,
            entry,
        } => Request::Edit {
            id,
            expected,
            text: input()?,
            review: apply,
            entry,
        },
        Compat {
            harness,
            off,
            apply,
        } => Request::Compat {
            harness,
            on: !off,
            review: apply,
            now: false,
        },
        Create {
            kind,
            name,
            description,
            group,
        } => {
            let ids = |scan: &Value| {
                scan["inventory"]["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|r| text(&r["id"]).to_owned())
                    .collect::<BTreeSet<_>>()
            };
            let before = c.call(Request::Scan)?;
            let after = c.call(Request::Create {
                version: before["version"].as_u64().context("Invalid version")?,
                kind: kind[..1].to_uppercase() + &kind[1..],
                name,
                description,
                group,
            })?;
            let before = ids(&before);
            let created = after["inventory"]["items"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|r| !before.contains(text(&r["id"])))
                .context("The new resource is missing from the scan")?;
            return c.print(&json!({
                "id": created["id"], "name": created["name"], "path": created["path"],
            }));
        }
        External { id } => Request::External { id },
        Batch { version, apply } => Request::Batch {
            version,
            rows: read_json()?,
            review: apply,
        },
        Digests { version } => Request::Digests {
            version: c.version(version)?,
        },
        Compare { peer, differences } => return compare(c, &peer, differences),
        Export { ids } => {
            return c.print(
                &c.call(Request::Export {
                    ids: ids.into_iter().collect(),
                })?["package"],
            );
        }
        Import { group, version } => Request::Import {
            version: c.version(version)?,
            package: read_json::<Package>()?,
            group,
        },
        Update { source, version } => Request::Update {
            version,
            source,
            package: read_json()?,
        },
        Outcome { id } => Request::Outcome { id },
    };
    c.print(&c.call(req)?)
}

fn compare(c: &Client, peer: &str, only_changes: bool) -> Result<()> {
    let other = Client::new((peer != "local").then(|| peer.into()), None, c.json)?;
    ensure!(c.host != other.host, "Choose two different machines");
    for machine in [c, &other] {
        ensure!(
            machine.host.is_none() || machine.identity.is_some(),
            "{0} isn't a saved machine. Add it with rigrune machine add {0}",
            machine.name()
        );
    }
    let mut keys = Vec::new();
    let mut sides = Vec::new();
    for machine in [c, &other] {
        let mut data = machine.call(Request::Scan)?;
        let version = data["version"].as_u64().context("Invalid version")?;
        let mut hashes = machine.call(Request::Digests { version })?;
        if hashes["problems"].is_null() {
            eprintln!(
                "{} runs an older RigRune, so only skills and MCP servers are compared.",
                machine.name()
            );
        }
        keys.push(
            json!([
                machine.host.as_deref().unwrap_or(""),
                machine.identity.as_deref().unwrap_or("local")
            ])
            .to_string(),
        );
        let digests = hashes["digests"].take();
        sides.push(serde_json::from_value::<crate::package::Side>(json!({
            "home": data["home"].take(),
            "items": data["inventory"]["items"].take(),
            "digests": digests,
            "problems": hashes["problems"].take(),
        }))?);
    }
    keys.sort();
    let key = format!("baseline:{}", keys.join("|"));
    let mut base: BTreeMap<String, String> = preferences()?
        .get(&key)
        .cloned()
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default();
    let [left, right] = &sides[..] else {
        unreachable!("two machines")
    };
    let mut rows = Vec::new();
    for row in crate::package::compare(left, right, &base.clone()) {
        if let Some(digest) = &row.shared {
            base.insert(row.key.clone(), digest.clone());
            if only_changes {
                continue;
            }
        }
        let side = |ids: &[String], side: &crate::package::Side| {
            ids.iter()
                .map(|id| json!({"id": id, "digest": side.digests.get(id)}))
                .collect::<Vec<_>>()
        };
        rows.push(json!({
            "name": row.key,
            "state": row.state,
            "left": side(&row.left, left),
            "right": side(&row.right, right),
        }));
    }
    set(&key, json!(base))?;
    c.print(&json!({"left":c.name(),"right":other.name(),"rows":rows}))
}

pub(super) fn add_servers(
    c: &Client,
    group: String,
    name: Option<String>,
    env: &[String],
    preview: bool,
    source: Vec<String>,
) -> Result<()> {
    let text = match source.as_slice() {
        [] => input()?,
        [one] => one.clone(),
        // The shell already split the command. Quote it again to read it.
        words => words
            .iter()
            .map(|word| format!("'{}'", word.replace('\'', "'\\''")))
            .collect::<Vec<_>>()
            .join(" "),
    };
    let mut servers: Vec<crate::mcp::add::Draft> =
        serde_json::from_value(c.call(Request::McpRead { text })?["servers"].take())?;
    for server in &mut servers {
        server.skip_headers();
    }
    if let Some(name) = name {
        let [server] = servers.as_mut_slice() else {
            anyhow::bail!("--name works with one server. This config has several");
        };
        server.name = name;
    }
    for value in env {
        let (key, value) = match value.split_once('=') {
            Some((key, value)) => (key, value.to_owned()),
            None => (
                value.as_str(),
                std::env::var(value).with_context(|| format!("{value} isn't set in this shell"))?,
            ),
        };
        let alone = servers.len() == 1;
        let mut set = false;
        for server in &mut servers {
            let local = server.config.get("url").is_none();
            let named = server.config["env"].get(key).is_some();
            if named || local && alone {
                server.config["env"][key] = json!(value);
                set = true;
            }
        }
        ensure!(set, "No server here takes {key}");
    }
    if preview {
        for env in servers
            .iter_mut()
            .filter_map(|server| server.config.get_mut("env")?.as_object_mut())
        {
            for value in env.values_mut() {
                *value = json!(if value == "" { "(needed)" } else { "(hidden)" });
            }
        }
        return c.print(&json!({ "servers": servers }));
    }
    let empty = servers
        .iter()
        .filter_map(|server| server.config["env"].as_object())
        .flatten()
        .filter(|(key, value)| *value == "" && !env.iter().any(|e| e == &format!("{key}=")))
        .map(|(key, _)| key.as_str())
        .collect::<BTreeSet<_>>();
    ensure!(
        empty.is_empty(),
        "Set {} with --env NAME=VALUE, or leave it out with --env NAME=",
        empty.into_iter().collect::<Vec<_>>().join(" and ")
    );
    let added = servers
        .iter()
        .map(|server| json!({"name":server.name,"notes":server.notes}))
        .collect::<Vec<_>>();
    c.call(Request::McpAdd {
        version: c.version(None)?,
        group,
        servers,
        origin: None,
    })?;
    c.print(&json!({ "added": added }))
}
