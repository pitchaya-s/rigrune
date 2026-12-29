//! Start a new skill, agent or command in the library, add MCP servers, or
//! copy what a harness has.
use super::{
    Files, Package,
    contents::{self, Contents, KINDS, contents, installed_id},
    record,
};
use crate::{
    deploy::Ids,
    inventory::{self, Inventory, Resource},
    mcp::{self, add, shared},
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

/// What to start. The description tells a harness when to use the resource.
pub(crate) struct Draft {
    pub kind: String,
    pub name: String,
    pub description: String,
    pub group: String,
}

/// The rule skills share across harnesses. Agents and commands follow it too,
/// so a new resource can be deployed anywhere under the same name.
fn portable(name: &str) -> bool {
    name.len() <= 64
        && name.split('-').all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}

pub(crate) fn create(
    root: &Path,
    draft: Draft,
    inv: &Inventory,
    state: &mut crate::State,
) -> Result<()> {
    let Draft {
        kind,
        name,
        description,
        group,
    } = draft;
    ensure!(
        portable(&name),
        "Use lowercase letters, digits and single hyphens in the name, up to 64 characters"
    );
    ensure!(
        kind != "Skill" || !matches!(name.as_str(), "agents" | "commands" | "hooks"),
        "The library uses the name {name} for a folder. Choose another name."
    );
    let description = description.split_whitespace().collect::<Vec<_>>().join(" ");
    ensure!(
        !description.is_empty() || kind == "Command",
        "Describe when to use it"
    );
    ensure!(
        description.chars().count() <= 1024,
        "Keep the description under 1,024 characters"
    );
    let store = root.join("bundles");
    let file = if kind == "Skill" {
        name.clone()
    } else {
        format!("{name}.md")
    };
    ensure!(
        !inv.items
            .iter()
            .any(|r| r.kind == kind && r.name == file && r.path.starts_with(&store)),
        "The library already has {} {} named {name}",
        if kind == "Agent" { "an" } else { "a" },
        kind.to_lowercase(),
    );
    let quoted = serde_json::to_string(&description)?;
    let mut pack = Package {
        format: 1,
        ..Default::default()
    };
    match kind.as_str() {
        "Skill" => {
            let title = name.replace('-', " ");
            let title = title[..1].to_uppercase() + &title[1..];
            let text = format!(
                "---\nname: {name}\ndescription: {quoted}\n---\n\n# {title}\n\nWrite the steps to follow here.\n"
            );
            pack.skills
                .insert(name, Files::from([("SKILL.md".into(), text)]));
        }
        "Agent" => {
            let text = format!(
                "---\nname: {name}\ndescription: {quoted}\n---\n\nWrite the agent's instructions here.\n"
            );
            pack.agents = BTreeMap::from([(file, text)]);
        }
        "Command" => {
            let fields = if description.is_empty() {
                String::new()
            } else {
                format!("---\ndescription: {quoted}\n---\n\n")
            };
            let text = format!(
                "{fields}Write the prompt here. $ARGUMENTS stands for the text typed after the command.\n"
            );
            pack.commands = BTreeMap::from([(file, text)]);
        }
        _ => bail!("Choose a skill, an agent or a command"),
    }
    record(root, &pack, &group, state)?;
    Ok(())
}

/// Servers to add, and where they came from.
pub(crate) struct Added {
    pub servers: Vec<add::Draft>,
    pub origin: Option<String>,
}

/// Keep servers in the library. Harness settings and collections never hold
/// their environment, so a server that has one starts from a private config.
pub(crate) fn add_servers(
    root: &Path,
    home: &Path,
    Added { servers, origin }: Added,
    group: &str,
    inv: &Inventory,
    state: &mut crate::State,
) -> Result<PathBuf> {
    ensure!(!servers.is_empty(), "Choose a server to add");
    let store = root.join("bundles");
    let mut pack = Package {
        format: 1,
        local: true,
        origin,
        ..Default::default()
    };
    let mut private = vec![];
    for draft in servers {
        let draft = draft.finish()?;
        let name = &draft.name;
        ensure!(
            !inv.items
                .iter()
                .any(|r| r.kind == "MCP" && &r.name == name && r.path.starts_with(&store)),
            "The library already has an MCP server named {name}"
        );
        ensure!(
            pack.servers
                .insert(name.clone(), draft.definition())
                .is_none(),
            "Two of these servers are named {name}"
        );
        if draft.private() {
            private.push((draft.name, draft.config));
        }
    }
    let dest = record(root, &pack, group, state)?;
    for (name, config) in private {
        let plan = shared::plan(
            state,
            inventory::scan_state(home, state),
            &format!("mcp:{}/.mcp.json#{name}", dest.display()),
            shared::Mode::Project,
            300,
            &Default::default(),
            Some(&(serde_json::to_string_pretty(&config)? + "\n")),
        )?;
        ensure!(plan.blocked.is_empty(), "{}", plan.blocked.join(". "));
        state.sharing = plan.sharing.unwrap_or_default();
    }
    Ok(dest)
}

/// What the library keeps of a resource. A server can start from a path that
/// only this computer has.
fn kept(item: &Resource, state: &crate::State) -> Result<Contents> {
    if item.kind != "MCP" {
        return contents(item, &state.catalog);
    }
    let server = mcp::canonical(item)?;
    mcp::deployable(&server)?;
    Ok(contents::server(&server))
}

/// Give the library its own copy of what harnesses and projects have. The
/// copy takes its place in collections, and the harness keeps its own.
pub(crate) fn copy(
    root: &Path,
    home: &Path,
    ids: &BTreeSet<String>,
    inv: &Inventory,
    state: &mut crate::State,
) -> Result<()> {
    ensure!(!ids.is_empty(), "Choose what to copy");
    let mut moved = Ids::new();
    let mut made = Vec::<(&str, &str, Contents, String)>::new();
    for id in ids {
        let item = inv.items.iter().find(|item| &item.id == id);
        let item = item.context("A selected resource disappeared")?;
        let name = &item.name;
        ensure!(
            KINDS.contains(&item.kind),
            "{} files stay where they are",
            item.kind
        );
        ensure!(
            matches!(&*item.scope, "Home" | "Project") && !state.owned.contains_key(&item.path)
                || item.kind == "MCP" && item.scope != "Source",
            "{name} is in the library already"
        );
        let shared = state.sharing.iter();
        ensure!(
            !shared
                .into_iter()
                .any(|(own, shared)| own == id || shared.members.contains_key(id)),
            "{name} starts from a shared config, which RigRune keeps already"
        );
        let problem = || format!("Can't copy {name}");
        let private = |server| add::whole(name, server, home);
        let (own, private) = match (kept(item, state), &item.server) {
            (Ok(own), _) => (own, None),
            (Err(error), server) => match server.as_ref().and_then(private) {
                Some(draft) => (contents::server(&draft.config), Some(draft)),
                None => return Err(error).with_context(problem),
            },
        };
        let same = |kind: &str, other: &str| kind == item.kind && other == name;
        let copied = made
            .iter()
            .find(|(kind, other, contents, _)| same(kind, other) && *contents == own)
            .map(|(.., id)| id.clone());
        let mut others = inv.items.iter();
        let known = || {
            let found = others.find(|other| {
                other.scope == "Source"
                    && same(other.kind, &other.name)
                    && kept(other, state).is_ok_and(|contents| contents == own)
            });
            found.map(|other| other.id.clone())
        };
        let new = match copied.or_else(known) {
            Some(id) => id,
            None => {
                let dest = match private {
                    // Values that could be secret go in a private file.
                    Some(draft) => {
                        let added = Added {
                            servers: vec![draft],
                            origin: None,
                        };
                        add_servers(root, home, added, "", inv, state)
                    }
                    None => {
                        let mut pack = Package::empty();
                        pack.local = true;
                        pack.add(item.kind, name, &own)?;
                        record(root, &pack, "", state)
                    }
                };
                let dest = dest.with_context(problem)?;
                installed_id(&dest, item.kind, name)
            }
        };
        made.push((item.kind, name, own, new.clone()));
        moved.insert(id.clone(), new);
    }
    for (old, new) in &moved {
        let labels = &mut state.catalog.labels;
        let Some(was) = labels.get_mut(old) else {
            continue;
        };
        let groups = std::mem::take(&mut was.groups);
        let was = was.clone();
        let is = labels.entry(new.clone()).or_default();
        is.groups.extend(groups);
        is.tags.extend(was.tags);
        is.favorite |= was.favorite;
        is.icon = is.icon.take().or(was.icon);
        is.icon_color = is.icon_color.take().or(was.icon_color);
        for recipe in state.catalog.recipes.values_mut() {
            if recipe.omit.contains(old) {
                recipe.omit.insert(new.clone());
            }
        }
    }
    state.rekey(&moved);
    Ok(())
}
