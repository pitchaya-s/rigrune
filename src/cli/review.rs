//! Shows a plan in words, asks, and applies it. A script gets the plan as JSON
//! and repeats the command with its review token.
use super::{
    client::*,
    names::{compact, listed, title},
};
use crate::Request;
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// How a reviewed change goes ahead.
#[derive(clap::Args, Default)]
pub(super) struct Consent {
    /// Apply without asking
    #[arg(long, short, conflicts_with = "apply")]
    pub yes: bool,
    /// Apply the plan that an earlier run printed with this token
    #[arg(long, value_name = "REVIEW")]
    pub apply: Option<String>,
}

/// The app marks the same kinds in ui/deploy/PlannedChanges.tsx.
const ATTENTION: [&str; 20] = [
    "No questions",
    "No sandbox",
    "Not ready",
    "Left out",
    "Source missing",
    "Loses skill",
    "Duplicate skill",
    "Not carried over",
    "Not changed",
    "Tool limits removed",
    "Wider match",
    "Also visible",
    "Check imports",
    "Still applies",
    "Stops reading",
    "Stop updating",
    "Left in place",
    "Linked file",
    "Linked folder",
    "Shown in Git",
];
const ROUTINE: [&str; 6] = [
    "Keep",
    "Already there",
    "Already read",
    "Shared",
    "Same copy",
    "Hidden from Git",
];

/// Review what `request` would do, and do it once agreed.
pub(super) fn run(
    c: &Client,
    consent: Consent,
    heading: &str,
    request: impl Fn(Option<String>) -> Request,
) -> Result<()> {
    if let Some(review) = consent.apply {
        return c.print(&c.call(request(Some(review)))?);
    }
    let plan = c.call(request(None))?;
    let home = if c.words() { c.home()? } else { String::new() };
    let sections = [(String::new(), heading.to_owned())];
    finish(c, consent.yes, &plan, &sections, &home, |review| {
        Ok(request(Some(review)))
    })
}

/// `sections` pairs a heading with the line that starts it in the plan.
pub(super) fn finish(
    c: &Client,
    yes: bool,
    plan: &Value,
    sections: &[(String, String)],
    home: &str,
    request: impl FnOnce(String) -> Result<Request>,
) -> Result<()> {
    if !yes && !c.words() {
        return c.print(plan);
    }
    if c.words() {
        show(plan, sections, home)?;
    }
    let blocked = plan["blocked"].as_array().into_iter().flatten();
    let blocked = blocked
        .map(|line| safe(&compact(text(line), home)))
        .collect::<Vec<_>>();
    ensure!(blocked.is_empty(), "{}", blocked.join("\n"));
    let empty = plan["changes"].as_array().is_some_and(Vec::is_empty);
    if c.words() {
        write_line(if empty { "  No files change.\n" } else { "" })?;
    }
    confirm("Apply this?", yes || empty)?;
    let after = c.call(request(text(&plan["review"]).into())?)?;
    let done = &after["history"]["restore"];
    let title = done["title"]
        .as_str()
        .filter(|_| done["id"] == plan["review"]);
    c.say(
        &json!({"applied": plan["review"], "title": title, "changes": plan["changes"]}),
        || match title {
            Some(title) => {
                let undo = c.hint("Take it back with rigrune undo");
                format!("Done: {}\n{undo}", safe(&compact(title, home)))
            }
            None => "Done.".into(),
        },
    )
}

fn show(plan: &Value, sections: &[(String, String)], home: &str) -> Result<()> {
    let mut groups: Vec<(&str, Vec<(String, String)>)> = vec![];
    // One that nothing starts holds what comes before the others.
    if let Some((start, heading)) = sections.first()
        && (start.is_empty() || sections.len() == 1)
    {
        groups.push((heading, vec![]));
    }
    for line in plan["changes"].as_array().into_iter().flatten() {
        let line = text(line);
        if let Some((_, heading)) = sections
            .iter()
            .find(|(start, _)| !start.is_empty() && line.ends_with(start.as_str()))
        {
            if !groups.iter().any(|(shown, _)| shown == heading) {
                groups.push((heading, vec![]));
            }
            continue;
        }
        let (kind, detail) = line.split_once(" · ").unwrap_or(("", line));
        if groups.is_empty() {
            groups.push(("", vec![]));
        }
        let detail = safe(&compact(detail, home));
        if let Some((_, lines)) = groups.last_mut() {
            lines.push((safe(kind), detail));
        }
    }
    for (heading, mut lines) in groups {
        write_line(format!("\n{}\n", safe(heading)))?;
        let attention = |kind: &str| ATTENTION.contains(&kind) || kind == "Don't commit";
        let routine = |kind: &str| ROUTINE.contains(&kind) || kind.starts_with("Possible readers");
        lines.sort_by_key(|(kind, _)| (routine(kind), !attention(kind)));
        let width = lines.iter().map(|(kind, _)| kind.chars().count());
        let width = width.filter(|n| *n <= 24).max().unwrap_or(0);
        for (kind, detail) in bundled(lines) {
            let mark = if attention(&kind) { '!' } else { ' ' };
            match kind.is_empty() {
                true => write_line(format!("  {detail}"))?,
                false => write_line(format!("{mark} {kind:width$}  {detail}"))?,
            }
        }
    }
    Ok(())
}

/// Many links or copies in one folder read better as a list of names.
fn bundled(lines: Vec<(String, String)>) -> Vec<(String, String)> {
    const FEW: usize = 5;
    let place = |(kind, detail): &(String, String)| {
        let mut ends = detail.split(" → ");
        let path = match kind.as_str() {
            "Live link" => ends.next()?,
            "Copy" => ends.nth(1)?,
            "Remove" => detail.split(". A backup").next()?,
            _ => return None,
        };
        let (folder, name) = path.rsplit_once('/')?;
        Some(((kind.clone(), folder.to_owned()), name.to_owned()))
    };
    let mut names = BTreeMap::<_, Vec<String>>::new();
    for (key, name) in lines.iter().filter_map(place) {
        names.entry(key).or_default().push(name);
    }
    let each = lines.into_iter().filter_map(|line| {
        let Some((key, _)) = place(&line) else {
            return Some(line);
        };
        match names.get(&key) {
            Some(all) if all.len() > FEW => {
                let all = names.remove(&key)?;
                let detail = format!("{} in {}: {}", all.len(), key.1, all.join(", "));
                names.insert(key.clone(), vec![]);
                Some((key.0, detail))
            }
            // Said with the first one.
            Some(all) if all.is_empty() => None,
            _ => Some(line),
        }
    });
    each.collect()
}

/// One answer for a resource whose place is taken by a different version.
pub(super) fn choose(conflict: &Value, home: &str) -> Result<crate::deploy::Existing> {
    use crate::deploy::Existing::{Keep, Replace};
    let message = compact(text(&conflict["message"]), home);
    let question = message.rsplit_once(". ").map_or(&*message, |(s, _)| s);
    eprintln!("\n{}.", safe(question));
    if let Some(reason) = conflict["locked"].as_str() {
        eprintln!("It can't be replaced. {}", safe(reason));
        confirm("Keep it?", false)?;
        return Ok(Keep);
    }
    let options = if conflict["both"] == true {
        let of = |field: &str| safe(&super::names::short(text(&conflict[field]), home));
        eprintln!("  1  {}\n  2  {}", of("existing"), of("id"));
        "Use 1 or 2, or d to see what differs: "
    } else {
        "Keep the one there (k), replace it (r), or see what differs (d): "
    };
    loop {
        match prompt(options)?.trim().to_lowercase().as_str() {
            "k" | "keep" | "1" => return Ok(Keep),
            "r" | "replace" | "2" => return Ok(Replace),
            "d" | "diff" => differences(&conflict["files"]),
            _ => {}
        }
    }
}

/// The lines between the first and the last that differ, for each file.
pub(super) fn differences(files: &Value) {
    let files = files.as_array().map(Vec::as_slice).unwrap_or_default();
    if files.is_empty() {
        eprintln!("There is nothing to compare here.");
    }
    for file in files {
        let path = safe(text(&file["path"]));
        eprintln!("\n--- {}", if path.is_empty() { "The file" } else { &path });
        if let Some(note) = file["note"].as_str() {
            eprintln!("  {note}");
            continue;
        }
        let lines = |side: &str| text(&file[side]).lines().map(safe).collect::<Vec<_>>();
        let (before, after) = (lines("before"), lines("after"));
        let same = |a: &mut dyn Iterator<Item = (&String, &String)>| {
            a.take_while(|(old, new)| old == new).count()
        };
        let head = same(&mut before.iter().zip(&after));
        let room = before.len().min(after.len()) - head;
        let tail = same(&mut before.iter().rev().zip(after.iter().rev())).min(room);
        for line in &before[head.saturating_sub(2)..head] {
            eprintln!("  {line}");
        }
        for (mark, lines) in [('-', &before), ('+', &after)] {
            for line in &lines[head..lines.len() - tail] {
                eprintln!("{mark} {line}");
            }
        }
        for line in after[after.len() - tail..].iter().take(2) {
            eprintln!("  {line}");
        }
    }
    eprintln!();
}

pub(super) fn unanswered(conflicts: &[&Value]) -> String {
    let names = conflicts.iter().map(|c| safe(title(c)));
    format!(
        "A different version of {} is already there. Choose with --keep NAME or --replace NAME, or \"all\"",
        listed(&names.collect::<Vec<_>>())
    )
}
