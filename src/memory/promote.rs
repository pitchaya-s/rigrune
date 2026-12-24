//! Add a note to the instruction files of other harnesses. Several of them read
//! the same file, so each one gets the note through as few files as possible.
use super::{Edits, Promotion, Store};
use crate::{
    Catalog, State,
    compat::Imports,
    deploy::{Owned, Plan},
    inventory::{harnesses, links},
    native::instructions::{self, KIND},
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

/// Which harnesses are set up here, and the file each reads in every project.
pub fn targets(home: &Path, catalog: &Catalog) -> Vec<Value> {
    harnesses()
        .iter()
        .map(|h| {
            json!({
                "harness": h.name,
                "ready": crate::permissions::ready(home, catalog, h.name),
                "file": instructions::destination(catalog, h.name, home, false),
            })
        })
        .collect()
}

fn list(names: &BTreeSet<&str>) -> String {
    match names.iter().copied().collect::<Vec<_>>()[..] {
        [ref first @ .., last] if !first.is_empty() => format!("{} and {last}", first.join(", ")),
        ref names => names.concat(),
    }
}

/// An instruction file, by the file it really is.
struct Place {
    /// How the harness knows it.
    path: PathBuf,
    readers: BTreeSet<&'static str>,
    /// What it holds. None while there is no file.
    text: Option<String>,
}

struct Places<'a> {
    catalog: &'a Catalog,
    base: &'a Path,
    project: bool,
    imports: Imports,
}

impl Places<'_> {
    /// The file to write for a harness: its own if it has one, or the one it
    /// would look for.
    fn own(&self, harness: &str) -> Option<PathBuf> {
        let at = |rel: &str| self.catalog.resolve_path(self.base, self.project, rel);
        let others: &[&str] = match (harness, self.project) {
            // Codex reads this one instead.
            ("Codex", true) => &["AGENTS.override.md"],
            ("Codex", false) => &[".codex/AGENTS.override.md"],
            ("Claude Code", true) => &["CLAUDE.md", ".claude/CLAUDE.md"],
            _ => &[],
        };
        let other = others.iter().map(|rel| at(rel)).find(|path| path.exists());
        other.or_else(|| instructions::destination(self.catalog, harness, self.base, self.project))
    }

    /// Whether a harness reads this file only while it has none of its own.
    fn borrows(&self, harness: &str, path: &Path) -> bool {
        instructions::borrowers(self.catalog, self.base, self.project, path).contains(&harness)
    }

    fn readers(&self, path: &Path) -> BTreeSet<&'static str> {
        let mut names = instructions::readers(self.catalog, self.base, self.project, path);
        if let Some(owner) = names.first().copied() {
            self.imports.filter(owner, KIND, self.project, &mut names);
        }
        let mut names = BTreeSet::from_iter(names);
        if names.contains("Codex") && self.own("Codex").as_deref() != Some(path) {
            names.remove("Codex");
        }
        // These two also load what their own file imports.
        for harness in ["Claude Code", "Gemini CLI"] {
            let own = self.own(harness);
            if own.is_some_and(|own| own != path && instructions::imports_file(&own, path)) {
                names.insert(harness);
            }
        }
        names
    }
}

pub fn plan(
    home: &Path,
    state: &State,
    store: &Store,
    wanted: &Promotion,
    edits: &mut Edits,
    plan: &mut Plan,
) -> Result<()> {
    let (folder, note) = store.note(&wanted.file)?;
    ensure!(!wanted.harnesses.is_empty(), "Choose at least one harness");
    let text = wanted.text.clone().unwrap_or_else(|| note.instruction());
    let text = text.trim();
    ensure!(!text.is_empty(), "Write what the instructions should say");
    let base = match wanted.project {
        false => home,
        true => {
            let project = folder.project.as_deref().filter(|path| path.is_dir());
            project.with_context(|| format!("The folder of {} isn't here", folder.name))?
        }
    };
    let places = Places {
        catalog: &state.catalog,
        base,
        project: wanted.project,
        imports: Imports::load(home, &state.catalog),
    };
    let known = harnesses();
    let known = known.iter().map(|h| h.name).collect::<BTreeSet<_>>();
    let mut left = BTreeSet::new();
    for name in &wanted.harnesses {
        let name = known.get(name.as_str());
        left.insert(*name.context("Unknown harness")?);
    }
    let mut left_out = vec![];
    // Harnesses by the file each one would get the note through. One can be a
    // link to another.
    let mut own = BTreeMap::<&'static str, PathBuf>::new();
    let mut files = BTreeMap::<PathBuf, Place>::new();
    for harness in &known {
        let Some(path) = places.own(harness) else {
            if left.remove(harness) {
                left_out.push(format!(
                    "{harness}. It has no instruction file for all projects, only rules in its settings"
                ));
            }
            continue;
        };
        let mut read = || -> Result<PathBuf> {
            let real = links::target(&state.catalog, &path)?;
            let real = real.unwrap_or_else(|| path.clone());
            // Not every project here is one that RigRune knows.
            ensure!(
                !wanted.project || real.starts_with(base.canonicalize()?),
                "{} is a link to {}, outside the project",
                path.display(),
                real.display()
            );
            let copy = |path| !matches!(state.owned.get(path), None | Some(Owned::Link(_)));
            ensure!(
                !copy(&path) && !copy(&real),
                "RigRune put {} there as a copy. Change the original and update the deployment",
                path.display()
            );
            let readers = places.readers(&path);
            match files.get_mut(&real) {
                Some(place) => {
                    place.readers.extend(readers);
                    if path == real {
                        place.path.clone_from(&path);
                    }
                }
                None => {
                    let text = edits.text(&path)?;
                    let path = path.clone();
                    files.insert(
                        real.clone(),
                        Place {
                            path,
                            readers,
                            text,
                        },
                    );
                }
            }
            Ok(real)
        };
        match read() {
            Ok(real) => _ = own.insert(harness, real),
            Err(error) => {
                if left.remove(harness) {
                    left_out.push(format!("{harness}. {error:#}"));
                }
            }
        }
    }
    for place in files.values() {
        let there = place.text.as_deref().unwrap_or_default();
        let have = &left & &place.readers;
        if !have.is_empty() && there.replace("\r\n", "\n").contains(text) {
            let at = place.path.display();
            plan.changes
                .push(format!("Already there · {}, in {at}", list(&have)));
            left = &left - &have;
        }
    }
    // A harness that reads another one's file for lack of its own would stop
    // reading it once it has one.
    let borrowed = |harness: &str| {
        let file = own.get(harness)?;
        let mut others = files.iter().filter(|(other, place)| {
            *other != file && place.text.is_some() && places.borrows(harness, &place.path)
        });
        let (_, other) = others.next()?;
        files[file].text.is_none().then_some(&other.path)
    };
    let wants = left.clone();
    let mut open = left.iter().map(|h| &own[h]).collect::<BTreeSet<_>>();
    // Each time the file that serves the most of those that are left, and
    // rather one that's there than a new one.
    loop {
        let rank = |file: &PathBuf| {
            let place = &files[file];
            let serves = (&left & &place.readers).len();
            let new = place.text.is_none();
            let mut owners = left.iter().filter(|h| own[*h] == *file);
            let harmless = !new || owners.any(|h| wanted.project || borrowed(h).is_none());
            (serves > 0 && harmless).then_some((serves, !new))
        };
        let next = open.iter().filter_map(|file| Some((rank(file)?, *file)));
        let Some((_, file)) = next.max_by_key(|(rank, _)| *rank) else {
            break;
        };
        open.remove(file);
        let place = &files[file];
        let at = place.path.display();
        let served = &left & &place.readers;
        left = &left - &served;
        let there = place.text.as_deref().unwrap_or_default();
        let mut full = match there.trim_end() {
            "" => format!("{text}\n"),
            there => format!("{there}\n\n{text}\n"),
        };
        if there.contains("\r\n") {
            full = full.replace("\r\n", "\n").replace('\n', "\r\n");
        }
        edits.put(&place.path, Some(full))?;
        let verb = match place.text {
            Some(_) => "Add to",
            None => "Create",
        };
        plan.changes
            .push(format!("{verb} · {at}, for {}", list(&served)));
        let mut losing = BTreeMap::<&PathBuf, BTreeSet<&str>>::new();
        for harness in known.iter().filter(|h| own.get(*h) == Some(file)) {
            let ready =
                crate::permissions::ready(home, &state.catalog, harness) || wants.contains(harness);
            if let Some(other) = borrowed(harness).filter(|_| ready) {
                losing.entry(other).or_default().insert(harness);
            }
        }
        for (other, harnesses) in losing {
            plan.changes.push(format!(
                "Stops reading · {} read {} only for lack of this one",
                list(&harnesses),
                other.display()
            ));
        }
        let mut others = &place.readers - &wants;
        others.retain(|harness| crate::permissions::ready(home, &state.catalog, harness));
        if !others.is_empty() {
            let verb = if others.len() == 1 { "reads" } else { "read" };
            plan.changes
                .push(format!("Also visible · {} {verb} {at} too", list(&others)));
        }
    }
    for harness in &left {
        if let Some(path) = borrowed(harness) {
            left_out.push(format!(
                "{harness}. It reads {} while it has no file of its own. Choose the harness that file belongs to as well",
                path.display()
            ));
        }
    }
    if plan.changes.is_empty() {
        plan.blocked.clone_from(&left_out);
    }
    let left_out = left_out.iter().map(|line| format!("Left out · {line}"));
    plan.changes.extend(left_out);
    Ok(())
}
