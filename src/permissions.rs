//! Commands a harness may not run, or has to ask about first. Each harness
//! keeps these rules in files of its own, and those files are the only record:
//! RigRune reads them, plans an edit, and checks that the harness would decide
//! as asked before anything is written.
mod gemini;
mod kiro;
mod lists;
mod opencode;
mod starlark;

use crate::{
    Catalog, State,
    deploy::{Operation, Plan, hash},
    inventory::{links, read_settings},
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    Ask,
    Block,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "operation", rename_all = "lowercase")]
pub enum Request {
    List {
        /// Say what each harness decides about these too.
        #[serde(default)]
        commands: Vec<String>,
    },
    Set {
        changes: Vec<Change>,
        #[serde(default)]
        review: Option<String>,
    },
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Change {
    pub command: String,
    pub harness: String,
    /// None removes the rule.
    pub decision: Option<Decision>,
}

/// From loosest to strictest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Effect {
    Allow,
    Ask,
    Block,
}

impl Effect {
    fn decision(self) -> Option<Decision> {
        match self {
            Self::Allow => None,
            Self::Ask => Some(Decision::Ask),
            Self::Block => Some(Decision::Block),
        }
    }
    fn of(word: &str) -> Option<Self> {
        match word {
            "allow" => Some(Self::Allow),
            "ask" => Some(Self::Ask),
            "deny" => Some(Self::Block),
            _ => None,
        }
    }
}

impl From<Decision> for Effect {
    fn from(decision: Decision) -> Self {
        match decision {
            Decision::Ask => Self::Ask,
            Decision::Block => Self::Block,
        }
    }
}

/// Which commands a rule is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scope {
    /// Those that start with these words. No words means every command.
    Starts,
    /// Only the command itself, without anything after it.
    Exact,
    /// Something RigRune can't work out, such as a regular expression. The
    /// words are the part that is certain.
    Other,
}

#[derive(Clone, Debug)]
struct Rule {
    words: String,
    scope: Scope,
    effect: Effect,
    /// The matching rule with the highest rank decides.
    rank: i64,
    /// As it is written in the file, for messages.
    text: String,
    file: PathBuf,
}

impl Rule {
    /// Whether this is the rule for `command`, and not a wider or narrower one.
    fn is_for(&self, command: &str) -> bool {
        self.words == command && self.scope != Scope::Other
    }
    fn covers(&self, command: &str) -> bool {
        self.scope == Scope::Starts && starts(command, &self.words)
            || self.scope == Scope::Exact && self.words == command
    }
    /// Whether it could match some command that starts with `command`.
    fn touches(&self, command: &str) -> bool {
        match self.scope {
            Scope::Starts => starts(command, &self.words) || starts(&self.words, command),
            Scope::Exact => starts(&self.words, command),
            Scope::Other => command.starts_with(&self.words) || self.words.starts_with(command),
        }
    }
    fn place(&self) -> String {
        format!("{} in {}", self.text, self.file.display())
    }
    /// The same at the start of a sentence. A pattern keeps its case.
    fn opening(&self) -> String {
        let place = self.place();
        match place.strip_prefix("the rule") {
            Some(rest) => format!("The rule{rest}"),
            None => place,
        }
    }
}

fn starts(command: &str, words: &str) -> bool {
    command
        .strip_prefix(words)
        .is_some_and(|rest| words.is_empty() || rest.is_empty() || rest.starts_with(' '))
}

/// A pattern where `*` stands for anything. `bare` is what one without a star
/// matches.
fn pattern(text: &str, bare: Scope) -> (String, Scope) {
    let stem = [":*", " *", "*"].iter().find_map(|end| {
        let stem = text.strip_suffix(end)?;
        (!stem.contains(['*', '?'])).then(|| stem.trim_end())
    });
    if let Some(stem) = stem {
        return (stem.into(), Scope::Starts);
    }
    match text.find(['*', '?']) {
        Some(at) => (text[..at].into(), Scope::Other),
        None => (text.trim().into(), bare),
    }
}

/// A file a harness reads its rules from.
#[derive(Clone, PartialEq)]
struct File {
    path: PathBuf,
    /// None while there is no file.
    text: Option<String>,
}

impl File {
    fn read(path: PathBuf) -> Result<Self> {
        let text = match path.try_exists() {
            Ok(false) if !path.is_symlink() => None,
            _ => Some(read_settings(&path).with_context(|| path.display().to_string())?),
        };
        Ok(Self { path, text })
    }
    fn body(&self) -> &str {
        self.text.as_deref().unwrap_or_default()
    }
}

/// Where a file or folder of Home is, as someone can move those of a harness.
type At<'a> = &'a dyn Fn(&str) -> PathBuf;

/// How one harness writes its rules.
trait Format {
    /// Its files, in the order it reads them. Some may not exist.
    fn files(&self, at: At) -> Vec<PathBuf>;
    /// Every rule about shell commands.
    fn rules(&self, files: &[File]) -> Result<Vec<Rule>>;
    /// Those of the files that are its own. It may follow the rules of
    /// another harness as well.
    fn kept<'a>(&self, files: &'a [File]) -> &'a [File] {
        files
    }
    /// Replace the rules for `command` with this one, or remove them.
    fn set(&self, files: &mut [File], command: &str, decision: Option<Decision>) -> Result<()>;
}

struct Host {
    harness: &'static str,
    format: Option<&'static dyn Format>,
    /// It is set up when one of these is there.
    signs: &'static [&'static str],
    /// Whether it can ask first about one command.
    asks: bool,
    note: Option<&'static str>,
}

const HOSTS: [Host; 10] = [
    Host {
        harness: "Claude Code",
        format: Some(&lists::CLAUDE),
        signs: &[".claude"],
        asks: true,
        note: None,
    },
    Host {
        harness: "Codex",
        format: Some(&starlark::Codex),
        signs: &[".codex"],
        asks: true,
        note: None,
    },
    Host {
        harness: "OpenCode",
        format: Some(&opencode::OPENCODE),
        signs: &[".config/opencode"],
        asks: true,
        note: None,
    },
    Host {
        harness: "Cursor",
        format: Some(&lists::CURSOR),
        signs: &[".cursor/cli-config.json"],
        asks: false,
        note: Some(
            "Only Cursor's command line follows these rules. It can block a command but not ask first.",
        ),
    },
    Host {
        harness: "GitHub Copilot",
        format: None,
        signs: &[".copilot"],
        asks: false,
        note: Some(
            "It keeps no such rules in a file. Start it with --deny-tool 'shell(COMMAND)' instead.",
        ),
    },
    Host {
        harness: "Antigravity",
        format: Some(&lists::ANTIGRAVITY),
        signs: &[".gemini/antigravity-cli"],
        asks: true,
        note: None,
    },
    Host {
        harness: "Gemini CLI",
        format: Some(&gemini::Gemini),
        // Antigravity keeps its files in the same folder.
        signs: &[
            ".gemini/settings.json",
            ".gemini/policies",
            ".gemini/installation_id",
            ".gemini/projects.json",
        ],
        asks: true,
        note: None,
    },
    Host {
        harness: "Kiro",
        format: Some(&kiro::Kiro),
        signs: &[".kiro"],
        asks: true,
        note: None,
    },
    Host {
        harness: "Kilo Code",
        format: Some(&opencode::KILO),
        signs: &[".config/kilo"],
        asks: true,
        note: None,
    },
    Host {
        harness: "Grok",
        format: Some(&lists::Grok),
        signs: &[".grok"],
        asks: true,
        note: Some("It also follows the rules in Claude Code's settings."),
    },
];

impl Host {
    fn find(harness: &str) -> Result<&'static Self> {
        HOSTS
            .iter()
            .find(|host| host.harness == harness)
            .with_context(|| format!("Unknown harness {harness}"))
    }
    fn ready(&self, home: &Path, catalog: &Catalog) -> bool {
        let mut signs = self.signs.iter();
        signs.any(|sign| catalog.at_home(home, sign).exists())
    }
    fn load(&self, home: &Path, catalog: &Catalog) -> Result<Vec<File>> {
        let format = self.format.context("It keeps no rules in a file")?;
        let files = format.files(&|rel| catalog.at_home(home, rel)).into_iter();
        files
            .filter(|path| catalog.reaches(home, path, self.harness))
            .map(File::read)
            .collect()
    }
}

/// Whether someone uses this harness here.
pub(crate) fn ready(home: &Path, catalog: &Catalog, harness: &str) -> bool {
    Host::find(harness).is_ok_and(|host| host.ready(home, catalog))
}

/// A command as the rules hold it: its words with one space between them.
/// Every harness takes these words literally, so nothing in them may mean
/// something else to one of them.
pub(crate) fn words(command: &str) -> Result<String> {
    let words = command.split_whitespace().collect::<Vec<_>>();
    let first = words.first().context("Write the start of a command")?;
    ensure!(
        !first.starts_with('-') && !first.contains('='),
        "Start with the name of a program, such as git push"
    );
    let plain = |c: char| c.is_ascii_alphanumeric() || "._-/@=+,".contains(c);
    if let Some(odd) = words.iter().flat_map(|w| w.chars()).find(|c| !plain(*c)) {
        bail!(
            "Leave out {odd}. A rule is about the first words of a command, such as git push, and covers everything after them"
        )
    }
    let words = words.join(" ");
    ensure!(words.len() <= 200, "Use at most 200 characters");
    Ok(words)
}

/// The rule that decides about `command`.
fn winner<'a>(rules: &'a [Rule], command: &str) -> Option<&'a Rule> {
    rules
        .iter()
        .filter(|rule| rule.covers(command))
        .max_by_key(|rule| rule.rank)
}

fn decide(rules: &[Rule], command: &str) -> Option<Decision> {
    winner(rules, command)?.effect.decision()
}

/// Whether every command that starts with `command` gets this decision, or a
/// stricter one. Otherwise, why not.
fn holds(rules: &[Rule], command: &str, wanted: Decision) -> Result<()> {
    let first = winner(rules, command).context("The rule has no effect")?;
    ensure!(
        first.effect == wanted.into(),
        "{} decides about it first",
        first.opening()
    );
    let looser = rules.iter().find(|rule| {
        rule.effect < first.effect && rule.rank >= first.rank && rule.touches(command)
    });
    if let Some(rule) = looser {
        bail!("{} comes first for some of these commands", rule.opening());
    }
    Ok(())
}

/// Whether an edit left every other rule as it was, and none of them lost its
/// say to the new one.
fn unharmed(before: &[Rule], after: &[Rule], command: &str) -> Result<()> {
    let others = |rules: &[Rule]| {
        let mut rules = rules
            .iter()
            .filter(|rule| !rule.is_for(command))
            .collect::<Vec<_>>();
        rules.sort_by_key(|rule| rule.rank);
        rules
            .into_iter()
            .map(|rule| (rule.words.clone(), rule.scope, rule.effect))
            .collect::<Vec<_>>()
    };
    ensure!(
        others(before) == others(after),
        "The edit would change other rules there"
    );
    let Some(new) = after.iter().rfind(|rule| rule.is_for(command)) else {
        return Ok(());
    };
    for rule in after.iter().filter(|rule| !rule.is_for(command)) {
        if rule.effect <= new.effect || rule.rank > new.rank || !rule.touches(command) {
            continue;
        }
        let narrower = rule.scope != Scope::Other && !starts(command, &rule.words);
        let loses = match rule.scope {
            Scope::Other => true,
            _ => narrower && decide(before, &rule.words) == rule.effect.decision(),
        };
        ensure!(!loses, "{} would lose its effect", rule.opening());
    }
    Ok(())
}

enum Outcome {
    Changed,
    /// The harness already decides this way.
    Same(String),
    /// There was no rule to remove.
    Nothing,
}

fn change(
    format: &dyn Format,
    files: &mut Vec<File>,
    command: &str,
    decision: Option<Decision>,
) -> Result<Outcome> {
    let before = format.rules(files)?;
    let kept = format.kept(files);
    let own = before
        .iter()
        .filter(|rule| kept.iter().any(|file| file.path == rule.file));
    let own = own.cloned().collect::<Vec<_>>();
    match decision {
        // Another harness can lose its rule at any time, so that isn't enough.
        Some(wanted) if holds(&own, command, wanted).is_ok() => {
            let place = winner(&own, command).map(Rule::place);
            return Ok(Outcome::Same(place.unwrap_or_default()));
        }
        None if !own
            .iter()
            .any(|rule| rule.is_for(command) && rule.effect > Effect::Allow) =>
        {
            return Ok(Outcome::Nothing);
        }
        _ => (),
    }
    let mut next = files.clone();
    format.set(&mut next, command, decision)?;
    let after = format.rules(&next)?;
    unharmed(&before, &after, command)?;
    if let Some(wanted) = decision {
        holds(&after, command, wanted)?;
    }
    *files = next;
    Ok(Outcome::Changed)
}

/// What each harness decides about these commands.
pub fn decided(home: &Path, catalog: &Catalog, commands: &[String]) -> Value {
    let rules = Known::read(home, catalog);
    let decided = commands.iter().map(|command| {
        let decided = rules.0.keys().filter_map(|harness| {
            Some((harness.to_string(), json!(rules.decide(harness, command)?)))
        });
        let decided = decided.collect::<serde_json::Map<_, _>>();
        (command.clone(), decided.into())
    });
    decided.collect::<serde_json::Map<_, _>>().into()
}

/// The rules of every harness that is set up, for looking up many commands.
pub(crate) struct Known(BTreeMap<&'static str, Vec<Rule>>);

impl Known {
    pub(crate) fn read(home: &Path, catalog: &Catalog) -> Self {
        let hosts = HOSTS.iter().filter(|host| host.ready(home, catalog));
        let rules = hosts.filter_map(|host| {
            let files = host.load(home, catalog).ok()?;
            Some((host.harness, host.format?.rules(&files).ok()?))
        });
        Self(rules.collect())
    }
    pub(crate) fn decide(&self, harness: &str, command: &str) -> Option<Decision> {
        decide(self.0.get(harness)?, command)
    }
    /// Whether this harness could have a rule for `command` and doesn't.
    pub(crate) fn lacks(&self, harness: &str, command: &str) -> bool {
        let rules = self.0.get(harness);
        rules.is_some_and(|rules| decide(rules, command).is_none())
    }
}

/// Which rules there are, by command, and what each harness does about them.
pub fn list(home: &Path, catalog: &Catalog) -> Value {
    let mut hosts = vec![];
    let mut found = BTreeMap::<&str, Vec<Rule>>::new();
    for host in &HOSTS {
        let ready = host.ready(home, catalog);
        let mut problem = None;
        if let Some(format) = host.format.filter(|_| ready) {
            match host
                .load(home, catalog)
                .and_then(|files| format.rules(&files))
            {
                Ok(rules) => _ = found.insert(host.harness, rules),
                Err(error) => problem = Some(format!("{error:#}")),
            }
        }
        hosts.push(json!({
            "harness": host.harness,
            "ready": ready,
            "blocks": host.format.is_some(),
            "asks": host.asks,
            "note": host.note,
            "problem": problem,
        }));
    }
    let commands = found
        .values()
        .flatten()
        .filter(|rule| rule.scope == Scope::Starts && rule.effect > Effect::Allow)
        .map(|rule| rule.words.as_str())
        .collect::<BTreeSet<_>>();
    let rules = commands.into_iter().map(|command| {
        let cells = found.iter().filter_map(|(harness, rules)| {
            let rule = winner(rules, command)?;
            Some((
                harness.to_string(),
                json!({
                    "decision": rule.effect.decision()?,
                    "file": rule.file,
                    // A wider rule covers this command too.
                    "by": (rule.words != command).then_some(&rule.words),
                }),
            ))
        });
        json!({"command": command, "harnesses": cells.collect::<serde_json::Map<_, _>>()})
    });
    let rules = rules.collect::<Vec<_>>();
    json!({"harnesses": hosts, "rules": rules})
}

fn sentence(error: &anyhow::Error) -> String {
    let text = format!("{error:#}");
    text.trim_end_matches('.').to_owned()
}

/// Plan every change, and leave out the harnesses that can't follow one.
pub fn plan(home: &Path, state: &State, changes: &[Change]) -> Result<Plan> {
    ensure!(!changes.is_empty(), "Choose at least one harness");
    ensure!(changes.len() <= 2000, "Change fewer rules at once");
    let mut plan = Plan {
        next: state.assignments.clone(),
        ..Default::default()
    };
    let mut open = BTreeMap::<&str, (Vec<File>, Vec<File>)>::new();
    let mut left_out = vec![];
    // A harness that follows another one's rules sees them as they will be.
    let place = |change: &&Change| HOSTS.iter().position(|h| h.harness == change.harness);
    let mut ordered = changes.iter().collect::<Vec<_>>();
    ordered.sort_by_key(place);
    for Change {
        command,
        harness,
        decision,
    } in ordered
    {
        let host = Host::find(harness)?;
        let command = words(command)?;
        let named = format!("{command} in {harness}");
        let mut attempt = || -> Result<Outcome> {
            let Some(format) = host.format else {
                bail!("{}", host.note.unwrap_or_default())
            };
            ensure!(
                host.asks || *decision != Some(Decision::Ask),
                "It can block a command but not ask first"
            );
            ensure!(
                host.ready(home, &state.catalog),
                "{}",
                match host.harness {
                    "Cursor" => "Run Cursor's command line once so that its settings file exists",
                    _ => "It isn't set up here",
                }
            );
            if !open.contains_key(host.harness) {
                let mut files = host.load(home, &state.catalog)?;
                for file in &mut files {
                    let planned = open.values().flat_map(|(_, after)| after);
                    if let Some(planned) = planned.into_iter().find(|p| p.path == file.path) {
                        file.clone_from(planned);
                    }
                }
                open.insert(host.harness, (files.clone(), files));
            }
            let (_, files) = open.get_mut(host.harness).context("Missing files")?;
            change(format, files, &command, *decision)
        };
        let outcome = match attempt() {
            Ok(outcome) => outcome,
            Err(error) => {
                left_out.push(format!("{named}. {}", sentence(&error)));
                continue;
            }
        };
        let file = || {
            let (before, after) = &open[host.harness];
            let changed = before.iter().zip(after).filter(|(a, b)| a != b);
            let paths = changed.map(|(_, b)| b.path.display().to_string());
            paths.collect::<Vec<_>>().join(" and ")
        };
        match (outcome, decision) {
            (Outcome::Same(place), _) => plan
                .changes
                .push(format!("Already there · {named}, through {place}")),
            (Outcome::Nothing, _) => {
                let (_, files) = &open[host.harness];
                let rules = host.format.context("Missing format")?.rules(files)?;
                if let Some(rule) = winner(&rules, &command).filter(|r| r.effect > Effect::Allow) {
                    left_out.push(format!("{named}. {} decides", rule.opening()));
                }
            }
            (Outcome::Changed, None) => {
                plan.changes
                    .push(format!("Remove · {named}, from {}", file()));
                let (_, files) = &open[host.harness];
                let rules = host.format.context("Missing format")?.rules(files)?;
                if let Some(rule) = winner(&rules, &command).filter(|r| r.effect > Effect::Allow) {
                    plan.changes.push(format!(
                        "Still applies · {} covers {command} in {harness}",
                        rule.place()
                    ));
                }
            }
            (Outcome::Changed, Some(decision)) => {
                let kind = match decision {
                    Decision::Ask => "Ask first",
                    Decision::Block => "Block",
                };
                plan.changes
                    .push(format!("{kind} · {named}, in {}", file()));
                if host.harness == "Grok" && !command.contains(' ') {
                    plan.changes.push(format!(
                        "Wider match · Grok compares the first letters, so this also covers longer names such as {command}x"
                    ));
                }
            }
        }
    }
    let mut texts = vec![];
    for (before, after) in open.into_values() {
        for (old, new) in before.into_iter().zip(after) {
            if old == new {
                continue;
            }
            let real = links::target(&state.catalog, &new.path)
                .with_context(|| new.path.display().to_string())?;
            if let Some(real) = &real {
                plan.changes.push(links::note(&new.path, real));
            }
            if let (Some(receipt), Some(text), Some(next)) =
                (state.owned.get(&new.path), &old.text, &new.text)
            {
                ensure!(
                    !crate::mcp::intact(&new.path, text, receipt)
                        || crate::mcp::intact(&new.path, next, receipt),
                    "{} holds deployments that this edit would disturb. Update them first",
                    new.path.display()
                );
            }
            let path = real.unwrap_or(new.path);
            if old.text.is_some() {
                crate::mcp::writable(&path).with_context(|| path.display().to_string())?;
            }
            let expected = old.text.as_ref().map(hash);
            texts.push(json!([path, expected, new.text]));
            plan.operations.push(Operation::Put {
                path,
                expected,
                body: new.text.map(String::into_bytes),
            });
        }
    }
    // Leaving some harnesses out is fine as long as the review says so.
    if plan.changes.is_empty() {
        plan.blocked.clone_from(&left_out);
    }
    let left_out = left_out.iter().map(|line| format!("Left out · {line}"));
    plan.changes.extend(left_out);
    plan.review = hash(serde_json::to_vec(&(&plan.changes, &texts, state.version))?);
    Ok(plan)
}

/// What History calls it.
pub fn title(changes: &[Change]) -> String {
    let commands = changes
        .iter()
        .map(|c| c.command.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect::<BTreeSet<_>>();
    let decisions = changes.iter().map(|c| c.decision).collect::<Vec<_>>();
    let same = decisions.iter().all(|d| *d == decisions[0]);
    match (commands.first(), commands.len(), same) {
        (Some(command), 1, true) => match decisions[0] {
            Some(Decision::Block) => format!("Block {command}"),
            Some(Decision::Ask) => format!("Ask first about {command}"),
            None => format!("Remove the rule for {command}"),
        },
        (Some(command), 1, false) => format!("Change the rule for {command}"),
        (_, count, _) => format!("Change the rules for {count} commands"),
    }
}

/// The files in a folder that the harness reads as rules, and RigRune's own
/// among them, whether it exists or not.
fn folder(dir: &Path, own: &str, extension: &str) -> Vec<PathBuf> {
    let mut files = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == extension) && path.is_file())
        .collect::<BTreeSet<_>>();
    files.insert(dir.join(own));
    files.into_iter().collect()
}

/// Rules in a file that holds nothing else, written whole each time.
fn own_file(
    file: &mut File,
    rules: Vec<Rule>,
    command: &str,
    decision: Option<Decision>,
    render: impl Fn(&BTreeMap<String, Decision>) -> String,
) -> Result<()> {
    let mut kept = rules
        .into_iter()
        .filter(|rule| rule.file == file.path)
        .filter_map(|rule| Some((rule.words, rule.effect.decision()?)))
        .collect::<BTreeMap<_, _>>();
    ensure!(
        file.text.is_none() || file.body() == render(&kept),
        "Someone edited {}, which RigRune writes. Move those rules to another file in that folder and delete this one",
        file.path.display()
    );
    match decision {
        Some(decision) => _ = kept.insert(command.into(), decision),
        None => _ = kept.remove(command),
    }
    file.text = (!kept.is_empty()).then(|| render(&kept));
    Ok(())
}

const HEADER: &str = "# RigRune writes this file. Change the rules in RigRune, under Permissions, or\n# with rigrune permissions. Put rules of your own in another file here.\n";
