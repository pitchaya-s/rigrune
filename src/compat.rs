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
    ("OpenCode", ".config/opencode/opencode.jsonc", &[]),
];

/// Files earlier versions wrote deny rules to. OpenCode 2 reads only
/// opencode.json and opencode.jsonc, so rules move out of config.json.
const LEGACY: [(&str, &str); 1] = [("OpenCode", ".config/opencode/config.json")];

fn legacy(home: &Path, state: &State, harness: &str) -> Option<&'static str> {
    LEGACY
        .iter()
        .find(|(h, _)| *h == harness)
        .map(|(_, file)| *file)
        .filter(|file| denied(state, &home.join(file)).is_some())
}

#[derive(Serialize)]
pub struct Switch {
    pub harness: &'static str,
    /// On unless the user turned it off.
    pub on: bool,
    /// On, but the harness still reads skills meant for others until the
    /// next deployment.
    pub waiting: bool,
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

/// The harness is set up on this machine, so its settings folder exists.
fn installed(home: &Path, file: &str) -> bool {
    home.join(file).parent().is_some_and(Path::is_dir)
}

/// Skills deployed to other harnesses that this harness would read.
fn leaks(home: &Path, state: &State, inv: &Inventory, next: &[Assignment], harness: &str) -> bool {
    !hidden(home, &state.catalog, inv, next, harness).is_empty()
}

/// Each switch: on unless turned off, and whether its settings are written.
pub fn switches(home: &Path, state: &State, inv: &Inventory) -> Vec<Switch> {
    SWITCHES
        .iter()
        .map(|&(harness, file, folders)| {
            let (applied, denied) = match harness {
                "GitHub Copilot" => (
                    read_text(&home.join(file))
                        .is_ok_and(|text| crate::hooks::contains(&text, &[copilot_entry()])),
                    vec![],
                ),
                "Grok" => (grok_off(home, "claude") && grok_off(home, "cursor"), vec![]),
                _ => match denied(state, &home.join(file))
                    .or_else(|| denied(state, &home.join(legacy(home, state, harness)?)))
                {
                    Some(names) => (true, names),
                    None => (false, vec![]),
                },
            };
            let on = applied || !state.skill_sharing_off.contains(harness);
            Switch {
                harness,
                on,
                waiting: on
                    && !applied
                    && installed(home, file)
                    && leaks(home, state, inv, &state.assignments, harness),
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

/// Global settings files each deny-rule harness merges, in load order.
const RULE_FILES: [(&str, &[&str]); 2] = [
    (
        "Kilo Code",
        &[
            ".config/kilo/config.json",
            ".config/kilo/kilo.json",
            ".config/kilo/kilo.jsonc",
            ".config/kilo/opencode.json",
            ".config/kilo/opencode.jsonc",
        ],
    ),
    (
        "OpenCode",
        &[
            ".config/opencode/config.json",
            ".config/opencode/opencode.json",
            ".config/opencode/opencode.jsonc",
        ],
    ),
];

/// Skill rules as (pattern, action) pairs. The last match wins.
pub type Rules = Vec<(String, String)>;

/// Skill rules in one settings document: OpenCode 1's `permission.skill`
/// map, with exact names after patterns, then OpenCode 2's `permissions`.
fn document_rules(doc: &Value) -> Rules {
    let mut rules = vec![];
    match &doc["permission"]["skill"] {
        Value::String(action) => rules.push(("*".to_owned(), action.clone())),
        Value::Object(map) => {
            let mut entries = map
                .iter()
                .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
                .collect::<Vec<_>>();
            let exact = |p: &str| !p.contains(['*', '?']);
            entries.sort_by_key(|(p, _)| (exact(p), p.len()));
            rules.extend(entries);
        }
        _ => {}
    }
    for rule in doc["permissions"].as_array().into_iter().flatten() {
        if rule["action"] == "skill"
            && let (Some(resource), Some(effect)) =
                (rule["resource"].as_str(), rule["effect"].as_str())
        {
            rules.push((resource.to_owned(), effect.to_owned()));
        }
    }
    rules
}

fn parse(text: &str) -> Value {
    jsonc_parser::parse_to_serde_value(text, &Default::default())
        .ok()
        .flatten()
        .unwrap_or_default()
}

/// The skill rules each harness's global settings set, whether RigRune or
/// someone else wrote them, in the order the harness loads them.
pub fn skill_rules(home: &Path) -> Vec<(&'static str, Rules)> {
    RULE_FILES
        .iter()
        .filter_map(|&(harness, files)| {
            let rules = files
                .iter()
                .filter_map(|file| read_text(&home.join(file)).ok())
                .flat_map(|text| document_rules(&parse(&text)))
                .collect::<Rules>();
            (!rules.is_empty()).then_some((harness, rules))
        })
        .collect()
}

/// Whether `rules` hide the skill `name`.
pub fn denies(rules: &Rules, name: &str) -> bool {
    rules
        .iter()
        .rfind(|(pattern, _)| glob(pattern.as_bytes(), name.as_bytes()))
        .is_some_and(|(_, action)| action == "deny")
}

/// Exact skill names someone set a rule for outside `skip`.
fn hand_written(home: &Path, harness: &str, skip: &[&str]) -> BTreeSet<String> {
    RULE_FILES
        .iter()
        .filter(|(h, _)| *h == harness)
        .flat_map(|(_, files)| files.iter())
        .filter(|file| !skip.contains(file))
        .filter_map(|file| read_text(&home.join(file)).ok())
        .flat_map(|text| document_rules(&parse(&text)))
        .map(|(pattern, _)| pattern)
        .collect()
}

fn glob(pattern: &[u8], name: &[u8]) -> bool {
    match (pattern.first(), name.first()) {
        (None, None) => true,
        (Some(b'*'), _) => {
            glob(&pattern[1..], name) || (!name.is_empty() && glob(pattern, &name[1..]))
        }
        (Some(b'?'), Some(_)) => glob(&pattern[1..], &name[1..]),
        (Some(p), Some(n)) if p == n => glob(&pattern[1..], &name[1..]),
        _ => false,
    }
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
    file: &'static str,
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
        let mut skip = vec![file];
        skip.extend(
            LEGACY
                .iter()
                .filter(|(h, _)| *h == harness)
                .map(|(_, f)| *f),
        );
        let elsewhere = hand_written(home, harness, &skip);
        names = hidden(home, &state.catalog, inv, next, harness)
            .into_iter()
            .filter(|n| rules.get(n).is_none() && !elsewhere.contains(n))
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

/// The deny-rule edits for a switch, moving rules out of a legacy file first.
#[allow(clippy::too_many_arguments)]
fn deny_ops(
    home: &Path,
    state: &State,
    inv: &Inventory,
    next: &[Assignment],
    harness: &str,
    file: &'static str,
    force: Option<bool>,
) -> Result<Vec<(Operation, Vec<String>)>> {
    let Some(old) = legacy(home, state, harness) else {
        return Ok(deny_rules(home, state, inv, next, harness, file, force)?
            .into_iter()
            .collect());
    };
    let mut ops = vec![];
    if let Some((op, _)) = deny_rules(home, state, inv, next, harness, old, Some(false))? {
        ops.push((
            op,
            vec![format!(
                "Move {harness} skill rules from {old} to {file}, which every {harness} version reads"
            )],
        ));
    }
    if force != Some(false)
        && let Some(found) = deny_rules(home, state, inv, next, harness, file, Some(true))?
    {
        ops.push(found);
    }
    Ok(ops)
}

/// Keep each switch in step with a deployment plan. A switch the user
/// hasn't turned off is applied once the deployment would let its harness
/// read skills meant for other harnesses.
pub fn sync(home: &Path, state: &State, inv: &Inventory, plan: &mut Plan) -> Result<()> {
    let mut extra = vec![];
    for (harness, file, folders) in SWITCHES {
        let start = !state.skill_sharing_off.contains(harness)
            && installed(home, file)
            && leaks(home, state, inv, &plan.next, harness);
        let found = if folders.is_empty() {
            let force = (start && denied(state, &home.join(file)).is_none()).then_some(true);
            deny_ops(home, state, inv, &plan.next, harness, file, force)
        } else if start && !folders_off(home, harness) {
            folder_ops(home, state, harness, file, folders, true)
                .map(|(ops, changes)| ops.into_iter().map(|op| (op, changes.clone())).collect())
        } else {
            Ok(vec![])
        };
        match found {
            Ok(found) => {
                for (op, changes) in found {
                    if let Operation::Write { body, .. } = &op {
                        extra.push(body.clone().unwrap_or_default());
                    }
                    plan.changes.extend(changes);
                    plan.operations.push(op);
                }
            }
            Err(e) => plan.blocked.push(format!("{harness} skill rules · {e}")),
        }
    }
    if !extra.is_empty() {
        plan.review = hash(serde_json::to_vec(&(&plan.review, extra))?);
    }
    Ok(())
}

/// GitHub Copilot and Grok have turned off the folders RigRune deploys to.
fn folders_off(home: &Path, harness: &str) -> bool {
    match harness {
        "GitHub Copilot" => read_text(&home.join(COPILOT))
            .is_ok_and(|text| crate::hooks::contains(&text, &[copilot_entry()])),
        _ => grok_off(home, "claude") && grok_off(home, "cursor"),
    }
}

/// The settings edit that makes GitHub Copilot or Grok skip, or read again,
/// the folders other harnesses get skills in.
fn folder_ops(
    home: &Path,
    state: &State,
    harness: &str,
    file: &str,
    folders: &[&str],
    on: bool,
) -> Result<(Vec<Operation>, Vec<String>)> {
    let path = home.join(file);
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
    let change = format!(
        "{harness} {} {}",
        if on { "stops reading" } else { "reads again" },
        folders.join(" and ")
    );
    let keep = now.is_some() || on;
    let after = receipt(state, &path, keep.then_some(body.as_str()))?;
    Ok((
        write(path, now, keep.then_some(body), after)?
            .into_iter()
            .collect(),
        vec![change],
    ))
}

/// A reviewed plan that turns a switch on or off.
pub fn plan(home: &Path, state: &State, inv: &Inventory, harness: &str, on: bool) -> Result<Plan> {
    let &(harness, file, folders) = SWITCHES
        .iter()
        .find(|(h, ..)| *h == harness)
        .context("RigRune can't switch this harness. Change its own settings instead")?;
    let mut changes = vec![];
    // Turning a switch on writes settings only once a deployment would let
    // the harness read skills meant for others. Until then it stays a choice.
    let needed =
        !on || (installed(home, file) && leaks(home, state, inv, &state.assignments, harness));
    let operations: Vec<Operation> = match harness {
        _ if !needed => vec![],
        "GitHub Copilot" | "Grok" if on == folders_off(home, harness) => vec![],
        "GitHub Copilot" | "Grok" => {
            let (ops, notes) = folder_ops(home, state, harness, file, folders, on)?;
            changes.extend(notes);
            ops
        }
        _ if !on
            && denied(state, &home.join(file)).is_none()
            && legacy(home, state, harness).is_none() =>
        {
            vec![]
        }
        _ => {
            let found = deny_ops(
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
            found
                .into_iter()
                .map(|(op, notes)| {
                    changes.extend(notes);
                    op
                })
                .collect()
        }
    };
    let mut bodies = vec![];
    for operation in &operations {
        if let Operation::Write {
            path,
            body,
            expected,
            ..
        } = operation
        {
            let verb = match (expected, body) {
                (None, _) => "Create",
                (_, None) => "Remove",
                _ => "Edit",
            };
            changes.push(format!("{verb} {}", path.display()));
            bodies.push(body.clone());
        }
    }
    Ok(Plan {
        review: hash(serde_json::to_vec(&(
            harness,
            on,
            &changes,
            bodies,
            state.version,
        ))?),
        changes,
        blocked: vec![],
        next: state.assignments.clone(),
        sharing: None,
        operations,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skill_rules_follow_names_then_patterns() {
        // OpenCode 1 map: exact names beat patterns, longer patterns beat "*".
        let rules = document_rules(&json!({"permission": {"skill": {
            "alpha": "deny", "draft-keep": "allow", "draft-*": "deny", "*": "allow"
        }}}));
        assert!(denies(&rules, "alpha"));
        assert!(denies(&rules, "draft-one"));
        assert!(!denies(&rules, "draft-keep"));
        assert!(!denies(&rules, "beta"));
        assert!(denies(
            &document_rules(&json!({"permission": {"skill": "deny"}})),
            "beta"
        ));
        // OpenCode 2 list: the last matching rule wins.
        let rules = document_rules(&json!({"permissions": [
            {"action": "skill", "resource": "*", "effect": "deny"},
            {"action": "skill", "resource": "keep", "effect": "allow"},
            {"action": "shell", "resource": "*", "effect": "deny"}
        ]}));
        assert!(denies(&rules, "other"));
        assert!(!denies(&rules, "keep"));
    }

    #[test]
    fn grok_switch_round_trips() {
        let text = "model = \"x\"\n";
        let off = grok_body(text, true).unwrap();
        assert!(off.contains("[compat.claude]\nskills = false"));
        assert!(off.contains("[compat.cursor]\nskills = false"));
        assert_eq!(grok_body(&off, false).unwrap(), text);
    }
}
