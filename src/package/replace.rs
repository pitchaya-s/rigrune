//! Put another machine's version of a resource in place of the one here.
//! Every file is a journaled write, so History can undo it.
use super::{Files, Package, collect};
use crate::{
    State,
    deploy::{Operation, Plan, difference::Difference, hash},
    inventory::{Inventory, read_text},
    native::instructions::KIND,
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

/// Replace every copy in `ids` with the resource in `pack`. The copies hold
/// the same content, so the differences describe any one of them.
pub fn replace(
    inv: &Inventory,
    state: &State,
    ids: &BTreeSet<String>,
    pack: &Package,
) -> Result<(Plan, Vec<Difference>)> {
    let digest = pack.check()?;
    let mut operations = vec![];
    let mut changes = vec![];
    let mut differences = vec![];
    let mut fingerprints = vec![];
    ensure!(!ids.is_empty(), "Choose a resource to replace");
    for id in ids {
        let item = inv
            .items
            .iter()
            .find(|r| &r.id == id)
            .context("Resource unavailable. Compare again.")?;
        // An empty path stands for the file itself.
        let file = |text: &String| Files::from([(String::new(), text.clone())]);
        let new = match item.kind {
            "Skill" => pack.skills.get(&item.name).cloned(),
            "Agent" => pack.agents.get(&item.name).map(file),
            "Command" => pack.commands.get(&item.name).map(file),
            KIND => pack.instructions.get(&item.name).map(file),
            _ => bail!(
                "{} is an entry in a settings file, which RigRune can't replace",
                item.name
            ),
        }
        .with_context(|| format!("The other version of {} is missing", item.name))?;
        ensure!(
            item.scope != "Managed" && !crate::native::managed(state, &item.path),
            "{} is part of a deployment. Remove the deployment before replacing it",
            item.name
        );
        ensure!(
            item.path.canonicalize()? == item.path,
            "{} is reached through a link",
            item.path.display()
        );
        let old = if item.kind == "Skill" {
            let mut files = Files::new();
            collect(&item.path, "".as_ref(), &mut files, &mut (6 * 1024 * 1024))?;
            files
        } else {
            file(&read_text(&item.path)?)
        };
        let place = |name: &str| -> PathBuf {
            if name.is_empty() {
                item.path.clone()
            } else {
                item.path.join(name)
            }
        };
        let changed: BTreeMap<_, _> = old
            .keys()
            .chain(new.keys())
            .filter(|name| old.get(*name) != new.get(*name))
            .map(|name| (name, (old.get(name), new.get(name))))
            .collect();
        ensure!(
            !changed.is_empty(),
            "{} already matches. Compare again.",
            item.name
        );
        changes.push(format!("Replace {}", item.path.display()));
        differences.clear();
        for (name, (before, after)) in changed {
            let path = place(name);
            if before.is_some() {
                crate::mcp::writable(&path)?;
            }
            let expected = before.map(hash);
            fingerprints.push((path.clone(), expected.clone()));
            operations.push(Operation::Write {
                path,
                expected,
                body: after.cloned(),
                after: None,
            });
            differences.push(Difference::new(
                name.clone(),
                before.cloned(),
                after.cloned(),
            ));
        }
    }
    let plan = Plan {
        review: hash(serde_json::to_vec(&(
            "replace",
            state.version,
            ids,
            digest,
            fingerprints,
        ))?),
        changes,
        operations,
        next: state.assignments.clone(),
        ..Default::default()
    };
    Ok((plan, differences))
}
