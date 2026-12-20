//! Switches that stop a harness reading skills meant for another harness.
//! GitHub Copilot and Grok skip whole folders through their settings.
//! OpenCode and Kilo Code have no such setting, so RigRune keeps a deny rule
//! for each skill it deployed to another harness they would otherwise read.
use crate::{
    Catalog, State,
    deploy::{Assignment, Operation, Owned, Plan, hash},
    hooks::Entry,
    inventory::{Inventory, read_text, skill_folders},
};
use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

const COPILOT: &str = ".copilot/settings.json";
const GROK: &str = ".grok/config.toml";
/// Receipt key for RigRune's deny rules.
const DENY: &str = "rigrune:skills";

/// Harnesses RigRune can switch, with the folders each one stops reading
/// or, for a deny-rule switch, the folders whose RigRune skills it hides.
const SWITCHES: [(&str, &str, &[&str]); 4] = [
    ("GitHub Copilot", COPILOT, &[".claude/skills"]),
    ("Grok", GROK, &[".claude/skills", ".cursor/skills"]),
    ("Kilo Code", ".config/kilo/config.json", &[]),
    ("OpenCode", ".config/opencode/config.json", &[]),
];

#[derive(Serialize)]
pub struct Switch {
    pub harness: &'static str,
    pub on: bool,
    /// The settings file the switch edits, relative to home.
    pub file: &'static str,
    /// Folders the harness stops reading. Empty for a deny-rule switch.
    pub folders: &'static [&'static str],
    /// Skills hidden by name.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub denied: Vec<String>,
}

fn copilot_entry() -> Entry {
    Entry {
        parent: vec![],
        key: "ignoredSkillsLocations".into(),
        value: json!(".claude/skills"),
        append: true,
    }
}

fn deny_entry(name: &str) -> Entry {
    Entry {
        parent: vec!["permission".into(), "skill".into()],
        key: name.into(),
        value: json!("deny"),
        append: false,
    }
}

fn grok_off(home: &Path, tool: &str) -> bool {
    let Ok(text) = read_text(&home.join(GROK)) else {
        return false;
    };
    toml::from_str::<toml::Table>(&text)
        .ok()
        .and_then(|t| t.get("compat")?.get(tool)?.get("skills")?.as_bool())
        == Some(false)
}

fn denied(state: &State, path: &Path) -> Option<Vec<String>> {
    match state.owned.get(path) {
        Some(Owned::Hooks { entries, .. }) => {
            Some(entries.get(DENY)?.iter().map(|e| e.key.clone()).collect())
        }
        _ => None,
    }
}

/// The state of each switch, read from its settings file or receipt.
pub fn switches(home: &Path, state: &State) -> Vec<Switch> {
    SWITCHES
        .iter()
        .map(|&(harness, file, folders)| {
            let (on, denied) = match harness {
                "GitHub Copilot" => (
                    read_text(&home.join(file))
                        .is_ok_and(|text| crate::hooks::contains(&text, &[copilot_entry()])),
                    vec![],
                ),
                "Grok" => (grok_off(home, "claude") && grok_off(home, "cursor"), vec![]),
                _ => match denied(state, &home.join(file)) {
                    Some(names) => (true, names),
                    None => (false, vec![]),
                },
            };
            Switch {
                harness,
                on,
                file,
                folders,
                denied,
            }
        })
        .collect()
}

/// Harness and folder pairs a settings file has turned off.
pub fn ignored(home: &Path) -> Vec<(&'static str, &'static str)> {
    let mut pairs = vec![];
    if read_text(&home.join(COPILOT))
        .is_ok_and(|text| crate::hooks::contains(&text, &[copilot_entry()]))
    {
        pairs.push(("GitHub Copilot", ".claude/skills"));
    }
    for (tool, folder) in [("claude", ".claude/skills"), ("cursor", ".cursor/skills")] {
        if grok_off(home, tool) {
            pairs.push(("Grok", folder));
        }
    }
    pairs
}

/// Keep RigRune's record of a file it also manages in step with an edit.
fn receipt(state: &State, path: &Path, body: Option<&str>) -> Result<Option<Owned>> {
    Ok(match state.owned.get(path) {
        None => None,
        Some(Owned::Hooks { created, entries }) => Some(Owned::Hooks {
            created: *created,
            entries: entries.clone(),
        }),
        Some(Owned::Native {
            baseline,
            entries,
            paused,
            imports,
            original_patch,
            ..
        }) => Some(Owned::Native {
            digest: hash(body.context("RigRune manages this file")?),
            baseline: baseline.clone(),
            entries: entries.clone(),
            paused: paused.clone(),
            imports: imports.clone(),
            original_patch: *original_patch,
        }),
        Some(_) => bail!(
            "RigRune manages {}. Turn off its deployments there first",
            path.display()
        ),
    })
}

fn current(path: &Path) -> Result<Option<String>> {
    match read_text(path) {
        Ok(text) => Ok(Some(text)),
        Err(_) if !path.exists() => Ok(None),
        Err(e) => Err(e),
    }
}

fn write(
    path: PathBuf,
    now: Option<String>,
    body: Option<String>,
    after: Option<Owned>,
) -> Result<Option<Operation>> {
    if now == body {
        return Ok(None);
    }
    if now.is_some() {
        crate::mcp::writable(&path)?;
    }
    Ok(Some(Operation::Write {
        expected: now.as_ref().map(hash),
        path,
        body,
        after,
    }))
}

fn grok_body(text: &str, off: bool) -> Result<String> {
    let mut doc: toml_edit::DocumentMut = text.parse().context("Invalid TOML in Grok config")?;
    for tool in ["claude", "cursor"] {
        if off {
            let compat = doc
                .entry("compat")
                .or_insert(toml_edit::table())
                .as_table_mut()
                .context("Grok compat is not a table")?;
            compat.set_implicit(true);
            compat
                .entry(tool)
                .or_insert(toml_edit::table())
                .as_table_mut()
                .context("Grok compat entry is not a table")?["skills"] = toml_edit::value(false);
        } else if let Some(table) = doc
            .get_mut("compat")
            .and_then(|c| c.get_mut(tool))
            .and_then(|t| t.as_table_mut())
        {
            table.remove("skills");
            if table.is_empty() {
                doc["compat"].as_table_mut().unwrap().remove(tool);
            }
        }
    }
    if doc
        .get("compat")
        .and_then(|c| c.as_table())
        .is_some_and(|t| t.is_empty())
    {
        doc.remove("compat");
    }
    Ok(doc.to_string())
}

/// Folder names of skills RigRune deploys to other harnesses in folders
/// `harness` reads, less the skills `harness` is meant to have.
fn hidden(
    home: &Path,
    catalog: &Catalog,
    inv: &Inventory,
    next: &[Assignment],
    harness: &str,
) -> BTreeSet<String> {
    let name = |path: &Path| path.file_name().map(|n| n.to_string_lossy().to_string());
    let mut hide = BTreeSet::new();
    let mut keep = BTreeSet::new();
    for a in next {
        let project = a.target.project.is_some();
        let base = a.target.project.as_deref().unwrap_or(home);
        if a.target.harness == harness {
            keep.extend(a.claims.keys().filter_map(|p| name(p)));
            let excluded = a.exclusions(catalog);
            keep.extend(
                catalog
                    .members(&a.target.group)
                    .filter(|id| !excluded.contains(*id))
                    .filter_map(|id| inv.items.iter().find(|i| &i.id == id && i.kind == "Skill"))
                    .filter_map(|i| name(&i.path)),
            );
            continue;
        }
        let folders = skill_folders(project)
            .into_iter()
            .filter(|(_, names)| names.contains(&harness))
            .map(|(dir, _)| catalog.resolve_path(base, project, dir))
            .collect::<Vec<_>>();
        for path in a.claims.keys() {
            if path
                .parent()
                .is_some_and(|p| folders.iter().any(|f| f == p))
            {
                hide.extend(name(path));
            }
        }
    }
    &hide - &keep
}

/// The deny-rule edit that matches `next`, if the switch is on and its rules
/// differ. `force` turns the switch on (Some(true)) or off (Some(false)).
#[allow(clippy::too_many_arguments)]
fn deny_rules(
    home: &Path,
    state: &State,
    inv: &Inventory,
    next: &[Assignment],
    harness: &str,
    file: &str,
    force: Option<bool>,
) -> Result<Option<(Operation, Vec<String>)>> {
    let path = home.join(file);
    let had = denied(state, &path);
    let on = force.unwrap_or(had.is_some());
    if !on && had.is_none() {
        return Ok(None);
    }
    ensure!(
        force != Some(true) || had.is_none(),
        "{harness} already hides these skills"
    );
    let now = current(&path)?;
    let (created, mut written) = match state.owned.get(&path) {
        Some(Owned::Hooks { created, entries }) => (*created, entries.clone()),
        None => (now.is_none(), BTreeMap::new()),
        Some(_) => bail!(
            "RigRune manages {}. Turn off its deployments there first",
            path.display()
        ),
    };
    let old = written.remove(DENY).unwrap_or_default();
    let mut text = match &now {
        Some(text) => crate::hooks::remove(text, &old)?,
        None => "{}\n".into(),
    };
    let mut names = vec![];
    if on {
        let doc: Value = jsonc_parser::parse_to_serde_value(&text, &Default::default())
            .ok()
            .flatten()
            .unwrap_or_default();
        let rules = &doc["permission"]["skill"];
        ensure!(
            rules.is_null() || rules.is_object(),
            "{} sets permission.skill for every skill. Remove it to let RigRune add rules",
            path.display()
        );
        // A rule someone wrote by hand wins.
        names = hidden(home, &state.catalog, inv, next, harness)
            .into_iter()
            .filter(|n| rules.get(n).is_none())
            .collect();
        let entries = names.iter().map(|n| deny_entry(n)).collect::<Vec<_>>();
        text = crate::hooks::insert(&text, &entries)?;
        written.insert(DENY.into(), entries);
    }
    let release = written.is_empty();
    let body = (!(release && created && crate::hooks::empty(&text))).then_some(text);
    let after = (!release).then_some(Owned::Hooks {
        created,
        entries: written,
    });
    let unchanged = had.as_ref() == Some(&names) && force.is_none();
    if unchanged {
        return Ok(None);
    }
    let op = match write(path.clone(), now.clone(), body, after.clone())? {
        Some(op) => op,
        // The file already matches. Keep the receipt in step.
        None => match after {
            Some(value) => Operation::Remember(path, value),
            None => Operation::Write {
                expected: now.as_ref().map(hash),
                body: now,
                path,
                after: None,
            },
        },
    };
    let before = had.unwrap_or_default();
    let mut changes = vec![];
    let added = names
        .iter()
        .filter(|n| !before.contains(n))
        .cloned()
        .collect::<Vec<_>>();
    let dropped = before
        .iter()
        .filter(|n| !names.contains(n))
        .cloned()
        .collect::<Vec<_>>();
    if !added.is_empty() {
        changes.push(format!(
            "{harness} hides {} · deployed to other harnesses only",
            added.join(", ")
        ));
    }
    if !dropped.is_empty() {
        changes.push(format!("{harness} reads {} again", dropped.join(", ")));
    }
    Ok(Some((op, changes)))
}

/// Keep each deny-rule switch in step with a deployment plan.
pub fn sync(home: &Path, state: &State, inv: &Inventory, plan: &mut Plan) -> Result<()> {
    let mut extra = vec![];
    for (harness, file, folders) in SWITCHES {
        if !folders.is_empty() {
            continue;
        }
        match deny_rules(home, state, inv, &plan.next, harness, file, None) {
            Ok(Some((op, changes))) => {
                if let Operation::Write { body, .. } = &op {
                    extra.push(body.clone().unwrap_or_default());
                }
                plan.changes.extend(changes);
                plan.operations.push(op);
            }
            Ok(None) => (),
            Err(e) => plan.blocked.push(format!("{harness} skill rules · {e}")),
        }
    }
    if !extra.is_empty() {
        plan.review = hash(serde_json::to_vec(&(&plan.review, extra))?);
    }
    Ok(())
}

/// A reviewed plan that turns a switch on or off.
pub fn plan(home: &Path, state: &State, inv: &Inventory, harness: &str, on: bool) -> Result<Plan> {
    let &(harness, file, folders) = SWITCHES
        .iter()
        .find(|(h, ..)| *h == harness)
        .context("RigRune can't switch this harness. Change its own settings instead")?;
    let path = home.join(file);
    let mut changes = vec![];
    let operation = match harness {
        "GitHub Copilot" | "Grok" => {
            let now = current(&path)?;
            let text = now.clone().unwrap_or_default();
            let body = if harness == "Grok" {
                grok_body(&text, on)?
            } else {
                let text = if now.is_some() { text } else { "{}\n".into() };
                let entry = [copilot_entry()];
                if on {
                    if crate::hooks::contains(&text, &entry) {
                        text
                    } else {
                        crate::hooks::insert(&text, &entry)?
                    }
                } else {
                    crate::hooks::remove(&text, &entry)?
                }
            };
            changes.push(format!(
                "{harness} {} {}",
                if on { "stops reading" } else { "reads again" },
                folders.join(" and ")
            ));
            let keep = now.is_some() || on;
            let after = receipt(state, &path, keep.then_some(body.as_str()))?;
            write(path.clone(), now, keep.then_some(body), after)?
        }
        _ => {
            let found = deny_rules(
                home,
                state,
                inv,
                &state.assignments,
                harness,
                file,
                Some(on),
            )?;
            changes.push(if on {
                format!("{harness} hides skills RigRune deploys only to other harnesses")
            } else {
                format!("{harness} stops hiding skills deployed to other harnesses")
            });
            found.map(|(op, notes)| {
                changes.extend(notes);
                op
            })
        }
    };
    let operation = operation.with_context(|| {
        format!(
            "{harness} is already {}",
            if on { "switched" } else { "back to default" }
        )
    })?;
    if let Operation::Write {
        path,
        body,
        expected,
        ..
    } = &operation
    {
        let verb = match (expected, body) {
            (None, _) => "Create",
            (_, None) => "Remove",
            _ => "Edit",
        };
        changes.push(format!("{verb} {}", path.display()));
    }
    let body = match &operation {
        Operation::Write { body, .. } => body.clone(),
        _ => None,
    };
    Ok(Plan {
        review: hash(serde_json::to_vec(&(
            harness,
            on,
            &changes,
            body,
            state.version,
        ))?),
        changes,
        blocked: vec![],
        next: state.assignments.clone(),
        sharing: None,
        operations: vec![operation],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grok_switch_round_trips() {
        let text = "model = \"x\"\n";
        let off = grok_body(text, true).unwrap();
        assert!(off.contains("[compat.claude]\nskills = false"));
        assert!(off.contains("[compat.cursor]\nskills = false"));
        assert_eq!(grok_body(&off, false).unwrap(), text);
    }
}
