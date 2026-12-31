//! Limit imports with native settings and skill deny rules.
//! All changes use the normal deployment journal.
mod grok;
use crate::{
    Catalog, State,
    deploy::{Assignment, Operation, Owned, Plan, hash},
    hooks::Entry,
    inventory::{Inventory, links, read_settings, skill_folders},
};
use anyhow::{Context, Result, bail, ensure};
use grok::{Edit, GROK_SOURCES, GrokSettings, edit_grok};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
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
    ("Grok", GROK, &[".claude", ".cursor"]),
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
        .filter(|file| denied(state, &state.catalog.at_home(home, file)).is_some())
}

/// The settings file for a harness's skill rules. A file holds servers or
/// rules, so OpenCode's rules go into opencode.json when its servers are in
/// opencode.jsonc. It reads both.
fn rules_file(
    home: &Path,
    state: &State,
    harness: &str,
    file: &'static str,
    operations: &[Operation],
) -> &'static str {
    const OTHER: &str = ".config/opencode/opencode.json";
    if harness != "OpenCode" {
        return file;
    }
    let at = |file| state.catalog.at_home(home, file);
    if denied(state, &at(OTHER)).is_some() {
        return OTHER;
    }
    let taken = |path: PathBuf| {
        state.owned.contains_key(&path) || operations.iter().any(|op| op.destination() == &path)
    };
    let free = denied(state, &at(file)).is_some() || !taken(at(file));
    if free || taken(at(OTHER)) {
        file
    } else {
        OTHER
    }
}

#[derive(Serialize)]
pub struct Switch {
    pub harness: &'static str,
    /// On unless the user turned it off.
    pub on: bool,
    /// A deployment is needed to finish applying isolation.
    pub waiting: bool,
    /// The relevant settings are present on disk.
    pub applied: bool,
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

fn denied(state: &State, path: &Path) -> Option<Vec<String>> {
    match state.owned.get(path) {
        Some(Owned::Hooks { entries, .. }) => {
            Some(entries.get(DENY)?.iter().map(|e| e.key.clone()).collect())
        }
        _ => None,
    }
}

/// The harness is set up on this machine, so its settings folder exists.
fn installed(home: &Path, state: &State, file: &str) -> bool {
    state
        .catalog
        .at_home(home, file)
        .parent()
        .is_some_and(Path::is_dir)
}

/// Deployments that require this harness to restrict imports.
fn leaks(home: &Path, state: &State, inv: &Inventory, next: &[Assignment], harness: &str) -> bool {
    if harness == "Grok" {
        return grok_needed(next);
    }
    !hidden(home, state, inv, next, harness).is_empty()
}

fn grok_needed(next: &[Assignment]) -> bool {
    next.iter().any(|a| {
        matches!(a.target.harness.as_str(), "Claude Code" | "Cursor") && !a.claims.is_empty()
    })
}

/// A Grok target in the same batch needs its own copies before settings reach disk.
pub fn isolating_grok(state: &State, next: &[Assignment]) -> bool {
    !state.skill_sharing_off.contains("Grok") && grok_needed(next)
}

/// Each switch: on unless turned off, and whether its settings are written.
pub fn switches(home: &Path, state: &State, inv: &Inventory) -> Vec<Switch> {
    SWITCHES
        .iter()
        .map(|&(harness, file, folders)| {
            let file = rules_file(home, state, harness, file, &[]);
            let (applied, denied) = match harness {
                "GitHub Copilot" => (inv.imports.ignores(harness, ".claude/skills"), vec![]),
                "Grok" => (inv.imports.grok.applied(), vec![]),
                _ => {
                    // A receipt records what we wrote. The user may have changed
                    // the file or overridden a rule since the last deployment.
                    let rules = inv.skill_rules.iter().find(|(h, _)| *h == harness);
                    let blocked =
                        |name: &String| rules.is_some_and(|(_, rules)| denies(rules, name));
                    let names = denied(state, &state.catalog.at_home(home, file))
                        .or_else(|| {
                            denied(
                                state,
                                &state.catalog.at_home(home, legacy(home, state, harness)?),
                            )
                        })
                        .unwrap_or_default()
                        .into_iter()
                        .filter(blocked)
                        .collect::<Vec<_>>();
                    let required = hidden(home, state, inv, &state.assignments, harness);
                    let applied =
                        (!required.is_empty() || !names.is_empty()) && required.iter().all(blocked);
                    (applied, names)
                }
            };
            let on = !state.skill_sharing_off.contains(harness) || (applied && harness != "Grok");
            Switch {
                harness,
                on,
                applied,
                waiting: on
                    && !applied
                    && installed(home, state, file)
                    && leaks(home, state, inv, &state.assignments, harness),
                file,
                folders,
                denied,
            }
        })
        .collect()
}

/// Applied settings shared by discovery, assignment readers and deployment.
#[derive(Default, Clone)]
pub struct Imports {
    grok: GrokSettings,
    ignored: Vec<(&'static str, &'static str)>,
}

impl Imports {
    pub fn load(home: &Path, catalog: &Catalog) -> Self {
        let grok = GrokSettings::load(&catalog.at_home(home, GROK));
        let mut ignored = vec![];
        if copilot_off(home, catalog) {
            ignored.push(("GitHub Copilot", ".claude/skills"));
        }
        for (_, owner, folder) in GROK_SOURCES {
            if grok.skips(owner, "Skill") {
                ignored.push(("Grok", folder));
            }
        }
        Self { grok, ignored }
    }

    pub fn ignores(&self, harness: &str, path: &str) -> bool {
        self.ignored.iter().any(|&(h, p)| h == harness && p == path)
    }

    pub fn skips(&self, harness: &str, owner: &str, kind: &str) -> bool {
        harness == "Grok" && self.grok.skips(owner, kind)
    }

    pub fn filter(&self, owner: &str, kind: &str, project: bool, names: &mut Vec<&'static str>) {
        // Grok reads .mcp.json as a standalone project source. The Claude
        // mcps setting only governs the user-level .claude.json.
        if !(project && owner == "Claude Code" && kind == "MCP") {
            names.retain(|h| !self.skips(h, owner, kind));
        }
    }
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
    crate::jsonc::value(text).ok().flatten().unwrap_or_default()
}

/// The skill rules each harness's global settings set, whether RigRune or
/// someone else wrote them, in the order the harness loads them.
pub fn skill_rules(home: &Path, catalog: &Catalog) -> Vec<(&'static str, Rules)> {
    RULE_FILES
        .iter()
        .filter_map(|&(harness, files)| {
            let rules = files
                .iter()
                .filter_map(|file| read_settings(&catalog.at_home(home, file)).ok())
                .flat_map(|text| document_rules(&parse(&text)))
                .collect::<Rules>();
            (!rules.is_empty()).then_some((harness, rules))
        })
        .collect()
}

/// Project settings take precedence over the user configuration for that location.
pub fn project_rules(base: &Path) -> Vec<(&'static str, Rules)> {
    [
        (
            "OpenCode",
            [
                "opencode.json",
                "opencode.jsonc",
                ".opencode/opencode.json",
                ".opencode/opencode.jsonc",
            ],
        ),
        (
            "Kilo Code",
            [
                "kilo.json",
                "kilo.jsonc",
                ".kilo/kilo.json",
                ".kilo/kilo.jsonc",
            ],
        ),
    ]
    .into_iter()
    .filter_map(|(h, files)| {
        let rules = files
            .iter()
            .filter_map(|file| read_settings(&base.join(file)).ok())
            .flat_map(|text| document_rules(&parse(&text)))
            .collect::<Rules>();
        (!rules.is_empty()).then_some((h, rules))
    })
    .collect()
}

pub fn decision(rules: &Rules, name: &str) -> Option<bool> {
    rules
        .iter()
        .rfind(|(pattern, _)| glob(pattern.as_bytes(), name.as_bytes()))
        .map(|(_, action)| action == "deny")
}

pub fn denies(rules: &Rules, name: &str) -> bool {
    decision(rules, name) == Some(true)
}

/// Exact skill names someone set a rule for outside `skip`.
fn hand_written(home: &Path, catalog: &Catalog, harness: &str, skip: &[&str]) -> BTreeSet<String> {
    RULE_FILES
        .iter()
        .filter(|(h, _)| *h == harness)
        .flat_map(|(_, files)| files.iter())
        .filter(|file| !skip.contains(file))
        .filter_map(|file| read_settings(&catalog.at_home(home, file)).ok())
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
            values,
            digest,
        }) => Some(Owned::Native {
            // If the file had other changes already, keep the old digest so
            // the next MCP change starts from the file as it is now.
            digest: if hash(read_settings(path)?) == *digest {
                hash(body.context("RigRune manages this file")?)
            } else {
                digest.clone()
            },
            values: values.clone(),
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
    match read_settings(path) {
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
        crate::mcp::writable(&crate::inventory::links::resolve(&path)?)?;
    }
    Ok(Some(Operation::Write {
        expected: now.as_ref().map(hash),
        path,
        body,
        after,
    }))
}

/// Permission names of skills RigRune deploys to other harnesses in folders
/// `harness` reads, less the skills `harness` is meant to have or had already.
fn hidden(
    home: &Path,
    state: &State,
    inv: &Inventory,
    next: &[Assignment],
    harness: &str,
) -> BTreeSet<String> {
    let catalog = &state.catalog;
    let read = |base: &Path, project: bool| {
        skill_folders(project)
            .into_iter()
            .filter(|(dir, names)| names.contains(&harness) && (project || inv.finds(dir, harness)))
            .map(|(dir, _)| links::folder(catalog, &catalog.resolve_path(base, project, dir)))
            .collect::<Vec<_>>()
    };
    let claim_name = |(path, ids): (&PathBuf, &BTreeSet<String>)| {
        ids.iter()
            .find_map(|id| inv.declared_names.get(id))
            .cloned()
            .or_else(|| path.file_name().map(|n| n.to_string_lossy().to_string()))
    };
    let mut hide = BTreeSet::new();
    let mut keep = BTreeSet::new();
    for a in next {
        let project = a.target.project.is_some();
        let base = a.target.project.as_deref().unwrap_or(home);
        if a.target.harness == harness {
            keep.extend(a.claims.iter().filter_map(claim_name));
            let excluded = a.exclusions(catalog);
            keep.extend(
                catalog
                    .members(&a.target.group)
                    .filter(|id| !excluded.contains(*id))
                    .filter_map(|id| inv.find(id).filter(|i| i.kind == "Skill"))
                    .map(|i| inv.declared_names.get(&i.id).unwrap_or(&i.name).clone()),
            );
            continue;
        }
        let folders = read(base, project);
        for (path, ids) in &a.claims {
            if path
                .parent()
                .is_some_and(|p| folders.iter().any(|f| f == p))
            {
                hide.extend(claim_name((path, ids)));
            }
        }
    }
    let mut hide = &hide - &keep;
    if hide.is_empty() {
        return hide;
    }
    // People keep skills in the harness's own folder and in shared ones. A
    // rule goes by name, so it would take those away too.
    let mut folders = read(home, false).into_iter().collect::<HashSet<_>>();
    folders.extend(catalog.projects.iter().flat_map(|base| read(base, true)));
    // What a deployment put there or took over is no one's own.
    let own = |path: &PathBuf| {
        path.parent().is_some_and(|p| folders.contains(p))
            && !state.owned.contains_key(path)
            && !next.iter().any(|a| a.claims.contains_key(path))
    };
    for item in inv.items.iter().filter(|i| i.kind == "Skill") {
        if std::iter::once(&item.path).chain(&item.links).any(own) {
            hide.remove(inv.declared_names.get(&item.id).unwrap_or(&item.name));
        }
    }
    hide
}

/// How many skills these are, and the word for them.
fn count(names: &[String]) -> (String, &'static str) {
    match names.len() {
        1 => ("1 skill".into(), "it"),
        n => (format!("{n} skills"), "them"),
    }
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
    let path = state.catalog.at_home(home, file);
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
        let doc: Value = crate::jsonc::value(&text)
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
        let elsewhere = hand_written(home, &state.catalog, harness, &skip);
        names = hidden(home, state, inv, next, harness)
            .into_iter()
            // A literal name must never turn into a wildcard deny rule.
            .filter(|n| !n.contains(['*', '?']))
            .filter(|n| rules.get(n).is_none() && !elsewhere.contains(n))
            .collect();
        let entries = names.iter().map(|n| deny_entry(n)).collect::<Vec<_>>();
        if !entries.is_empty() {
            text = crate::hooks::insert(&text, &entries)?;
            written.insert(DENY.into(), entries);
        }
    }
    let release = written.is_empty();
    let body = (!(release && created && crate::hooks::empty(&text))).then_some(text);
    let after = (!release).then_some(Owned::Hooks {
        created,
        entries: written,
    });
    let unchanged = had.as_ref() == Some(&names) && !names.is_empty() && force.is_none();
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
    // The review shows the names after the colon in less space.
    let (skills, they) = count(&added);
    if !added.is_empty() {
        changes.push(format!(
            "Hide · {skills} from {harness}, because only other harnesses get {they}: {}",
            added.join(", ")
        ));
    }
    if !dropped.is_empty() {
        changes.push(format!(
            "Show · {} in {harness} again: {}",
            count(&dropped).0,
            dropped.join(", ")
        ));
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
/// read resources meant for other harnesses.
pub fn sync(home: &Path, state: &State, inv: &Inventory, plan: &mut Plan) -> Result<()> {
    let mut extra = vec![];
    for (harness, file, folders) in SWITCHES {
        let file = rules_file(home, state, harness, file, &plan.operations);
        // A first Grok deployment may create its settings directory in this batch.
        let deploying_grok =
            harness == "Grok" && plan.next.iter().any(|a| a.target.harness == "Grok");
        let start = !state.skill_sharing_off.contains(harness)
            && (installed(home, state, file) || deploying_grok)
            && leaks(home, state, inv, &plan.next, harness);
        // A single transaction must write config.toml only once. An MCP
        // adoption may only record ownership until isolation needs a write.
        if harness == "Grok"
            && start
            && !inv.imports.grok.applied()
            && let Some(op) = plan
                .operations
                .iter_mut()
                .find(|op| matches!(op, Operation::Remember(path, _) if path == &state.catalog.at_home(home, GROK)))
            && let Operation::Remember(path, receipt) = op
        {
            let text = read_settings(path)?;
            *op = Operation::Write {
                expected: Some(hash(&text)),
                body: Some(text),
                path: path.clone(),
                after: Some(receipt.clone()),
            };
        }
        if harness == "Grok"
            && start
            && let Some(Operation::Write {
                path, body, after, ..
            }) = plan
                .operations
                .iter_mut()
                .find(|op| matches!(op, Operation::Write {path, ..} if path == &state.catalog.at_home(home, GROK)))
        {
            match edit_grok(path, body.as_deref().unwrap_or_default(), after, Edit::Stop) {
                Ok(updated) if body.as_ref() == Some(&updated) => (),
                Ok(updated) => {
                    extra.push(updated.clone());
                    *body = Some(updated);
                }
                Err(e) => plan
                    .blocked
                    .push(format!("Grok deployment isolation · {e}")),
            }
            continue;
        }
        let applied = match harness {
            "Grok" => inv.imports.grok.applied(),
            "GitHub Copilot" => inv.imports.ignores(harness, ".claude/skills"),
            _ => false,
        };
        let found = if folders.is_empty() {
            let force = (start
                && denied(state, &state.catalog.at_home(home, file)).is_none()
                && !hidden(home, state, inv, &plan.next, harness).is_empty())
            .then_some(true);
            deny_ops(home, state, inv, &plan.next, harness, file, force)
        } else if start && !applied {
            if harness == "GitHub Copilot" {
                let made = !state.catalog.at_home(home, file).exists();
                plan.restricted.insert(harness.into(), Some(made));
            }
            folder_ops(home, state, harness, file, folders, Edit::Stop)
                .map(|(ops, changes)| ops.into_iter().map(|op| (op, changes.clone())).collect())
        } else {
            Ok(vec![])
        };
        match found {
            Ok(found) => {
                for (op, changes) in found {
                    if let Operation::Write {
                        body,
                        path,
                        expected,
                        ..
                    } = &op
                    {
                        if harness == "Grok" {
                            let action = if expected.is_some() { "Edit" } else { "Create" };
                            plan.changes.push(format!("{action} · {}", path.display()));
                        }
                        extra.push(body.clone().unwrap_or_default());
                    }
                    plan.changes.extend(changes);
                    plan.operations.push(op);
                }
            }
            Err(e) => plan
                .blocked
                .push(format!("{harness} deployment isolation · {e}")),
        }
    }
    if plan.next.is_empty() && !state.assignments.is_empty() {
        release(home, state, inv, plan, &mut extra);
    }
    if !extra.is_empty() {
        plan.review = hash(serde_json::to_vec(&(&plan.review, extra))?);
    }
    Ok(())
}

/// Let harnesses read each other's folders again once nothing is deployed.
/// Only takes out what RigRune wrote, and never stops a removal.
fn release(home: &Path, state: &State, inv: &Inventory, plan: &mut Plan, extra: &mut Vec<String>) {
    for (harness, file, folders) in SWITCHES {
        let path = state.catalog.at_home(home, file);
        let ours = match harness {
            "Grok" => !inv.imports.grok.empty(),
            _ => state.replaced.restricted.contains_key(harness),
        };
        if !ours {
            continue;
        }
        // Taking the last servers out of the same file writes it already.
        let written = plan
            .operations
            .iter_mut()
            .find(|op| op.destination() == &path)
            .map(|op| match op {
                Operation::Rebase(_, op) => op.as_mut(),
                op => op,
            });
        let result = match written {
            Some(op) => release_grok(&path, op),
            None => {
                folder_ops(home, state, harness, file, folders, Edit::Release).map(|(ops, _)| {
                    let body = ops.first().map(|op| match op {
                        Operation::Write { body, .. } => body.clone().unwrap_or_default(),
                        _ => String::new(),
                    });
                    plan.operations.extend(ops);
                    body
                })
            }
        };
        let folders = folders.join(" and ");
        match result {
            Ok(Some(body)) => {
                extra.push(body);
                plan.changes
                    .push(format!("{harness} reads {folders} again"));
                plan.restricted.insert(harness.into(), None);
            }
            Ok(None) => _ = plan.restricted.insert(harness.into(), None),
            Err(e) => plan.changes.push(format!(
                "Left in place · {harness} still skips {folders}. {e}"
            )),
        }
    }
}

/// Take RigRune's lines out of a write that is planned already. Returns the
/// new text if that changes it.
fn release_grok(path: &Path, op: &mut Operation) -> Result<Option<String>> {
    let (text, mut after) = match op {
        Operation::Write {
            body: Some(text),
            after,
            ..
        } => (text.clone(), after.clone()),
        // The servers are gone already.
        Operation::Forget(_) => (read_settings(path)?, None),
        _ => return Ok(None),
    };
    let next = edit_grok(path, &text, &mut after, Edit::Release)?;
    if next == text {
        return Ok(None);
    }
    let expected = match op {
        Operation::Write { expected, .. } => expected.clone(),
        _ => Some(hash(&text)),
    };
    *op = Operation::Write {
        path: path.into(),
        expected,
        body: (after.is_some() || !next.is_empty()).then(|| next.clone()),
        after,
    };
    Ok(Some(next))
}

fn copilot_off(home: &Path, catalog: &Catalog) -> bool {
    read_settings(&catalog.at_home(home, COPILOT))
        .is_ok_and(|text| crate::hooks::contains(&text, &[copilot_entry()]))
}

/// The settings edit that makes GitHub Copilot or Grok skip, or read again,
/// resources from other harnesses.
fn folder_ops(
    home: &Path,
    state: &State,
    harness: &str,
    file: &str,
    folders: &[&str],
    edit: Edit,
) -> Result<(Vec<Operation>, Vec<String>)> {
    let on = edit == Edit::Stop;
    let path = state.catalog.at_home(home, file);
    let now = current(&path)?;
    let text = now.clone().unwrap_or_default();
    let mut after = state.owned.get(&path).cloned();
    let body = if harness == "Grok" {
        edit_grok(&path, &text, &mut after, edit)?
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
    let changes = if harness == "Grok" {
        vec![]
    } else {
        let folders = folders.join(" and ");
        vec![if on {
            format!("{harness} stops reading {folders}")
        } else {
            format!("{harness} reads {folders} again")
        }]
    };
    // A file that only held RigRune's lines goes away with them.
    let made = state.replaced.restricted.get(harness) == Some(&true);
    let empty = match harness {
        "Grok" => after.is_none() && body.is_empty(),
        _ => made && crate::hooks::empty(&body),
    };
    let keep = on || now.is_some() && !(edit != Edit::Allow && empty);
    if harness != "Grok" {
        after = receipt(state, &path, keep.then_some(body.as_str()))?;
    }
    Ok((
        write(path, now, keep.then_some(body), after)?
            .into_iter()
            .collect(),
        changes,
    ))
}

/// A reviewed plan that turns a switch on or off.
pub fn plan(home: &Path, state: &State, inv: &Inventory, harness: &str, on: bool) -> Result<Plan> {
    let &(harness, file, folders) = SWITCHES
        .iter()
        .find(|(h, ..)| *h == harness)
        .context("RigRune can't switch this harness. Change its own settings instead")?;
    let file = rules_file(home, state, harness, file, &[]);
    let mut changes = vec![];
    let mut restricted = BTreeMap::new();
    // An explicit Grok switch change applies even before the first deployment.
    let needed = !on
        || harness == "Grok"
        || (installed(home, state, file) && leaks(home, state, inv, &state.assignments, harness));
    let operations: Vec<Operation> = match harness {
        _ if !needed => vec![],
        "Grok" if !on && inv.imports.grok.empty() => vec![],
        "Grok" if on && inv.imports.grok.applied() => vec![],
        "GitHub Copilot" if on == copilot_off(home, &state.catalog) => vec![],
        "GitHub Copilot" | "Grok" => {
            let edit = if on { Edit::Stop } else { Edit::Allow };
            let (ops, notes) = folder_ops(home, state, harness, file, folders, edit)?;
            if harness == "GitHub Copilot" {
                let made = !state.catalog.at_home(home, file).exists();
                restricted.insert(harness.into(), on.then_some(made));
            }
            changes.extend(notes);
            ops
        }
        _ if on
            && (denied(state, &state.catalog.at_home(home, file)).is_some()
                || hidden(home, state, inv, &state.assignments, harness).is_empty()) =>
        {
            vec![]
        }
        _ if !on
            && denied(state, &state.catalog.at_home(home, file)).is_none()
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
        next: state.assignments.clone(),
        operations,
        restricted,
        ..Default::default()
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
}
