//! What something would let an agent do, before it is installed.
use super::client::*;
use crate::Request;
use anyhow::Result;
use serde_json::Value;

pub(super) const LIMITS: &str =
    "RigRune looks for known patterns and can miss things. Read the files too.";

/// Print what `found` says, or that nothing is known.
pub(super) fn show(found: &Value, heading: &str, none: &str) -> Result<()> {
    let groups = found["can"].as_array().map_or(&[][..], Vec::as_slice);
    if groups.is_empty() {
        return write_line(format!("\n{none}\n{LIMITS}"));
    }
    let several = found["paths"]
        .as_array()
        .is_some_and(|paths| paths.len() > 1);
    write_line(format!("\n{heading}"))?;
    for group in groups {
        let mark = if group["notable"] == true { '!' } else { ' ' };
        write_line(format!("{mark} {}", text(&group["what"])))?;
        let found = group["found"].as_array().map_or(&[][..], Vec::as_slice);
        let more = group["more"].as_u64().unwrap_or(0);
        let more = (more > 0).then(|| format!("and {more} more"));
        if group["brief"] == true {
            let names = found.iter().map(|one| safe(text(&one["text"])));
            let names = names.chain(more).collect::<Vec<_>>();
            write_line(format!("    {}", names.join(", ")))?;
            continue;
        }
        for one in found {
            let what = safe(text(&one["text"]));
            // Servers have no file of their own.
            if one["file"] == ".mcp.json" {
                write_line(format!("    {what}"))?;
                continue;
            }
            // A resource is told from others by the end of its path.
            let (path, file) = (safe(text(&one["path"])), safe(text(&one["file"])));
            let name = path.rsplit('/').next().unwrap_or_default();
            let name = (several && !name.is_empty() && name != file).then(|| format!("{name}/"));
            let line = one["line"].as_u64().map(|line| format!(":{line}"));
            write_line(format!(
                "    {}{file}{}  {what}",
                name.unwrap_or_default(),
                line.unwrap_or_default()
            ))?;
        }
        if let Some(more) = more {
            write_line(format!("    {more}"))?;
        }
    }
    write_line(LIMITS)
}

/// Show what an install would add, and ask. Returns the commit it looked at,
/// so nothing else is installed.
pub(super) fn review(c: &Client, yes: bool, update: bool, request: Request) -> Result<Value> {
    let found = c.call(request)?;
    let (heading, none) = if update {
        (
            "What this update adds",
            "This update adds no scripts, commands or web addresses.",
        )
    } else {
        (
            "What this can do",
            "Nothing here runs or goes online on its own.",
        )
    };
    show(&found, heading, none)?;
    write_line("")?;
    confirm(if update { "Update it?" } else { "Install it?" }, yes)?;
    Ok(found)
}
