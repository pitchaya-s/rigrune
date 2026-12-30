use super::{
    client::*,
    deploy::{columns, reminder},
    names::{Names, compact, counted, listed, one_per_server, short, title, typed},
    review::{self, Consent},
    *,
};
use crate::{Catalog, package::Package};
use anyhow::{Context, ensure};
use serde_json::json;
use std::collections::BTreeMap;

#[derive(Subcommand)]
pub(super) enum Workspace {
    /// Find skills, agents, MCP servers and other resources
    #[command(alias = "resources")]
    List {
        /// Words from a name, path or description, or a #tag
        query: Option<String>,
        /// Only what is in this collection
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
        /// Only resources with the same contents as another one
        #[arg(long, conflicts_with = "similar_names")]
        duplicates: bool,
        /// Only resources that share a name with a different one
        #[arg(long)]
        similar_names: bool,
        /// A search saved with rigrune filter
        #[arg(long)]
        filter: Option<String>,
    },
    /// Save or delete a search for rigrune list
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
    /// List collections and where they are deployed, or what is in one
    Collections {
        #[arg(value_name = "COLLECTION")]
        name: Option<String>,
    },
    /// Create, fill, rename or delete a collection
    #[command(subcommand)]
    Collection(Collection),
    /// Change tags, favorites and icons
    Label {
        /// A name, path or ID
        #[arg(value_name = "RESOURCE")]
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
    /// Print collections, labels, folders and saved searches
    Catalog,
    /// Replace what `catalog` printed with JSON from stdin
    Save {
        #[arg(long)]
        version: u64,
    },
    /// Add or remove projects or folders of resources
    Path {
        /// `project` for a repository, `source` for a folder of resources
        #[arg(value_parser=["project","source"])]
        kind: String,
        #[arg(required = true, value_name = "PATH")]
        paths: Vec<PathBuf>,
        #[arg(long)]
        remove: bool,
    },
    /// Set where a harness keeps its files, or reset it without a path
    Root { key: String, path: Option<PathBuf> },
    /// Choose live links or copies, and whether Git shows them in projects
    Deployment {
        /// Copy or link new deployments, or hide or show all in Git
        #[arg(value_parser=["copy","link","hide","show"])]
        method: String,
        /// Copy or link only into projects, so you can commit copies
        #[arg(long)]
        projects: bool,
    },
    /// Read a resource
    Inspect {
        /// A name, path or ID
        #[arg(value_name = "RESOURCE")]
        id: String,
        /// Only the text
        #[arg(long)]
        text: bool,
        /// Also show files with private account state, such as ~/.claude.json
        #[arg(long)]
        private: bool,
        /// Only this MCP server's or hook's entry in its file
        #[arg(long)]
        entry: bool,
    },
    /// Turn a JSON object of fields on stdin into text for `edit`
    Configure {
        #[arg(value_name = "RESOURCE")]
        id: String,
        #[arg(long)]
        expected: String,
    },
    /// Save edited text from stdin, after a review
    Edit {
        /// A name, path or ID
        #[arg(value_name = "RESOURCE")]
        id: String,
        /// The revision from `inspect` that the edit started from
        #[arg(long)]
        expected: String,
        #[command(flatten)]
        consent: Consent,
        /// The text on stdin is the entry from `inspect --entry`
        #[arg(long)]
        entry: bool,
    },
    /// Stop a harness from reading what belongs to others
    Compat {
        /// Copilot, Grok, Kilo Code or OpenCode
        harness: String,
        /// Let it read them again
        #[arg(long)]
        off: bool,
        #[command(flatten)]
        consent: Consent,
    },
    /// Start a new skill, agent or command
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
    /// Give the library its own copy of what a harness or project has
    ///
    /// The copy takes its place in collections, so they no longer depend on
    /// the harness. What the harness has stays as it is.
    #[command(
        after_help = "Examples:\n  rigrune copy my-skill\n  rigrune copy ~/.codex/config.toml#docs"
    )]
    Copy {
        #[arg(required = true, value_name = "RESOURCE")]
        ids: Vec<String>,
    },
    /// Open a resource in your editor
    External {
        /// A name, path or ID
        #[arg(value_name = "RESOURCE")]
        id: String,
    },
    /// Write resources to stdout as a package
    Export {
        #[arg(required = true, value_name = "RESOURCE")]
        ids: Vec<String>,
    },
    /// Add a package from stdin
    Import {
        #[arg(default_value = "")]
        group: String,
        #[arg(long)]
        version: Option<u64>,
    },
    /// Replace what was imported with a package from stdin
    Update {
        source: PathBuf,
        #[arg(long)]
        version: u64,
    },
    /// List what you installed, and what has a newer version
    Imports {
        /// Look for newer files on GitHub
        #[arg(long)]
        check: bool,
    },
    /// Review a JSON array of deployment changes from stdin
    ///
    /// Repeat with --apply REVIEW to make them.
    Batch {
        #[arg(long)]
        version: u64,
        #[arg(long)]
        apply: Option<String>,
    },
    /// Print a hash of each resource
    Digests {
        #[arg(long)]
        version: Option<u64>,
    },
    /// Show what differs on another machine
    Compare {
        /// The other machine
        #[arg(value_name = "MACHINE")]
        peer: String,
        /// Leave out what is the same
        #[arg(long)]
        differences: bool,
    },
}
#[derive(Subcommand)]
pub(super) enum Collection {
    /// Rename or move a collection. Its deployments follow
    Rename { name: String, to: String },
    /// Start a collection. Use Parent/Child for one inside another
    Create {
        name: String,
        /// What to put in it, by name, path or ID
        #[arg(value_name = "RESOURCE")]
        ids: Vec<String>,
        /// An icon's name, such as rocket
        #[arg(long)]
        icon: Option<String>,
    },
    /// Put collections in a folder, or back at the top level without --to
    Move {
        #[arg(required = true, value_name = "COLLECTION")]
        names: Vec<String>,
        #[arg(long, value_name = "FOLDER")]
        to: Option<String>,
    },
    /// Keep collections at the top
    Pin {
        #[arg(required = true, value_name = "COLLECTION")]
        names: Vec<String>,
    },
    /// Put pinned collections back in their place
    Unpin {
        #[arg(required = true, value_name = "COLLECTION")]
        names: Vec<String>,
    },
    /// Add resources by name, path or ID
    Add {
        name: String,
        #[arg(required = true, value_name = "RESOURCE")]
        ids: Vec<String>,
    },
    /// Take resources out. Their files stay
    Remove {
        name: String,
        #[arg(required = true, value_name = "RESOURCE")]
        ids: Vec<String>,
    },
    /// Replace the recipe with JSON on stdin (includes, filters and omit)
    Recipe { name: String },
    /// Set an icon, or leave it out for the folder icon
    Icon { name: String, icon: Option<String> },
    /// Set a color such as #335577, or leave it out to clear it
    Color { name: String, color: Option<String> },
    /// Delete a collection. What was in it stays in the library
    Delete { name: String },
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
        similar_names,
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
        let names = Names::new(c, scan);
        let places = location.iter().map(|word| names.location(word.clone()));
        places.collect::<Vec<_>>().join("\n")
    };
    let members = group
        .as_ref()
        .map(|g| {
            let group = Names::new(c, scan).group(g)?;
            anyhow::Ok(&scan["memberships"][group])
        })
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
    // The group of copies that a resource is in.
    let mut copies = BTreeMap::new();
    for (i, group) in scan["copies"].as_array().into_iter().flatten().enumerate() {
        copies.extend(
            group
                .as_array()
                .into_iter()
                .flatten()
                .map(|id| (text(id), i)),
        );
    }
    // The different contents under each name.
    let mut versions = BTreeMap::<_, BTreeSet<_>>::new();
    if similar_names {
        for item in items {
            if let Some(version) = scan["variants"][text(&item["id"])].as_str() {
                versions.entry(key(item)).or_default().insert(version);
            }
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
            || duplicates && !copies.contains_key(id)
            || similar_names && versions.get(&key(item)).is_none_or(|v| v.len() < 2)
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
                // `claude` is Claude Code, as in every other command.
                let wanted = tool(wanted).map_or(wanted.trim(), |(name, _)| name);
                readers.iter().any(|r| r.eq_ignore_ascii_case(wanted))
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
    if duplicates {
        // Copies can have different names.
        result.sort_by_key(|item| copies.get(text(&item["id"])));
    }
    if c.json {
        return c.print(&json!({"version":scan["version"],"items":result}));
    }
    if result.is_empty() {
        eprintln!("Nothing matches.");
        notices(scan);
        return Ok(());
    }
    let home = text(&scan["home"]);
    let mut result = result.iter().collect();
    one_per_server(scan, &mut result);
    let table = result.iter().map(|r| {
        let id = text(&r["id"]);
        [
            text(&r["kind"]).to_owned(),
            title(r).to_owned(),
            match scan["inventory"]["shared"][id].is_string() {
                true => "shared config".into(),
                false => short(id, home),
            },
        ]
    });
    columns(&table.collect::<Vec<_>>())?;
    notices(scan);
    Ok(())
}

/// What the scan left out, on stderr so that scripts can keep reading the list.
fn notices(scan: &Value) {
    let warnings = scan["inventory"]["warnings"].as_array();
    let Some(warnings) = warnings.filter(|w| !w.is_empty()) else {
        return;
    };
    let home = format!("{}/", text(&scan["home"]));
    let near = |line: &str| line.replace(&home, "~/");
    eprintln!("\nScan notices:");
    for warning in warnings {
        let warning = text(warning);
        let mut line = near(warning);
        // The interfaces have a button for this.
        if let Some((link, folder)) = warning.split_once(". Use Add folder to index ")
            && let Some((_, target)) = link.split_once(" · linked to ")
        {
            let folder = folder.trim_end_matches(" if you trust it.");
            let folder = if folder == "this location" {
                target
            } else {
                folder
            };
            // A shell doesn't expand ~ in quotes.
            line = format!(
                "{}. If you trust it: rigrune path source {folder:?}",
                near(link)
            );
        }
        eprintln!("  {}", safe(&line));
    }
}

/// Add resources to a collection, and say which.
fn put(
    catalog: &mut Catalog,
    names: &Names,
    group: &str,
    words: Vec<String>,
) -> Result<Vec<String>> {
    let mut added = vec![];
    for word in words {
        let id = names.resource(&word)?;
        added.push(names.of(&id));
        let labels = catalog.labels.entry(id).or_default();
        labels.groups.insert(group.to_owned());
    }
    Ok(added)
}

/// Change the catalog, and say what changed.
fn mutate(c: &Client, cmd: Workspace, scan: Value) -> Result<(Value, String)> {
    let mut catalog: Catalog = serde_json::from_value(scan["catalog"].clone())?;
    let names = Names::new(c, &scan);
    let version = scan["version"]
        .as_u64()
        .context("Missing catalog version")?;
    let mut done = "Saved.".to_owned();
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
                ensure!(catalog.filters.remove(&name).is_some(), "Unknown filter");
                done = format!("Deleted the filter {name}.");
            } else {
                done = c.hint(format!(
                    "Saved. Use it with rigrune list --filter {}",
                    typed(&name)
                ));
                catalog.filters.insert(
                    name,
                    crate::catalog::Filter {
                        query: query.unwrap_or_default(),
                        kind: kind.unwrap_or_else(|| "All".into()),
                        reader: reader.unwrap_or_default(),
                        location: location
                            .into_iter()
                            .map(|word| names.location(word))
                            .collect::<Vec<_>>()
                            .join("\n"),
                    },
                );
            }
        }
        Workspace::Collection(mut op) => {
            use Collection::*;
            match &mut op {
                Create { .. } => {}
                Move { names: all, .. } | Pin { names: all } | Unpin { names: all } => {
                    for name in all {
                        *name = names.group(name)?;
                    }
                }
                Rename { name, .. }
                | Add { name, .. }
                | Remove { name, .. }
                | Color { name, .. }
                | Icon { name, .. }
                | Recipe { name }
                | Delete { name } => *name = names.group(name)?,
            }
            match op {
                Rename { name, to } => {
                    let done = format!("Renamed {name} to {to}.");
                    let from = name;
                    let after = c.call(Request::Rename { version, from, to })?;
                    return Ok((after, done));
                }
                Move { names: all, to } => {
                    let folder = match to {
                        Some(to) => names.group(&to).unwrap_or(to),
                        None => String::new(),
                    };
                    let place = match &*folder {
                        "" => "the top level",
                        folder => folder,
                    };
                    let done = format!("Moved {} to {place}.", listed(&all));
                    let after = c.call(Request::Move {
                        version,
                        names: all,
                        folder,
                    })?;
                    return Ok((after, done));
                }
                Pin { names: all } => {
                    done = format!("Pinned {}.", listed(&all));
                    catalog.pinned.extend(all);
                }
                Unpin { names: all } => {
                    done = format!("Unpinned {}.", listed(&all));
                    catalog.pinned.retain(|name| !all.contains(name));
                }
                Create { name, ids, icon } => {
                    ensure!(
                        !catalog.groups.contains(&name),
                        "You already have a collection called {name}"
                    );
                    done = if ids.is_empty() {
                        c.hint(format!(
                            "Created {name}. Fill it with rigrune collection add {} RESOURCE",
                            typed(&name)
                        ))
                    } else {
                        let added = put(&mut catalog, &names, &name, ids)?;
                        format!("Created {name} with {}.", listed(&added))
                    };
                    catalog.add_group(&name);
                    if let Some(icon) = icon {
                        catalog.folder_icons.insert(name, icon);
                    }
                }
                Add { name, ids } => {
                    let added = put(&mut catalog, &names, &name, ids)?;
                    done = format!("Added {} to {name}.", listed(&added));
                }
                Remove { name, ids } => {
                    let mut removed = vec![];
                    for word in ids {
                        // One that is gone from disk has only its ID left.
                        let id = match names.member(&word, &name) {
                            Err(_) if catalog.labels.contains_key(&word) => word,
                            found => found?,
                        };
                        removed.push(names.of(&id));
                        if let Some(labels) = catalog.labels.get_mut(&id) {
                            labels.groups.remove(&name);
                        }
                    }
                    done = format!("Removed {} from {name}.", listed(&removed));
                }
                Recipe { name } => {
                    catalog.recipes.insert(name, read_json()?);
                }
                Icon { name, icon } => {
                    done = format!("Changed the icon of {name}.");
                    if let Some(icon) = icon {
                        catalog.folder_icons.insert(name, icon);
                    } else {
                        catalog.folder_icons.remove(&name);
                    }
                }
                Color { name, color } => {
                    done = format!("Changed the color of {name}.");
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
                    done = format!("Deleted {name}. What was in it is still in the library.");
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
            let id = names.resource(&id)?;
            done = format!("Updated {}.", names.of(&id));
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
        Workspace::Path {
            kind,
            paths,
            remove,
        } => {
            let project = kind == "project";
            let listed_paths = if project {
                &mut catalog.projects
            } else {
                &mut catalog.sources
            };
            let mut changed = vec![];
            for path in paths {
                let path = match c.host {
                    None if !remove || !path.is_absolute() => path
                        .canonicalize()
                        .with_context(|| format!("Can't open {}", path.display()))?,
                    _ => path,
                };
                let shown = short(&path.to_string_lossy(), names.home);
                if remove {
                    ensure!(listed_paths.remove(&path), "{shown} isn't on the list");
                } else {
                    listed_paths.insert(path.clone());
                }
                changed.push((path, shown));
            }
            let what = match (project, changed.len()) {
                (true, 1) => "project",
                (true, _) => "projects",
                (false, 1) => "folder",
                (false, _) => "folders",
            };
            let shown = changed.iter().map(|(_, shown)| shown.clone());
            let shown = listed(&shown.collect::<Vec<_>>());
            if remove {
                done = format!("Removed the {what} {shown}. The files are still there.");
            } else {
                done = format!("Added the {what} {shown}.");
                let after = c.call(Request::Save { version, catalog })?;
                if project {
                    done += &packages(&after, &changed, names.home);
                }
                return Ok((after, done));
            }
        }
        Workspace::Root { key, path } => {
            catalog.roots.remove(&key);
            done = match path {
                Some(path) => {
                    let line = format!("RigRune reads {} instead of ~/{key} now.", path.display());
                    catalog.roots.insert(key, path);
                    line
                }
                None => format!("RigRune reads ~/{key} again."),
            };
        }
        Workspace::Deployment { method, projects } if method == "hide" || method == "show" => {
            ensure!(!projects, "Only copy and link take --projects");
            let hide = method == "hide";
            done = if hide {
                "Git ignores what RigRune puts into your projects, only on this machine."
            } else {
                "Git shows what RigRune puts into your projects."
            }
            .into();
            catalog.hide_from_git = Some(hide);
        }
        Workspace::Deployment { method, projects } => {
            let copy = method == "copy";
            done = format!(
                "New deployments{} use {}.",
                if projects { " into projects" } else { "" },
                if copy { "copies" } else { "live links" }
            );
            if projects {
                ensure!(
                    copy || !catalog.copy_deployments,
                    "Every deployment is a copy now. Run rigrune deployment link first"
                );
                catalog.copy_into_projects = copy;
            } else {
                catalog.copy_deployments = copy;
            }
            if copy {
                done += if catalog.hides_from_git() {
                    " Git still ignores them in projects. To commit them, run rigrune deployment show."
                } else {
                    " Git shows the ones in projects, so you can commit them."
                };
            }
        }
        _ => unreachable!(),
    }
    Ok((c.call(Request::Save { version, catalog })?, done))
}

/// Folders inside the new projects that have resources of their own.
fn packages(after: &Value, added: &[(PathBuf, String)], home: &str) -> String {
    let suggested = after["suggestedProjects"].as_array().into_iter().flatten();
    let inside = suggested.map(text).filter(|path| {
        let within =
            |(project, _): &(PathBuf, String)| std::path::Path::new(path).starts_with(project);
        added.iter().any(within)
    });
    let inside = inside.map(|path| {
        // The shell only expands ~ outside quotes.
        let shown = short(path, home);
        typed(if typed(&shown) == shown { &shown } else { path })
    });
    let inside = inside.collect::<Vec<_>>();
    if inside.is_empty() {
        return String::new();
    }
    format!(
        "\nThese folders in it have their own resources. Add the ones you work in:\n  rigrune path project {}",
        inside.join(" ")
    )
}

fn collections(c: &Client) -> Result<()> {
    let s = c.call(Request::Scan)?;
    let groups = s["catalog"]["groups"].as_array().context("No catalog")?;
    if !c.words() {
        return c.print(&json!({
            "groups": groups,
            "recipes": s["catalog"]["recipes"],
            "memberships": s["memberships"],
        }));
    }
    if groups.is_empty() {
        return write_line(
            c.hint("No collections yet. Start one with rigrune collection create NAME"),
        );
    }
    let pinned = s["catalog"]["pinned"].as_array();
    let pinned = |group: &Value| pinned.is_some_and(|all| all.contains(group));
    let (first, rest): (Vec<_>, Vec<_>) = groups.iter().partition(|group| pinned(group));
    let table = first.into_iter().chain(rest).map(|group| {
        let members = s["memberships"][text(group)].as_object();
        let harnesses = s["assignments"].as_array().into_iter().flatten();
        let harnesses = harnesses
            .filter(|a| a["target"]["group"] == *group)
            .map(|a| text(&a["target"]["harness"]).to_owned())
            .collect::<BTreeSet<_>>();
        [
            text(group).to_owned(),
            counted(members.map_or(0, |m| m.len()), "resource"),
            match harnesses.len() {
                0 => String::new(),
                _ => listed(&harnesses.into_iter().collect::<Vec<_>>()),
            },
            if pinned(group) { "pinned" } else { "" }.to_owned(),
        ]
    });
    columns(&table.collect::<Vec<_>>())
}

fn imported(c: &Client, imports: &Value, check: bool) -> Result<()> {
    let rows = imports.as_array().context("Missing imports")?;
    if !c.words() {
        return c.print(imports);
    }
    if rows.is_empty() {
        return write_line(c.hint("Nothing imported. Find something with rigrune search"));
    }
    let home = c.home()?;
    let table = rows.iter().map(|entry| {
        let paths = entry["paths"].as_array().into_iter().flatten();
        let repo = text(&entry["origin"]).split('@').next().unwrap_or_default();
        let names = paths.map(|path| crate::package::discovery::folder(text(path), repo));
        let changed = entry["changed"].as_array().map_or(0, Vec::len);
        let state = match entry["error"].as_str() {
            _ if !check => String::new(),
            Some(error) => error.into(),
            None if changed > 0 => format!("{} changed", counted(changed, "file")),
            None if entry["latest"].is_null() => "no version to compare".into(),
            None => "up to date".into(),
        };
        let origin = text(&entry["origin"]);
        // "owner/repository@commit" or "mcp.example.com / server name".
        let (from, server) = origin.split_once(" / ").unwrap_or((origin, ""));
        let names = match names.collect::<Vec<_>>() {
            none if none.is_empty() => server.to_owned(),
            names => listed(&names),
        };
        [
            from.split('@').next().unwrap_or(from).to_owned(),
            names,
            state,
            compact(text(&entry["path"]), &home),
        ]
    });
    columns(&table.collect::<Vec<_>>())
}

/// The ID that a name or path stands for.
fn resource(c: &Client, word: String) -> Result<String> {
    // Some files have an ID without being in the library.
    if word.starts_with("native:") {
        return Ok(word);
    }
    Names::new(c, &c.call(Request::Scan)?).resource(&word)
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
                    plugin: None,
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
            return imported(c, &imports, check);
        }
        Collections { name: None } => return collections(c),
        Collections { name } => {
            let scan = c.call(Request::Scan)?;
            let all = List {
                query: None,
                group: name,
                reader: None,
                kind: None,
                location: vec![],
                favorites: false,
                duplicates: false,
                similar_names: false,
                filter: None,
            };
            return list(c, all, &scan);
        }
        Catalog => {
            let s = c.call(Request::Scan)?;
            return c.print(&json!({
                "version": s["version"],
                "catalog": s["catalog"],
                "rootChoices": s["rootChoices"],
                "rootReaders": s["rootReaders"],
            }));
        }
        Filter { .. }
        | Collection(_)
        | Label { .. }
        | Path { .. }
        | Root { .. }
        | Deployment { .. } => {
            let group = match &cmd {
                Collection(self::Collection::Add { name, .. })
                | Collection(self::Collection::Remove { name, .. }) => Some(name.clone()),
                _ => None,
            };
            let paths = matches!(cmd, Path { .. });
            let (after, done) = mutate(c, cmd, c.call(Request::Scan)?)?;
            if c.words() {
                for line in done.lines() {
                    write_line(safe(line))?;
                }
                let group = group.and_then(|name| Names::new(c, &after).group(&name).ok());
                if let Some(next) = group.and_then(|name| reminder(c, &after, &name)) {
                    write_line(next)?;
                }
                if paths {
                    notices(&after);
                }
                return Ok(());
            }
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
            let id = resource(c, id)?;
            let result = c.call(Request::Inspect { id, private, entry })?;
            std::io::stdout().write_all(text(&result["text"]).as_bytes())?;
            return Ok(());
        }
        Inspect {
            id, private, entry, ..
        } => {
            let id = resource(c, id)?;
            let result = c.call(Request::Inspect { id, private, entry })?;
            if !c.words() {
                return c.print(&result);
            }
            write_line(text(&result["text"]).trim_end())?;
            let home = c.home()?;
            let mut path = short(text(&result["path"]), &home);
            if let Some(real) = result["linked"].as_str() {
                path += &format!(", a link to {},", short(real, &home));
            }
            eprintln!(
                "\n{} at revision {}",
                safe(&path),
                text(&result["revision"])
            );
            return Ok(());
        }
        Configure { id, expected } => Request::Configure {
            id: resource(c, id)?,
            expected,
            fields: read_json()?,
        },
        Edit {
            id,
            expected,
            consent,
            entry,
        } => {
            let (id, text) = (resource(c, id)?, input()?);
            return review::run(c, consent, "Edit", |review| Request::Edit {
                id: id.clone(),
                expected: expected.clone(),
                text: text.clone(),
                review,
                entry,
            });
        }
        Compat {
            harness,
            off,
            consent,
        } => {
            let harness = match tool(&harness) {
                Ok((name, _)) => name.to_owned(),
                Err(_) => harness,
            };
            let heading = if off {
                format!("Let {harness} read what belongs to other harnesses")
            } else {
                format!("Keep {harness} to its own skills and servers")
            };
            return review::run(c, consent, &heading, |review| Request::Compat {
                harness: harness.clone(),
                on: !off,
                review,
                now: false,
            });
        }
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
            return c.say(
                &json!({
                    "id": created["id"], "name": created["name"], "path": created["path"],
                }),
                || {
                    let home = text(&after["home"]);
                    let items = after["inventory"]["items"].as_array();
                    let same = |r: &&Value| title(r).eq_ignore_ascii_case(title(created));
                    let alone = items.into_iter().flatten().filter(same).count() == 1;
                    let word = match alone {
                        true => title(created).to_owned(),
                        false => short(text(&created["id"]), home),
                    };
                    format!(
                        "Created {}\nOpen it with rigrune external {}",
                        safe(&short(text(&created["path"]), home)),
                        typed(&word)
                    )
                },
            );
        }
        Copy { ids } => {
            let before = c.call(Request::Scan)?;
            let names = Names::new(c, &before);
            let ids = ids.iter().map(|word| names.resource(word));
            let ids = ids.collect::<Result<BTreeSet<_>>>()?;
            let after = c.call(Request::CopyToLibrary {
                version: before["version"].as_u64().context("Invalid version")?,
                ids: ids.clone(),
            })?;
            let copied = ids.iter().map(|id| names.of(id)).collect::<BTreeSet<_>>();
            let labels = ids.iter().map(|id| &before["catalog"]["labels"][id]);
            let groups = labels.filter_map(|l| l["groups"].as_array()).flatten();
            let groups = groups.map(|g| safe(text(g))).collect::<BTreeSet<_>>();
            return c.say(
                &json!({"version": after["version"], "copied": copied, "collections": groups}),
                || {
                    let copied = listed(&copied.iter().map(|n| safe(n)).collect::<Vec<_>>());
                    let copies = if ids.len() == 1 { "copy" } else { "copies" };
                    match groups.is_empty() {
                        true => format!("The library has its own {copies} of {copied} now."),
                        false => format!(
                            "The library has its own {copies} of {copied} now, in {}.",
                            listed(&groups.into_iter().collect::<Vec<_>>())
                        ),
                    }
                },
            );
        }
        External { id } => {
            let result = c.call(Request::External {
                id: resource(c, id)?,
            })?;
            return c.say(&result, || "Opened.".into());
        }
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
            let scan = c.call(Request::Scan)?;
            let names = Names::new(c, &scan);
            let ids = ids.iter().map(|word| names.resource(word));
            let ids = ids.collect::<Result<_>>()?;
            return share(c, c.call(Request::Export { ids })?["package"].take());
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
    if c.words() {
        return differences(&rows, c.name(), other.name());
    }
    c.print(&json!({"left":c.name(),"right":other.name(),"rows":rows}))
}

fn differences(rows: &[Value], left: &str, right: &str) -> Result<()> {
    if rows.is_empty() {
        return write_line("Nothing differs.");
    }
    let table = rows.iter().map(|row| {
        [
            title(row).to_owned(),
            match text(&row["state"]) {
                "Left only" => format!("only on {left}"),
                "Right only" => format!("only on {right}"),
                "Left changed" => format!("changed on {left}"),
                "Right changed" => format!("changed on {right}"),
                "Conflict" => "changed on both".into(),
                "In sync" => "same".into(),
                "Unavailable" => "can't be read".into(),
                _ => "different".into(),
            },
        ]
    });
    columns(&table.collect::<Vec<_>>())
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
        if let Some(package) = &server.newest {
            server.notes.push(format!(
                "{package} has no fixed version, so a new release can change what runs."
            ));
        }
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
        return c.say(&json!({ "servers": servers }), || {
            let shown = servers.iter().map(|server| {
                let runs = serde_json::to_string_pretty(&server.config).unwrap_or_default();
                let notes = server.notes.iter().map(|note| format!("\n{}", safe(note)));
                format!("{} {runs}{}", safe(&server.name), notes.collect::<String>())
            });
            format!(
                "This would be added:\n\n{}",
                shown.collect::<Vec<_>>().join("\n\n")
            )
        });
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
    let servers_added = servers.iter().map(|s| s.name.clone()).collect::<Vec<_>>();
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
    c.say(&json!({ "added": added }), || {
        let names = servers_added.iter().map(|name| safe(name));
        format!("Added {}.", listed(&names.collect::<Vec<_>>()))
    })
}
