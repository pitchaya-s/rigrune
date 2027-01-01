//! Suggest what in the library suits a project, and deploy it there.
use super::{
    client::*,
    deploy,
    names::{Names, counted, listed, short, typed},
    review::Consent,
    rows::{self, Answers},
    trial,
};
use crate::{
    Request, Target,
    deploy::{Action, batch::Selection},
    library::run::ask::Ask,
    stack::Level,
};
use anyhow::{Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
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
    /// What suits any project, to deploy to Home
    #[arg(long, conflicts_with_all = ["folders", "all"])]
    home: bool,
    /// Deploy to these, instead of the ones you use in the project
    #[arg(long, value_name = "HARNESS", value_delimiter = ',')]
    harness: Vec<String>,
    /// Only the resources that suit it most, without the rest of their
    /// collections
    #[arg(long)]
    best: bool,
    /// How much to suggest
    #[arg(long, value_name = "LEVEL", default_value = "normal")]
    level: Level,
    /// Also ask a harness what else in the library fits. It gets the README
    /// and the package names, and uses your quota
    #[arg(long, value_name = "HARNESS", conflicts_with_all = ["all", "home"])]
    ask: Option<String>,
    /// The model it uses, as the harness names it. "" is its default
    #[arg(long, value_name = "MODEL", requires = "ask")]
    model: Option<String>,
    /// How much the model thinks, such as low or high. "" is its default
    #[arg(long, value_name = "EFFORT", requires = "ask")]
    effort: Option<String>,
    /// Let it look through a copy of the project's text files first. That
    /// takes longer and uses more quota
    #[arg(long, requires = "ask")]
    read: bool,
    /// What it should look for, such as "Skills to add payments"
    #[arg(long, value_name = "TEXT", requires = "ask")]
    prompt: Option<String>,
    /// Leave out a collection, a resource, or everything for a technology
    #[arg(long, value_name = "NAME")]
    skip: Vec<String>,
    #[command(flatten)]
    answers: Answers,
    /// Deploy the suggestions without asking
    #[arg(long, short)]
    yes: bool,
}

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value[key].as_array().map_or(&[], Vec::as_slice)
}

/// The collections for a project. RigRune 0.1.0-beta.10 on another computer has
/// a second list.
fn fits(project: &Value) -> impl Iterator<Item = &Value> {
    let all = list(project, "collections").iter();
    all.chain(list(project, "more"))
}

/// Whether someone means this collection, or what it's for.
fn means(fit: &Value, word: &str) -> bool {
    let group = text(&fit["group"]);
    let mut reasons = list(fit, "reasons").iter();
    word.eq_ignore_ascii_case(group)
        || word.eq_ignore_ascii_case(group.rsplit('/').next().unwrap_or(group))
        || reasons.any(|reason| word.eq_ignore_ascii_case(text(&reason["name"])))
}

/// The names of resources, by ID.
type Resources<'a> = HashMap<&'a str, &'a str>;

/// What a project gets.
struct Plan<'a> {
    project: &'a Value,
    harnesses: Vec<String>,
    skip: &'a [String],
    names: &'a Resources<'a>,
    /// Only the best resources.
    best: bool,
}

impl<'a> Plan<'a> {
    /// The folder of the project. Home has none.
    fn folder(&self) -> Option<&'a str> {
        self.project["folder"].as_str()
    }

    fn place(&self, home: &str) -> String {
        let folder = self.folder().map(|folder| safe(&short(folder, home)));
        folder.unwrap_or_else(|| "Home".into())
    }

    /// The collections that suit it.
    fn fits(&self) -> impl Iterator<Item = &'a Value> {
        fits(self.project)
    }

    /// Single resources that suit it, the best first.
    fn best(&self) -> impl Iterator<Item = &'a Value> {
        list(self.project, "best").iter()
    }

    /// Whether someone doesn't want this resource.
    fn skips(&self, best: &Value) -> bool {
        let words = [&best["group"], &best["reason"]["name"]].map(text);
        let leaf = words[0].rsplit('/').next().unwrap_or_default();
        let name = self.names.get(text(&best["id"])).copied();
        let all = [words[0], words[1], leaf, name.unwrap_or_default()];
        let mut skip = self.skip.iter();
        skip.any(|word| all.iter().any(|one| word.eq_ignore_ascii_case(one)))
    }

    /// The harnesses that would get a collection.
    fn wanted(&self, fit: &Value) -> Vec<&str> {
        if self.skip.iter().any(|word| means(fit, word)) {
            return vec![];
        }
        let have = list(fit, "have");
        let all = self.harnesses.iter().map(String::as_str);
        all.filter(|name| !have.iter().any(|has| has == name))
            .collect()
    }

    /// What to deploy: the harnesses for each collection, with the resources
    /// that suit the project.
    fn wants(&self, scan: &'a Value) -> BTreeMap<(&'a str, &str), BTreeSet<&'a str>> {
        let mut wants = BTreeMap::<_, BTreeSet<_>>::new();
        for one in self.best().filter(|one| !self.skips(one)) {
            for harness in &self.harnesses {
                let ids = wants.entry((text(&one["group"]), &**harness)).or_default();
                ids.insert(text(&one["id"]));
            }
        }
        if self.best {
            return wants;
        }
        let words = self.best().filter(|one| self.skips(one));
        let skipped = words.map(|one| text(&one["id"])).collect::<BTreeSet<_>>();
        for fit in self.fits() {
            let group = text(&fit["group"]);
            let ids = match fit["only"].as_array() {
                Some(only) => only.iter().map(text).collect::<BTreeSet<_>>(),
                None => members(scan, group).collect(),
            };
            let harnesses = self.harnesses.iter().map(String::as_str);
            let wanted = self.wanted(fit);
            for harness in harnesses.filter(|name| wanted.contains(name)) {
                let ids = ids.difference(&skipped).copied();
                wants.entry((group, harness)).or_default().extend(ids);
            }
        }
        wants
    }

    fn rows(&self, scan: &'a Value) -> Vec<Selection> {
        let rows = self.wants(scan).into_iter().filter_map(|(at, ids)| {
            let (group, harness) = at;
            let folder = self.folder();
            // Part of it can be there already.
            let there = list(scan, "assignments").iter().find(|one| {
                let target = &one["target"];
                target["group"] == group
                    && target["harness"] == harness
                    && target["project"].as_str() == folder
            });
            let left = there.map(|one| {
                let left = list(one, "excluded").iter().map(text);
                left.collect::<BTreeSet<_>>()
            });
            let exclude = members(scan, group).filter(|id| {
                let before = left.as_ref().is_none_or(|left| left.contains(id));
                before && !ids.contains(id)
            });
            let exclude = exclude.map(String::from).collect::<BTreeSet<_>>();
            if left.is_some_and(|left| left.len() == exclude.len()) {
                return None;
            }
            Some(Selection {
                target: Target {
                    group: group.into(),
                    harness: harness.into(),
                    project: folder.map(Into::into),
                },
                action: match there {
                    Some(_) => Action::Refresh,
                    None => Action::Enable,
                },
                adopt: false,
                exclude: (there.is_some() || !exclude.is_empty()).then_some(exclude),
                existing: Default::default(),
            })
        });
        rows.collect()
    }
}

/// Everything in a collection.
fn members<'a>(scan: &'a Value, group: &str) -> impl Iterator<Item = &'a str> {
    let all = scan["memberships"][group].as_object();
    all.into_iter().flatten().map(|(id, _)| id.as_str())
}

pub(super) fn run(c: &Client, choice: Suggest) -> Result<()> {
    let harnesses = choice.harness.iter().map(|word| Ok(tool(word)?.0.into()));
    let harnesses = harnesses.collect::<Result<Vec<String>>>()?;
    let scan = c.call(Request::Scan)?;
    let folders = match (choice.all, choice.folders.as_slice()) {
        _ if choice.home => Some(vec![]),
        (true, _) => None,
        (_, []) => Some(vec![folder(c, &scan, Path::new("."))?]),
        (_, some) => {
            let some = some.iter().map(|path| folder(c, &scan, path));
            Some(some.collect::<Result<Vec<_>>>()?)
        }
    };
    let asked = choice.ask.as_deref().map(tool).transpose()?;
    let mut report = c.call(Request::Suggest {
        folders,
        level: choice.level,
    })?;
    if choice.level != Level::Normal && report["level"].is_null() {
        eprintln!(
            "{} runs an older RigRune, so this is what it always suggests.",
            c.name()
        );
    }
    if let Some((harness, _)) = asked {
        ask(c, &mut report, harness, &choice)?;
    }
    if !choice.yes && !c.words() {
        return c.print(&report);
    }
    let projects = match choice.home {
        true => std::slice::from_ref(&report["everywhere"]),
        false => list(&report, "projects"),
    };
    ensure!(
        !projects.is_empty(),
        c.hint("You have no projects yet. Name a folder: rigrune project suggest PATH")
    );
    let items = list(&scan["inventory"], "items").iter();
    let names = items.map(|item| (text(&item["id"]), text(&item["name"])));
    let names = names.collect::<Resources>();
    for word in &choice.skip {
        let mut all = projects.iter().flat_map(fits);
        let mut best = projects.iter().flat_map(|project| list(project, "best"));
        let skip = std::slice::from_ref(word);
        let plan = Plan {
            project: &Value::Null,
            harnesses: vec![],
            skip,
            names: &names,
            best: true,
        };
        ensure!(
            all.any(|fit| means(fit, word)) || best.any(|one| plan.skips(one)),
            "Nothing called {word} is suggested"
        );
    }
    let plans = projects.iter().map(|project| Plan {
        project,
        names: &names,
        best: choice.best,
        harnesses: if harnesses.is_empty() {
            let used = list(project, "harnesses").iter();
            used.map(|name| text(name).into()).collect()
        } else {
            harnesses.clone()
        },
        skip: &choice.skip,
    });
    let plans = plans.collect::<Vec<_>>();
    let home = text(&scan["home"]);
    if c.words() {
        for plan in &plans {
            show(c, plan, &scan)?;
        }
        missing(c, projects)?;
    }
    for plan in &plans {
        let any = plan.fits().chain(plan.best()).next().is_some();
        if plan.harnesses.is_empty() && any {
            let place = plan.place(home);
            bail!("Say which harnesses {place} is for, with --harness");
        }
    }
    let rows = plans.iter().flat_map(|plan| plan.rows(&scan));
    let rows = rows.collect::<Vec<_>>();
    if rows.is_empty() {
        let report = json!({"changes": [], "projects": projects});
        return c.say(&report, || "\nThere is nothing to deploy.".into());
    }
    let consent = Consent {
        yes: choice.yes,
        apply: None,
    };
    ensure!(
        report["version"] == scan["version"],
        "The library changed in the meantime. Try again"
    );
    rows::review(c, &scan, rows, &choice.answers, None, true, consent)
}

/// Add what a harness chooses for each project.
fn ask(c: &Client, report: &mut Value, harness: &str, choice: &Suggest) -> Result<()> {
    let projects = report["projects"].as_array_mut().into_iter().flatten();
    for project in projects {
        let folder = PathBuf::from(text(&project["folder"]));
        let own = choice.model.is_some() || choice.prompt.is_some();
        let new = choice.effort.is_some() || choice.read;
        if c.host.is_some() && (own || new) {
            // An older RigRune would leave these out without a word.
            let folder = folder.clone();
            let asking = c.call(Request::Asking { folder })?;
            ensure!(
                !new || asking["read"] == true,
                "{} runs an older RigRune, which has no --effort and --read. Update it first",
                c.name()
            );
        }
        eprintln!(
            "Asking {harness} about {}. This uses your quota there…",
            safe(&folder.file_name().unwrap_or_default().to_string_lossy())
        );
        let found = trial::stoppable(c, |batch, _| {
            c.call(Request::Ask(Ask {
                folder,
                harness: harness.into(),
                model: choice.model.clone(),
                effort: choice.effort.clone(),
                read: choice.read,
                prompt: choice.prompt.clone(),
                level: choice.level,
                batch: batch.into(),
            }))
        })??;
        if let Some(problem) = found["problem"].as_str() {
            bail!("{harness} gave no answer. {}", safe(problem));
        }
        let picks = list(&found, "picks").iter().map(|pick| {
            let mut pick = pick.clone();
            pick["by"] = json!(harness);
            pick
        });
        let picks = picks.collect::<Vec<_>>();
        project["asked"] = json!(harness);
        if let Some(best) = project["best"].as_array_mut() {
            best.extend(picks);
        }
    }
    Ok(())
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

/// What is in a suggestion, such as "43 skills and 1 MCP server".
fn contents(fit: &Value) -> String {
    let n = |kind: &str| fit["kinds"][kind].as_u64().unwrap_or(0) as usize;
    let nouns = [
        ("Skill", "skill"),
        ("Agent", "agent"),
        ("Command", "command"),
        ("MCP", "MCP server"),
    ];
    let named = nouns.iter().filter(|(kind, _)| n(kind) > 0);
    let mut parts = named
        .map(|(kind, noun)| counted(n(kind), noun))
        .collect::<Vec<_>>();
    let all = fit["kinds"].as_object().into_iter().flatten();
    let all = all.filter_map(|(_, n)| n.as_u64()).sum::<u64>() as usize;
    let other = all - nouns.iter().map(|(kind, _)| n(kind)).sum::<usize>();
    if other > 0 {
        parts.push(counted(other, "other resource"));
    }
    let parts = listed(&parts);
    match fit["only"].is_null() {
        true => parts,
        false => format!("{parts} of {}", fit["of"]),
    }
}

/// How many public projects have something.
pub(super) fn share(pick: &Value) -> String {
    let percent = pick["share"].as_f64().unwrap_or(0.).round();
    match pick["with"].as_str() {
        Some(with) => format!("{percent}% of projects with {with}"),
        None => format!("{percent}% of projects"),
    }
}

/// What many projects choose, or else what in the project says so.
fn why(fit: &Value, names: &Resources) -> String {
    let picks = list(fit, "picks");
    let some = picks.iter().take(3).map(|pick| {
        let id = text(&pick["id"]);
        let name = names.get(id).copied().unwrap_or(id);
        let share = share(pick).replace(" of projects", "");
        format!("{name} ({share})")
    });
    let more = picks.len().saturating_sub(3);
    let rest = (more > 0).then(|| format!("{more} more"));
    let some = some.chain(rest).collect::<Vec<_>>();
    if !some.is_empty() {
        return some.join(", ");
    }
    let reasons = list(fit, "reasons").iter().take(3).map(evidence);
    reasons.collect::<Vec<_>>().join(", ")
}

/// What in a project says that it has something.
fn evidence(reason: &Value) -> String {
    let [name, what, file] = ["name", "what", "file"].map(|key| safe(text(&reason[key])));
    match (what.is_empty(), file.is_empty()) {
        (true, true) => name,
        (false, true) => format!("{name} is {what}"),
        (true, false) => file,
        _ => format!("{what} in {file}"),
    }
}

fn show(c: &Client, plan: &Plan, scan: &Value) -> Result<()> {
    let project = plan.project;
    let to = match plan.harnesses.as_slice() {
        [] => String::new(),
        some => format!(", for {}", listed(some)),
    };
    let place = plan.place(text(&scan["home"]));
    write_line(format!("\n{place}{to}\n"))?;
    let best = plan.best().filter(|one| plan.best || !plan.skips(one));
    let row = |one: &Value| {
        let id = text(&one["id"]);
        let mark = if plan.skips(one) { ' ' } else { '+' };
        let mut why = vec![];
        if one["reason"].is_object() {
            why.push(evidence(&one["reason"]));
        }
        if let Some(other) = one["also"].as_str() {
            why.push(format!(
                "also in {}",
                safe(&short(other, text(&scan["home"])))
            ));
        }
        if one["share"].as_f64().is_some_and(|share| share >= 0.5) {
            why.push(share(one));
        }
        [
            format!("{mark} {}", safe(plan.names.get(id).copied().unwrap_or(id))),
            safe(text(&one["group"])),
            why.join(", "),
        ]
    };
    let (asked, best): (Vec<_>, Vec<_>) = best.partition(|one| one["by"].is_string());
    let asked = asked.into_iter().map(row).collect::<Vec<_>>();
    let ask = || match project["asked"].as_str() {
        None => Ok(()),
        Some(by) if asked.is_empty() => {
            write_line(format!("\n  {by} found nothing else that fits."))
        }
        Some(by) => {
            write_line(format!("\n  {by} also suggests:"))?;
            deploy::columns(&asked)
        }
    };
    // The page shows the others too, and so does this with `--best`.
    let mut best = best.into_iter().map(row).collect::<Vec<_>>();
    let more = if plan.best {
        0
    } else {
        best.len().saturating_sub(10)
    };
    best.truncate(best.len() - more);
    if !best.is_empty() {
        if !plan.best {
            write_line("  What suits it best:")?;
        }
        deploy::columns(&best)?;
        if more > 0 {
            write_line(c.hint(format!(
                "  and {more} more, see rigrune project suggest --best"
            )))?;
        }
    }
    ask()?;
    if plan.best && !best.is_empty() {
        return Ok(());
    }
    if !best.is_empty() {
        write_line("\n  Everything that fits, by collection:")?;
    }
    let mut total = BTreeMap::<&str, u64>::new();
    let rows = plan.fits().map(|fit| {
        let new = plan.wanted(fit);
        for harness in &new {
            let tokens = fit["tokens"][harness].as_u64();
            *total.entry(harness).or_default() += tokens.unwrap_or(0);
        }
        let mark = if new.is_empty() { ' ' } else { '+' };
        let there = !plan.harnesses.is_empty()
            && new.is_empty()
            && !plan.skip.iter().any(|word| means(fit, word));
        [
            format!("{mark} {}", safe(text(&fit["group"]))),
            contents(fit),
            if there {
                "There already".into()
            } else {
                why(fit, plan.names)
            },
        ]
    });
    let rows = rows.collect::<Vec<_>>();
    if rows.is_empty() && best.is_empty() {
        write_line(match plan.folder() {
            None => "  Your library has nothing that many projects have.",
            Some(_) if list(project, "technologies").is_empty() => {
                "  RigRune found no package files or code here that it knows."
            }
            _ => "  Your library has nothing that stands out for this project.",
        })?;
    }
    deploy::columns(&rows)?;
    let weights = total.iter().filter(|(_, tokens)| **tokens > 0);
    let weights = weights.map(|(harness, tokens)| format!("{tokens} tokens in {harness}"));
    let weights = weights.collect::<Vec<_>>();
    if !weights.is_empty() {
        let weights = listed(&weights);
        write_line(format!(
            "\n  Adds about {weights} to the start of a session"
        ))?;
    }
    let absent = list(project, "absent").iter().take(5);
    let absent = absent.map(|one| {
        let get = match (&one["from"], &one["url"]) {
            (Value::String(repo), _) => {
                let path = text(&one["path"]);
                format!("rigrune install {repo} --path {}", typed(path))
            }
            (_, Value::String(url)) => format!("rigrune mcp add {url}"),
            _ => {
                let args = list(one, "args").iter().map(text).collect::<Vec<_>>();
                format!("rigrune mcp add -- npx -y {}", args.join(" "))
            }
        };
        [
            format!("  {}", text(&one["name"])),
            share(one),
            c.hint(get).to_string(),
        ]
    });
    let absent = absent.collect::<Vec<_>>();
    if !absent.is_empty() {
        write_line("\n  Other projects have these, and your library doesn't:")?;
        deploy::columns(&absent)?;
    }
    let percent = |row: &[String; 3]| row.iter().any(|cell| cell.contains('%'));
    if rows.iter().chain(&best).chain(&absent).any(percent) {
        write_line("\n  Percentages are of public projects on GitHub")?;
    }
    Ok(())
}

/// What the library has nothing for, once for all projects.
fn missing(c: &Client, projects: &[Value]) -> Result<()> {
    let names = projects.iter().flat_map(|p| list(p, "missing"));
    let names = names.map(|reason| safe(text(&reason["name"])));
    let names = names.collect::<BTreeSet<_>>();
    let Some(first) = names.first() else {
        return Ok(());
    };
    let search = c.hint(format!(
        "rigrune discover search {}",
        typed(&first.to_lowercase())
    ));
    let names = names.iter().cloned().collect::<Vec<_>>().join(", ");
    write_line(format!(
        "\nYour library has nothing for {names}.\nLook for more, such as with {search}"
    ))
}
