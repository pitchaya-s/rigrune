//! Suggest what in the library suits a project, and deploy it there.
use super::{
    client::*,
    deploy,
    names::{Names, counted, listed, short, title},
    review::Consent,
    rows::{self, Answers},
};
use crate::{
    Request, Target,
    deploy::{Action, batch::Selection},
    library::suggest::Choice,
};
use anyhow::{Result, bail, ensure};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

#[derive(clap::Args)]
pub(super) struct Suggest {
    /// The projects' folders. The current folder when left out
    #[arg(value_name = "PROJECT")]
    folders: Vec<PathBuf>,
    /// Every project you added, and the ones where you used a harness
    #[arg(long, conflicts_with = "folders")]
    all: bool,
    /// Deploy to these, instead of the ones you use in the project
    #[arg(long, value_name = "HARNESS", value_delimiter = ',')]
    harness: Vec<String>,
    /// Also take this one, from what --more shows
    #[arg(long, value_name = "RESOURCE")]
    add: Vec<String>,
    /// Leave out a resource, or everything for a technology
    #[arg(long, value_name = "NAME")]
    skip: Vec<String>,
    /// Show what else your library has for each technology
    #[arg(long)]
    more: bool,
    /// Don't ask skills.sh which skills people install most
    #[arg(long)]
    offline: bool,
    #[command(flatten)]
    answers: Answers,
    /// Deploy the suggestions without asking
    #[arg(long, short)]
    yes: bool,
}

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value[key].as_array().map_or(&[], Vec::as_slice)
}

fn same(item: &Value, word: &str) -> bool {
    item["id"] == word
        || word.eq_ignore_ascii_case(text(&item["name"]))
        || word.eq_ignore_ascii_case(title(item))
}

fn about(technology: &Value, word: &str) -> bool {
    word.eq_ignore_ascii_case(text(&technology["name"])) || technology["term"] == word
}

/// Whether all of these harnesses read one with this name there already.
fn covers(item: &Value, harnesses: &[String]) -> bool {
    let have = list(item, "have");
    !harnesses.is_empty() && harnesses.iter().all(|h| have.iter().any(|v| v == h))
}

/// What a project gets and loses.
struct Plan<'a> {
    project: &'a Value,
    /// Its deployments.
    there: Vec<&'a Value>,
    /// Where it is deployed afterwards.
    harnesses: Vec<String>,
    /// Resources to add, with the technology each is for.
    add: BTreeMap<String, String>,
    remove: BTreeSet<String>,
}

impl<'a> Plan<'a> {
    fn new(
        scan: &'a Value,
        project: &'a Value,
        choice: &Suggest,
        harnesses: &[String],
    ) -> Result<Self> {
        let members = list(project, "members");
        let skipped = |item: &Value| choice.skip.iter().any(|word| same(item, word));
        let own = members.iter().filter(|item| item["own"] == true);
        // What was for a technology that the project stopped using goes too.
        let remove = own.filter(|item| !item["gone"].is_null() || skipped(item));
        let mut add = BTreeMap::new();
        for technology in list(project, "technologies") {
            let term = text(&technology["term"]);
            let items = list(technology, "items");
            for item in items {
                let id = text(&item["id"]);
                let skip = skipped(item) || choice.skip.iter().any(|word| about(technology, word));
                let wanted = technology["pick"] == id && !skip;
                let asked = choice.add.iter().any(|word| same(item, word));
                if (wanted || asked) && !members.iter().any(|member| member["id"] == id) {
                    add.entry(id.to_owned()).or_insert_with(|| term.to_owned());
                }
            }
        }
        // Several repositories can have one with the same name.
        for word in &choice.add {
            let mut found = BTreeSet::new();
            for technology in list(project, "technologies") {
                let fits = list(technology, "items").iter().filter(|i| same(i, word));
                found.extend(fits.map(|item| text(&item["id"])));
            }
            ensure!(
                found.len() < 2,
                "Your library has {} called {word}. Use the ID of one:\n  {}",
                found.len(),
                found.into_iter().map(safe).collect::<Vec<_>>().join("\n  ")
            );
        }
        let there = list(scan, "assignments").iter().filter(|a| {
            a["target"]["group"] == project["group"] && a["target"]["project"] == project["folder"]
        });
        let there = there.collect::<Vec<_>>();
        // The ones that have it already keep it.
        let now = there.iter().map(|a| text(&a["target"]["harness"]));
        let mut all = now.map(str::to_owned).collect::<Vec<_>>();
        let used = list(project, "harnesses").iter().map(|h| text(h).into());
        let more = match harnesses {
            [] => used.collect(),
            chosen => chosen.to_vec(),
        };
        for harness in more {
            if !all.contains(&harness) {
                all.push(harness);
            }
        }
        Ok(Self {
            harnesses: all,
            remove: remove.map(|item| text(&item["id"]).to_owned()).collect(),
            project,
            there,
            add,
        })
    }

    fn folder(&self) -> &'a str {
        text(&self.project["folder"])
    }

    fn group(&self) -> &'a str {
        text(&self.project["group"])
    }

    /// Whether the project's collection has anything in it afterwards.
    fn filled(&self) -> bool {
        let members = list(self.project, "members").iter();
        let mut kept = members.filter(|item| !self.remove.contains(text(&item["id"])));
        !self.add.is_empty() || kept.next().is_some()
    }

    fn rows(&self) -> Vec<Selection> {
        let changed = !self.add.is_empty() || !self.remove.is_empty();
        let mut rows = vec![];
        let mut put = |harness: &str, action, exclude| {
            rows.push(Selection {
                target: Target {
                    group: self.group().into(),
                    harness: harness.into(),
                    project: Some(self.folder().into()),
                },
                action,
                adopt: false,
                exclude,
                existing: Default::default(),
            });
        };
        for harness in &self.harnesses {
            let has = |a: &&Value| a["target"]["harness"] == **harness;
            if self.filled() && !self.there.iter().any(has) {
                put(harness, Action::Enable, None);
            }
        }
        for assignment in self.there.iter().filter(|_| changed) {
            // Something left out before can be picked now.
            let left = list(assignment, "excluded").iter().map(text);
            let left = left.filter(|id| !self.add.contains_key(*id));
            let left = left.map(str::to_owned).collect::<BTreeSet<_>>();
            let (action, exclude) = match self.filled() {
                true => (Action::Refresh, Some(left)),
                false => (Action::Disable, None),
            };
            put(text(&assignment["target"]["harness"]), action, exclude);
        }
        rows
    }

    fn choice(&self) -> Choice {
        let all = list(self.project, "technologies").iter();
        let offered = all.filter(|technology| !list(technology, "items").is_empty());
        Choice {
            folder: self.folder().into(),
            group: self.group().into(),
            add: self.add.clone(),
            remove: self.remove.clone(),
            seen: offered.map(|t| text(&t["term"]).to_owned()).collect(),
        }
    }
}

pub(super) fn run(c: &Client, choice: Suggest) -> Result<()> {
    let harnesses = choice.harness.iter().map(|word| Ok(tool(word)?.0.into()));
    let harnesses = harnesses.collect::<Result<Vec<String>>>()?;
    let scan = c.call(Request::Scan)?;
    let folders = match (choice.all, choice.folders.as_slice()) {
        (true, _) => None,
        (_, []) => Some(vec![folder(c, &scan, Path::new("."))?]),
        (_, some) => {
            let some = some.iter().map(|path| folder(c, &scan, path));
            Some(some.collect::<Result<Vec<_>>>()?)
        }
    };
    let mut report = ask(c, folders, !choice.offline)?;
    if !choice.yes && !c.words() {
        if !choice.more {
            brief(&mut report);
        }
        return c.print(&report);
    }
    let projects = list(&report, "projects");
    ensure!(
        !projects.is_empty(),
        c.hint("You have no projects yet. Name a folder: rigrune project suggest PATH")
    );
    known(projects, &choice)?;
    let plans = projects
        .iter()
        .map(|project| Plan::new(&scan, project, &choice, &harnesses))
        .collect::<Result<Vec<_>>>()?;
    let home = text(&scan["home"]);
    if c.words() {
        for plan in &plans {
            show(plan, home, choice.more)?;
        }
        missing(c, projects)?;
    }

    let mut rows = vec![];
    let mut going = vec![];
    for plan in &plans {
        let new = plan.rows();
        if !new.is_empty() {
            rows.extend(new);
            going.push(plan.choice());
        }
        if plan.harnesses.is_empty() && !plan.add.is_empty() {
            let place = safe(&short(plan.folder(), home));
            bail!("Say which harnesses {place} is for, with --harness");
        }
    }
    if rows.is_empty() {
        let report = serde_json::json!({"changes": [], "projects": report["projects"]});
        return c.say(&report, || "\nThere is nothing to change.".into());
    }
    let consent = Consent {
        yes: choice.yes,
        apply: None,
    };
    let version = &report["version"];
    ensure!(
        *version == scan["version"],
        "The library changed in the meantime. Try again"
    );
    rows::review(c, &scan, rows, &choice.answers, None, Some(going), consent)
}

/// A folder here, or a project by its name.
fn folder(c: &Client, scan: &Value, path: &Path) -> Result<PathBuf> {
    if c.host.is_none() && path.is_dir() {
        return Ok(path.canonicalize()?);
    }
    ensure!(
        c.host.is_none() || path != Path::new("."),
        "Say which project on {}, by its path there or with --all",
        c.place()
    );
    if c.host.is_some() && path.is_absolute() {
        return Ok(path.into());
    }
    let projects = list(&scan["catalog"], "projects").iter().map(text);
    let mut named = projects.filter(|project| Path::new(project).ends_with(path));
    ensure!(
        named.next().is_some(),
        "There is no folder {} on {}, and no project with that name",
        path.display(),
        c.place()
    );
    Ok(Names::new(c, scan).project(path)?.into())
}

/// Each request brings a few answers from skills.sh, which are then kept.
fn ask(c: &Client, folders: Option<Vec<PathBuf>>, online: bool) -> Result<Value> {
    let suggest = |online| {
        let folders = folders.clone();
        c.call(Request::Suggest { folders, online })
    };
    let mut report = suggest(false)?;
    let mut waiting = report["waiting"].as_u64().unwrap_or(0);
    if online && waiting > 0 && c.words() {
        eprintln!("Checking installs on skills.sh…");
    }
    while online && waiting > 0 {
        report = suggest(true)?;
        let left = report["waiting"].as_u64().unwrap_or(0);
        if left >= waiting {
            break;
        }
        waiting = left;
    }
    Ok(report)
}

/// Only what is suggested and what a project has, for an agent to read.
fn brief(report: &mut Value) {
    for project in report["projects"].as_array_mut().into_iter().flatten() {
        let members = list(project, "members").iter();
        let members = members.map(|member| member["id"].clone());
        let members = members.collect::<Vec<_>>();
        let used = list(project, "harnesses").iter().map(|h| text(h).into());
        let used = used.collect::<Vec<String>>();
        let technologies = project["technologies"].as_array_mut();
        for technology in technologies.into_iter().flatten() {
            let pick = technology["pick"].clone();
            let Some(items) = technology["items"].as_array_mut() else {
                continue;
            };
            let all = items.len();
            let loads = items.iter().filter(|item| covers(item, &used));
            let loads = loads.map(|item| item["name"].clone()).collect::<Vec<_>>();
            items.retain(|item| item["id"] == pick || members.contains(&item["id"]));
            for item in &mut *items {
                if let Some(tokens) = item["tokens"].as_object_mut() {
                    tokens.retain(|harness, _| used.contains(harness));
                }
            }
            technology["more"] = (all - items.len()).into();
            technology["loads"] = loads.into();
        }
    }
}

/// Check that every name fits something.
fn known(projects: &[Value], choice: &Suggest) -> Result<()> {
    let technologies = || projects.iter().flat_map(|p| list(p, "technologies"));
    let offered = |word: &str| {
        let mut items = technologies().flat_map(|t| list(t, "items"));
        items.any(|item| same(item, word))
    };
    for word in &choice.add {
        ensure!(
            offered(word),
            "{word} isn't about anything in this project. See what is with --more"
        );
    }
    for word in &choice.skip {
        let mut members = projects.iter().flat_map(|p| list(p, "members"));
        ensure!(
            offered(word)
                || technologies().any(|t| about(t, word))
                || members.any(|item| same(item, word)),
            "Nothing called {word} is suggested"
        );
    }
    Ok(())
}

fn installs(n: u64) -> String {
    match n {
        0..1_000 => counted(n as usize, "install"),
        1_000..1_000_000 => format!("{}K installs", n / 1_000),
        _ => format!("{:.1}M installs", n as f64 / 1e6),
    }
}

/// One line about a resource: what it's for, its name, and who made it.
fn line(first: &str, mark: &str, item: &Value) -> [String; 4] {
    let kind = text(&item["kind"]);
    let name = match kind {
        "Skill" => title(item).to_owned(),
        _ => format!("{} ({kind})", title(item)),
    };
    [
        format!("  {first}"),
        format!("{mark} {name}"),
        text(&item["from"]).into(),
        item["installs"].as_u64().map(installs).unwrap_or_default(),
    ]
}

fn show(plan: &Plan, home: &str, more: bool) -> Result<()> {
    let project = plan.project;
    let place = safe(&short(plan.folder(), home));
    let to = match plan.harnesses.as_slice() {
        [] => String::new(),
        some => format!(", for {}", listed(some)),
    };
    write_line(format!("\n{place}{to}\n"))?;
    let technologies = list(project, "technologies");
    let members = list(project, "members");
    if technologies.is_empty() && members.is_empty() {
        return write_line("  RigRune found no package files or code here that it knows.");
    }
    let mut rows = vec![];
    let mut seen = BTreeSet::new();
    let (mut there, mut related) = (vec![], vec![]);
    for technology in technologies {
        let mut first = safe(text(&technology["name"]));
        let items = list(technology, "items");
        let has = |id: &str| members.iter().any(|member| member["id"] == id);
        let mut shown = 0;
        for item in items {
            let id = text(&item["id"]);
            let mark = match id {
                id if plan.add.contains_key(id) => "+",
                id if plan.remove.contains(id) => "-",
                id if has(id) => " ",
                _ if more => "·",
                _ => continue,
            };
            shown += 1;
            seen.insert(id);
            rows.push(line(&std::mem::take(&mut first), mark, item));
        }
        if shown == 0 && !items.is_empty() {
            let loads = items.iter().any(|item| covers(item, &plan.harnesses));
            let name = std::mem::take(&mut first);
            match loads {
                true => there.push(name),
                false => related.push(name),
            }
        }
    }
    for member in members {
        let id = text(&member["id"]);
        if plan.remove.contains(id) && !seen.contains(id) {
            rows.push(line(text(&member["gone"]), "-", member));
        }
    }
    deploy::columns(&rows)?;
    let gap = if rows.is_empty() { "" } else { "\n" };
    let mut notes = vec![];
    if !there.is_empty() {
        notes.push(format!("  Loads there already: {}", there.join(", ")));
    }
    if !related.is_empty() {
        let related = related.join(", ");
        notes.push(format!(
            "  Has something related, shown by --more: {related}"
        ));
    }
    let weights = plan.harnesses.iter().filter_map(|harness| {
        let tokens = weight(plan, harness);
        (tokens > 0).then(|| format!("{tokens} tokens in {harness}"))
    });
    let weights = weights.collect::<Vec<_>>();
    if !weights.is_empty() {
        let weights = listed(&weights);
        notes.push(format!("  Takes about {weights} at the start of a session"));
    }
    if !notes.is_empty() {
        write_line(format!("{gap}{}", notes.join("\n")))?;
    }
    Ok(())
}

/// What the project's collection takes in each session.
fn weight(plan: &Plan, harness: &str) -> u64 {
    let technologies = list(plan.project, "technologies").iter();
    let items = technologies.flat_map(|t| list(t, "items"));
    let new = items.filter(|item| plan.add.contains_key(text(&item["id"])));
    let kept = list(plan.project, "members").iter();
    let kept = kept.filter(|item| !plan.remove.contains(text(&item["id"])));
    let all = new.chain(kept).map(|item| (text(&item["id"]), item));
    let all = all.collect::<BTreeMap<_, _>>();
    let tokens = all.values().filter_map(|i| i["tokens"][harness].as_u64());
    tokens.sum()
}

/// What the library has nothing for, once for all projects.
fn missing(c: &Client, projects: &[Value]) -> Result<()> {
    let all = projects.iter().flat_map(|p| list(p, "technologies"));
    let none = all.filter(|technology| list(technology, "items").is_empty());
    let names = none.map(|t| safe(text(&t["name"])));
    let names = names.collect::<BTreeSet<_>>();
    let Some(first) = names.first() else {
        return Ok(());
    };
    let search = c.hint(format!(
        "rigrune discover search {}",
        super::names::typed(&first.to_lowercase())
    ));
    let names = names.iter().cloned().collect::<Vec<_>>().join(", ");
    write_line(format!(
        "\nYour library has nothing for {names}.\nLook for more, such as with {search}"
    ))
}
