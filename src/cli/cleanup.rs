//! Finds skills that load in harnesses that don't use them, and keeps each
//! one only where it's used.
use super::{
    client::*,
    deploy::columns,
    names::{Names, counted, listed, short},
    review::{self, Consent},
};
use crate::Request;
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(clap::Args)]
pub(super) struct Command {
    /// The skills to clean up. Leave them out to see what there is
    #[arg(value_name = "RESOURCE", conflicts_with_all = ["all", "unused"])]
    skills: Vec<String>,
    /// Clean up every skill that a harness loads without using it
    #[arg(long, conflicts_with = "unused")]
    all: bool,
    /// Clean up the skills that no harness used
    #[arg(long)]
    unused: bool,
    /// Keep them in these harnesses, whether they used them or not
    #[arg(long, value_name = "HARNESS", value_delimiter = ',')]
    keep: Vec<String>,
    /// The collection that deploys what you keep
    #[arg(long, value_name = "COLLECTION", default_value = "Kept skills")]
    into: String,
    #[command(flatten)]
    consent: Consent,
}

struct Skill<'a> {
    item: &'a Value,
    /// Harnesses that used it, or that a collection deploys it to.
    wanted: BTreeSet<String>,
    /// Tokens at the start of a session, in harnesses that would lose it.
    saves: BTreeMap<String, u64>,
    used: bool,
}

fn names(list: &Value) -> impl Iterator<Item = String> {
    let list = list.as_array().into_iter().flatten();
    list.map(|name| text(name).to_owned())
}

/// What a harness that keeps nothing would no longer load.
fn saves(
    scan: &Value,
    item: &Value,
    found: &Value,
    keep: &BTreeSet<String>,
) -> BTreeMap<String, u64> {
    let own = |name: &String| {
        let harnesses = scan["harnesses"].as_array().into_iter().flatten();
        let mut folders = harnesses.filter(|h| h["name"] == name.as_str());
        folders.any(|h| {
            let folder = format!("{}/{}/", text(&scan["home"]), text(&h["user"]));
            text(&item["path"]).starts_with(&folder)
        })
    };
    if keep.iter().any(own) {
        return BTreeMap::new();
    }
    // Some harnesses read the folder of another one that keeps it.
    let still = |h: &String| {
        keep.contains(h) || names(&scan["skillSources"][h]["home"]).any(|by| keep.contains(&by))
    };
    let tokens = found["tokens"].as_object().into_iter().flatten();
    let tokens = tokens.filter(|(h, _)| !still(h));
    tokens
        .map(|(h, n)| (h.clone(), n.as_u64().unwrap_or(0)))
        .collect()
}

fn skills<'a>(scan: &'a Value, report: &Value) -> Vec<Skill<'a>> {
    let items = scan["inventory"]["items"].as_array().into_iter().flatten();
    let items = items.filter(|item| item["kind"] == "Skill" && item["scope"] == "Home");
    let mut skills = vec![];
    for item in items {
        let id = text(&item["id"]);
        let found = &report["items"][id];
        let uses = found["uses"].as_object().into_iter().flatten();
        let mut wanted = uses.map(|(h, _)| h.clone()).collect::<BTreeSet<_>>();
        let used = !wanted.is_empty();
        for a in scan["assignments"].as_array().into_iter().flatten() {
            let claims = a["claims"].as_object().into_iter().flatten();
            let deployed = claims.flat_map(|(_, ids)| names(ids)).any(|c| c == id);
            if a["target"]["project"].is_null() && (deployed || a["provided"].get(id).is_some()) {
                wanted.insert(text(&a["target"]["harness"]).into());
            }
        }
        let saves = saves(scan, item, found, &wanted);
        skills.push(Skill {
            item,
            wanted,
            saves,
            used,
        });
    }
    skills.sort_by_key(|s| s.used);
    skills
}

pub(super) fn run(c: &Client, cmd: Command) -> Result<()> {
    let keep = cmd.keep.iter().map(|name| Ok(tool(name)?.0.to_owned()));
    let keep = keep.collect::<Result<BTreeSet<_>>>()?;
    let scan = c.call(Request::Scan)?;
    ensure!(
        scan["skillSources"].is_object() && scan["profiles"].is_array(),
        "RigRune on that machine is too old for this. Update it first"
    );
    let report = c.call(Request::Activity {
        harnesses: Some(enabled(&[], &preferences()?)?),
    })?;
    let all = skills(&scan, &report);
    // One that changed lately may only be too new to have a use.
    let idle = |s: &&Skill| {
        let found = &report["items"][text(&s.item["id"])];
        let mut idle = names(&found["unused"]).chain(names(&found["idle"]));
        idle.any(|h| s.saves.contains_key(&h))
    };
    let found = all.iter().filter(idle).collect::<Vec<_>>();
    if cmd.skills.is_empty() && !cmd.all && !cmd.unused {
        ensure!(
            keep.is_empty(),
            "Name the skills to keep there, or use --all"
        );
        return list(c, &report, &found);
    }
    let chosen = if cmd.skills.is_empty() {
        let fits = |s: &&Skill| cmd.all || (!s.used && s.wanted.is_empty());
        found.into_iter().filter(fits).collect()
    } else {
        named(c, &scan, &all, &found, &cmd.skills)?
    };
    if chosen.is_empty() {
        return write_line("There is nothing to clean up.");
    }
    let mut places = BTreeMap::new();
    for skill in &chosen {
        let mut to = skill.wanted.clone();
        if !keep.is_empty() {
            to.clone_from(&keep);
        }
        places.insert(text(&skill.item["id"]).to_owned(), to);
    }
    let version = scan["version"].as_u64().context("Missing version")?;
    let request = |review| Request::Cleanup {
        version,
        keep: places.clone(),
        group: cmd.into.clone(),
        review,
    };
    if let Some(review) = cmd.consent.apply {
        return c.print(&c.call(request(Some(review)))?);
    }
    let plan = c.call(request(None))?;
    let (home, group) = (text(&scan["home"]), &cmd.into);
    let mut sections = vec![(
        String::new(),
        format!("Clean up {}", counted(chosen.len(), "skill")),
    )];
    for harness in places.values().flatten().collect::<BTreeSet<_>>() {
        sections.push((
            format!(" · {group} · {harness} · {home}"),
            format!("Deploy {group} to {harness} in Home"),
        ));
    }
    review::finish(c, cmd.consent.yes, &plan, &sections, home, |review| {
        Ok(request(Some(review)))
    })
}

/// A name means the skill that needs it, when others share the name.
fn named<'a, 'b>(
    c: &Client,
    scan: &Value,
    all: &'b [Skill<'a>],
    found: &[&'b Skill<'a>],
    words: &[String],
) -> Result<Vec<&'b Skill<'a>>> {
    let mut chosen: Vec<&Skill> = vec![];
    for word in words {
        let same = |s: &&&Skill| text(&s.item["name"]).eq_ignore_ascii_case(word);
        let mut fits = found.iter().filter(same).copied().collect::<Vec<_>>();
        if fits.is_empty() {
            // Most harnesses read this folder, so it's the one to clean up.
            let shared = format!("{}/.agents/skills/", text(&scan["home"]));
            let there = |s: &&Skill| text(&s.item["path"]).starts_with(&shared);
            fits = all.iter().filter(there).filter(|s| same(&s)).collect();
        }
        if fits.is_empty() {
            let id = Names::new(c, scan).resource(word)?;
            fits = all.iter().filter(|s| s.item["id"] == id.as_str()).collect();
        }
        if fits.is_empty() {
            bail!("{word} isn't a skill in Home, so there is nothing to clean up");
        }
        for skill in fits {
            if !chosen.iter().any(|c| c.item["id"] == skill.item["id"]) {
                chosen.push(skill);
            }
        }
    }
    Ok(chosen)
}

fn list(c: &Client, report: &Value, found: &[&Skill]) -> Result<()> {
    if !c.words() {
        let rows = found.iter().map(|s| {
            json!({
                "id": s.item["id"], "name": s.item["name"], "path": s.item["path"],
                "keep": s.wanted, "used": s.used, "saves": s.saves,
            })
        });
        return c.print(&json!({"days": report["days"], "skills": rows.collect::<Vec<_>>()}));
    }
    let days = &report["days"];
    if found.is_empty() {
        return write_line(format!(
            "Every skill was used in the last {days} days where it loads, or is too new to tell."
        ));
    }
    let home = c.home()?;
    let mut total = BTreeMap::<&str, u64>::new();
    let mut table = vec![];
    for skill in found {
        for (harness, tokens) in &skill.saves {
            *total.entry(harness).or_default() += tokens;
        }
        let wanted = skill.wanted.iter().cloned().collect::<Vec<_>>();
        let kept = match (wanted.is_empty(), skill.used) {
            (true, _) => "not used".into(),
            (_, true) => format!("used in {}", listed(&wanted)),
            _ => format!("deployed to {}", listed(&wanted)),
        };
        let others = skill.saves.keys().cloned().collect::<Vec<_>>();
        table.push([
            short(text(&skill.item["path"]), &home),
            kept,
            format!(
                "{} {}",
                if wanted.is_empty() {
                    "loads in"
                } else {
                    "also loads in"
                },
                listed(&others)
            ),
        ]);
    }
    columns(&table)?;
    let mut total = total
        .into_iter()
        .filter(|(_, n)| *n > 0)
        .collect::<Vec<_>>();
    total.sort_by_key(|(_, tokens)| std::cmp::Reverse(*tokens));
    let recorded = names(&report["recorded"]).collect::<Vec<_>>();
    total.retain(|(harness, _)| recorded.iter().any(|h| h == harness));
    let total = total.iter().map(|(harness, n)| format!("{harness} {n}"));
    write_line(format!(
        "\nIn the last {days} days. Tokens to save at the start of each session: {}",
        total.collect::<Vec<_>>().join(", ")
    ))?;
    if found.iter().any(|s| s.saves.contains_key("Cursor")) {
        write_line(
            "Cursor doesn't record which skills it uses. Add --keep cursor for the ones it needs.",
        )?;
    }
    write_line(
        "Clean up all of them with rigrune cleanup --all, the unused ones with --unused, or name some.",
    )
}
