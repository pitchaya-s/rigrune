//! Instruction files such as `AGENTS.md`. Most tools read the same project
//! file, and some use another tool's file only while their own is missing.
use super::paths::native;
use crate::{
    Catalog,
    inventory::{Inventory, links, read_text},
};
use std::{
    fs,
    path::{Component, Path, PathBuf},
};

pub(crate) const KIND: &str = "Instructions";

/// GitHub Copilot's rules for some files, not for a whole project.
pub(crate) fn partial(name: &str) -> bool {
    name.ends_with(".instructions.md")
}

/// Files and the tools that always read them. The first owns the file.
const PROJECT: &[(&str, &[&str])] = &[
    (
        "AGENTS.md",
        &[
            "Codex",
            "Antigravity",
            "Cursor",
            "GitHub Copilot",
            "Grok",
            "Kilo Code",
            "Kiro",
            "OpenCode",
        ],
    ),
    ("AGENTS.override.md", &["Codex"]),
    (
        "CLAUDE.md",
        &["Claude Code", "Cursor", "GitHub Copilot", "Grok"],
    ),
    (
        ".claude/CLAUDE.md",
        &["Claude Code", "GitHub Copilot", "Grok"],
    ),
    (
        "GEMINI.md",
        &["Gemini CLI", "Antigravity", "GitHub Copilot"],
    ),
    (".github/copilot-instructions.md", &["GitHub Copilot"]),
];
const HOME: &[(&str, &[&str])] = &[
    (".codex/AGENTS.md", &["Codex"]),
    (".codex/AGENTS.override.md", &["Codex"]),
    (".claude/CLAUDE.md", &["Claude Code", "Grok"]),
    (".gemini/GEMINI.md", &["Gemini CLI", "Antigravity"]),
    (".gemini/config/AGENTS.md", &["Antigravity"]),
    (".grok/AGENTS.md", &["Grok"]),
    (".config/kilo/AGENTS.md", &["Kilo Code"]),
    (".config/opencode/AGENTS.md", &["OpenCode"]),
    (".copilot/copilot-instructions.md", &["GitHub Copilot"]),
    (".kiro/steering/AGENTS.md", &["Kiro"]),
];
/// Tools that read a file only while none of the others exists.
type Fallback = (&'static str, &'static str, &'static [&'static str]);
const PROJECT_FALLBACKS: &[Fallback] = &[
    (
        "AGENTS.md",
        "Claude Code",
        &["CLAUDE.md", ".claude/CLAUDE.md", "CLAUDE.local.md"],
    ),
    ("CLAUDE.md", "OpenCode", &["AGENTS.md"]),
    ("CLAUDE.md", "Kilo Code", &["AGENTS.md"]),
];
const HOME_FALLBACKS: &[Fallback] = &[
    (
        ".claude/CLAUDE.md",
        "OpenCode",
        &[".config/opencode/AGENTS.md"],
    ),
    (
        ".claude/CLAUDE.md",
        "Kilo Code",
        &[".config/kilo/AGENTS.md"],
    ),
];

fn files(project: bool) -> &'static [(&'static str, &'static [&'static str])] {
    if project { PROJECT } else { HOME }
}

/// Tools that read this file from this folder. The first owns it.
pub(crate) fn readers(
    catalog: &Catalog,
    root: &Path,
    project: bool,
    path: &Path,
) -> Vec<&'static str> {
    let at = |rel: &str| links::place(catalog, &catalog.resolve_path(root, project, rel));
    let path = links::place(catalog, path);
    let Some((rel, names)) = files(project).iter().find(|(rel, _)| at(rel) == path) else {
        return vec![];
    };
    let mut names = names.to_vec();
    names.extend(borrowers(catalog, root, project, &path));
    names.retain(|h| project || catalog.reaches(root, &catalog.at_home(root, rel), h));
    names
}

/// The ones among them that read it only for lack of a file of their own.
pub(crate) fn borrowers(
    catalog: &Catalog,
    root: &Path,
    project: bool,
    path: &Path,
) -> Vec<&'static str> {
    let at = |rel: &str| links::place(catalog, &catalog.resolve_path(root, project, rel));
    let path = links::place(catalog, path);
    let fallbacks = if project {
        PROJECT_FALLBACKS
    } else {
        HOME_FALLBACKS
    };
    fallbacks
        .iter()
        .filter(|(rel, _, own)| at(rel) == path && !own.iter().any(|own| at(own).exists()))
        .filter(|(rel, reader, _)| {
            project || catalog.reaches(root, &catalog.at_home(root, rel), reader)
        })
        .map(|(_, reader, _)| *reader)
        .collect()
}

/// The one file to write for a tool. Project tools that share `AGENTS.md`
/// get the same file, so none of them loads the instructions twice.
pub(crate) fn destination(
    catalog: &Catalog,
    harness: &str,
    base: &Path,
    project: bool,
) -> Option<PathBuf> {
    let rel = match (harness, project) {
        ("Claude Code", true) => "CLAUDE.md",
        ("Gemini CLI", true) => "GEMINI.md",
        ("Antigravity", false) => ".gemini/config/AGENTS.md",
        (_, true) => "AGENTS.md",
        (_, false) => HOME.iter().find(|(_, names)| names[0] == harness)?.0,
    };
    Some(catalog.resolve_path(base, project, rel))
}

pub(super) fn discover(inv: &mut Inventory, catalog: &Catalog, root: &Path, project: bool) {
    let location = if project {
        root.to_string_lossy().into_owned()
    } else {
        "Home".into()
    };
    for (rel, _) in files(project) {
        let path = catalog.resolve_path(root, project, rel);
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        let Ok(real) = path.canonicalize() else {
            inv.warnings
                .push(format!("{} · linked target unavailable", path.display()));
            continue;
        };
        if !real.is_file() {
            continue;
        }
        // A linked folder is the same file under another name, except when
        // the file itself is the link.
        if real != path && !meta.is_symlink() {
            inv.warnings
                .push(format!("{} · {}", path.display(), crate::inventory::LINKED));
            continue;
        }
        let mut names = readers(catalog, root, project, &path);
        if let Some(&owner) = names.first() {
            inv.imports.filter(owner, KIND, project, &mut names);
        }
        if real != path {
            let leaves = !real.starts_with(root);
            // The first one says whose file it is.
            let owner = names.first().copied();
            names.retain(|harness| {
                Some(*harness) == owner || links::unread(harness, KIND, project, leaves).is_none()
            });
        }
        let id = format!("native:{}", real.display());
        let index = inv.items.iter().position(|i| i.id == id);
        let index = index.unwrap_or_else(|| {
            inv.items
                .push(native(real.clone(), KIND, names.clone(), project));
            inv.items.len() - 1
        });
        let item = &mut inv.items[index];
        if real != path {
            item.links.push(links::place(catalog, &path));
        }
        item.add_location(&location, &names);
    }
}

/// Files that instructions pull in with `@path`, outside code.
pub(crate) fn imports(text: &str) -> Vec<&str> {
    let mut found = vec![];
    let mut fenced = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        } else if !fenced {
            found.extend(line.split_whitespace().filter_map(|word| {
                let path = word.strip_prefix('@')?;
                (path.contains('/') || path.ends_with(".md")).then_some(path)
            }));
        }
    }
    found
}

/// Whether the file at `path` imports `target`, as Claude Code recommends
/// for a `CLAUDE.md` beside an `AGENTS.md`.
pub(crate) fn imports_file(path: &Path, target: &Path) -> bool {
    let Some(dir) = path.parent() else {
        return false;
    };
    read_text(path).is_ok_and(|text| {
        imports(&text)
            .iter()
            .any(|rel| dir.join(rel).canonicalize().is_ok_and(|p| p == target))
    })
}

/// `to` as seen from `from`'s folder, so a link inside a project keeps
/// working when the project moves or is cloned.
pub(crate) fn relative(from: &Path, to: &Path) -> Option<PathBuf> {
    let from: Vec<Component> = from.parent()?.components().collect();
    let to: Vec<Component> = to.components().collect();
    let shared = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    Some(
        std::iter::repeat_n(Component::ParentDir, from.len() - shared)
            .chain(to[shared..].iter().copied())
            .collect(),
    )
}
