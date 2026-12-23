//! Start a new skill, agent or command in the library.
use super::{Files, Package, record};
use crate::inventory::Inventory;
use anyhow::{Result, bail, ensure};
use std::{collections::BTreeMap, path::Path};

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
