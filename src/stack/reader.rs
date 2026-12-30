//! Look through a project's folder for the technologies it uses.
use super::{
    manifests::{self, Use},
    words::{Vocabulary, named},
};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::OnceLock,
};

/// How far to look, and at how much. A project's own files come long before
/// that, since the search goes level by level.
const DEPTH: usize = 6;
const FILES: usize = 40_000;
const READ: usize = 300;
/// Files that a tool wrote can be large, and nobody works on those.
const CODE: u64 = 100_000;
/// How much of the code has to be in a language for it to count.
const SHARE: f32 = 0.15;

#[derive(Deserialize, Default)]
struct Rule {
    id: String,
    name: String,
    #[serde(default)]
    kind: String,
    /// Names in a package manager, by the system. A star stands for anything.
    #[serde(default)]
    uses: BTreeMap<String, Vec<String>>,
    /// Names of files and folders.
    #[serde(default)]
    files: Vec<String>,
    /// How the names of its files end.
    code: Option<Vec<String>>,
    /// Its name as others may write it.
    #[serde(skip)]
    term: String,
}

fn rules() -> &'static [Rule] {
    static RULES: OnceLock<Vec<Rule>> = OnceLock::new();
    RULES.get_or_init(|| {
        let read = |text| serde_json::from_str::<Vec<Rule>>(text).expect("valid rules");
        let mut rules = read(include_str!("rules.json"));
        for own in read(include_str!("own.json")) {
            let Some(rule) = rules.iter_mut().find(|rule| rule.id == own.id) else {
                rules.push(own);
                continue;
            };
            rule.name = own.name;
            if !own.kind.is_empty() {
                rule.kind = own.kind;
            }
            for (system, names) in own.uses {
                rule.uses.entry(system).or_default().extend(names);
            }
            rule.files.extend(own.files);
            rule.code = own.code.or(rule.code.take());
        }
        for rule in &mut rules {
            rule.term = named(&rule.name);
        }
        rules
    })
}

/// The names and IDs of everything there are rules for.
pub(super) fn known() -> impl Iterator<Item = &'static str> {
    rules().iter().flat_map(|rule| [&*rule.name, &*rule.id])
}

/// These names, to find in a text.
pub(super) fn vocabulary() -> Vocabulary {
    let mut all = Vocabulary::default();
    // Written as two words, these are the same thing.
    let longer = "Drizzle ORM, Jupyter Notebook, Jupyter Notebooks, Neon DB, Convex DB, shadcn UI, \
        AI SDK, OpenAI Codex";
    known()
        .chain(longer.split(", "))
        .for_each(|name| all.add(name));
    all
}

/// The parts of a product that has several, such as "Vercel Functions".
pub(super) fn parts(id: &str) -> impl Iterator<Item = &'static str> {
    let rules = rules().iter().filter(move |rule| {
        let rest = rule.id.strip_prefix(id);
        rest.is_some_and(|rest| rest.starts_with('.')) && rule.id != "react.email"
    });
    rules.map(|rule| &*rule.name)
}

/// What sort of technology it is, such as `framework`.
pub(super) fn kind(name: &str) -> Option<&'static str> {
    let rule = rules().iter().find(|rule| rule.name == name);
    rule.map(|rule| rule.kind.as_str())
}

/// A technology that a project uses.
#[derive(Clone, Debug)]
pub(crate) struct Tech {
    pub id: &'static str,
    pub name: &'static str,
    /// How much the project is about it, about 1 for a framework.
    pub weight: f32,
    /// What says so, such as `react`, and the file it's in.
    pub what: String,
    pub file: String,
}

#[derive(Default, Debug)]
pub(crate) struct Stack {
    pub techs: Vec<Tech>,
    /// What the project asks its package managers for, with the file.
    pub uses: Vec<(Use, String)>,
}

fn fits(pattern: &str, name: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = name.strip_prefix(first) else {
        return false;
    };
    let mut last = None;
    for part in parts {
        last = Some(part);
        let Some(at) = rest.find(part) else {
            return false;
        };
        rest = &rest[at + part.len()..];
    }
    // What comes after the last star has to end the name.
    rest.is_empty() || last.is_some_and(|part| part.is_empty() || name.ends_with(part))
}

/// Folders with other people's code, or with what a tool made.
fn skipped(name: &str) -> bool {
    [
        "node_modules",
        "target",
        "dist",
        "build",
        "out",
        "vendor",
        "third_party",
        "venv",
        "env",
        "site",
        "site-packages",
        "__pycache__",
        "coverage",
        "pods",
        "obj",
        "deriveddata",
    ]
    .contains(&name)
        || name.starts_with('.') && name != ".github"
}

/// Names of folders that Git doesn't keep, from the project's main list.
fn ignored(folder: &Path) -> BTreeSet<String> {
    let text = crate::inventory::read_text(&folder.join(".gitignore")).unwrap_or_default();
    let lines = text.lines().map(str::trim);
    let lines = lines.filter(|line| !line.starts_with(['#', '!']));
    let names = lines.map(|line| line.trim_matches('/').to_lowercase());
    names
        .filter(|name| !name.is_empty() && !name.contains(['/', '*', '?', '[']))
        .collect()
}

#[derive(Default)]
struct Found {
    /// The first place of each file and folder, by its name in lowercase.
    names: BTreeMap<String, String>,
    /// Bytes of code, by how the name ends.
    code: BTreeMap<String, u64>,
    uses: Vec<(Use, String)>,
}

fn look(folder: &Path) -> Found {
    let mut found = Found::default();
    let ignored = ignored(folder);
    let (mut seen, mut opened) = (0, 0);
    let mut level = vec![String::new()];
    for depth in 0..=DEPTH {
        let mut next = vec![];
        for inside in level {
            let Ok(entries) = folder.join(&inside).read_dir() else {
                continue;
            };
            let mut entries = entries.flatten().collect::<Vec<_>>();
            entries.sort_by_key(|entry| entry.file_name());
            for entry in entries {
                seen += 1;
                if seen > FILES {
                    return found;
                }
                let name = entry.file_name().to_string_lossy().into_owned();
                let lower = name.to_lowercase();
                let path = match inside.is_empty() {
                    true => name,
                    false => format!("{inside}/{name}"),
                };
                // This doesn't follow links.
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if !kind.is_dir() && !kind.is_file() || ignored.contains(&lower) {
                    continue;
                }
                let first = !found.names.contains_key(&lower);
                if first {
                    found.names.insert(lower.clone(), path.clone());
                }
                if kind.is_dir() {
                    if depth < DEPTH && !skipped(&lower) {
                        next.push(path);
                    }
                    continue;
                }
                if let Some((_, ending)) = lower.rsplit_once('.')
                    && let Ok(meta) = entry.metadata()
                {
                    *found.code.entry(ending.into()).or_default() += meta.len().min(CODE);
                }
                if opened < READ
                    && let Some(format) = manifests::format(&lower, &inside)
                {
                    opened += 1;
                    let text = crate::inventory::read_text(&entry.path()).unwrap_or_default();
                    let uses = manifests::uses(format, &text);
                    found
                        .uses
                        .extend(uses.into_iter().map(|one| (one, path.clone())));
                }
            }
        }
        level = next;
    }
    found
}

/// Who a package on npm belongs to: `@prisma/client` is a part of Prisma.
fn scope(used: &Use) -> Option<String> {
    let inside = used.name.strip_prefix('@')?;
    (used.system == "npm").then(|| named(inside.split('/').next().unwrap_or(inside)))
}

/// How much a kind of technology says about the work on a project.
fn importance(kind: &str) -> f32 {
    match kind {
        "framework" | "ui_framework" => 1.2,
        "ci" | "linter" | "tool" | "collaboration" | "runtime" | "hosting" => 0.6,
        _ => 1.0,
    }
}

pub(crate) fn read(folder: &Path) -> Stack {
    let found = look(folder);
    let size = |rule: &Rule| -> u64 {
        let endings = rule.code.iter().flatten();
        endings.filter_map(|ending| found.code.get(ending)).sum()
    };
    let total = rules().iter().map(size).sum::<u64>().max(1);
    let scopes = found.uses.iter().map(|(one, _)| scope(one));
    let scopes = scopes.collect::<Vec<_>>();
    let deep = |file: &str| file.matches('/').count().min(3) as f32;
    let mut techs = vec![];
    for rule in rules() {
        let share = size(rule) as f32 / total as f32;
        let used = found.uses.iter().zip(&scopes).filter(|((one, _), scope)| {
            if scope.as_ref() == Some(&rule.term) {
                return true;
            }
            let names = rule.uses.get(one.system).into_iter().flatten();
            // Go puts the major version last.
            let name = match one.name.rsplit_once("/v") {
                Some((name, n)) if n.parse::<u32>().is_ok() => name,
                _ => &one.name,
            };
            names
                .into_iter()
                .any(|p| fits(p, name) || fits(p, &one.name))
        });
        // The file nearest to the top says the most.
        let used = used.min_by_key(|((one, file), _)| {
            let part = one.name.starts_with('@');
            (one.dev, file.matches('/').count(), part)
        });
        let used = used.map(|(used, _)| used);
        let file = rule.files.iter().find_map(|pattern| {
            let mut names = found.names.iter();
            match pattern.contains('*') {
                true => names.find(|(name, _)| fits(pattern, name)),
                false => found.names.get_key_value(pattern),
            }
            .map(|(_, path)| path)
        });
        let kind = importance(&rule.kind);
        let (weight, what, file) = if rule.kind == "language" {
            // Those of npm are for TypeScript too.
            let mut packages = found.uses.iter().map(|(one, _)| one.language());
            let packages = rule.id != "javascript" && packages.any(|id| id == rule.id);
            let near = file.is_some_and(|file| !file.contains('/'));
            let here = used.is_some() || packages || near;
            if share < SHARE && !(here && share > 0.03) {
                continue;
            }
            let percent = format!("{:.0}% of the code", share * 100.0);
            (0.6 + 0.4 * share, percent, String::new())
        } else if let Some((one, file)) = used {
            let kind = if one.dev { kind * 0.7 } else { kind };
            let name = one.name.rsplit("registry.terraform.io/").next();
            let name = name.unwrap_or(&one.name).to_owned();
            (kind * (1.0 - 0.08 * deep(file)), name, file.clone())
        } else if let Some(file) = file {
            (
                kind * (1.0 - 0.08 * deep(file)),
                String::new(),
                file.clone(),
            )
        } else {
            continue;
        };
        techs.push(Tech {
            id: &rule.id,
            name: &rule.name,
            weight,
            what,
            file,
        });
    }
    techs.sort_by(|a, b| b.weight.total_cmp(&a.weight).then(a.name.cmp(b.name)));
    Stack {
        techs,
        uses: found.uses,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Result;

    #[test]
    fn a_star_stands_for_anything() {
        for (pattern, name, expected) in [
            ("react", "react", true),
            ("react", "react-dom", false),
            ("@tauri-apps/*", "@tauri-apps/api", true),
            ("*.ipynb", "notes.ipynb", true),
            ("*.ipynb", "notes.ipynb.md", false),
            ("*redis*", "bitnami/redis-cluster", true),
            ("a-*-sdk", "a-b-sdk", true),
            ("a-*-sdk", "a-b-sdk-c", false),
        ] {
            assert_eq!(fits(pattern, name), expected, "{pattern} {name}");
        }
    }

    #[test]
    fn a_project_says_what_it_uses_in_its_files() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let write = |path: &str, text: &str| -> Result<()> {
            let path = temp.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap())?;
            Ok(std::fs::write(path, text)?)
        };
        write(
            "web/package.json",
            r#"{"dependencies":{"next":"16","@prisma/client":"7"},"devDependencies":{"vitest":"4"}}"#,
        )?;
        write("web/page.tsx", &"x".repeat(900))?;
        write(
            "api/pyproject.toml",
            "[project]\ndependencies = ['Django>=5', \"psycopg[binary]\"]",
        )?;
        write("api/app.py", &"x".repeat(900))?;
        write(
            "compose.yaml",
            "services:\n  a:\n    image: localhost:5000/redis:8\n",
        )?;
        write("infra/main.tf", "resource \"aws_s3_bucket\" \"a\" {}\n")?;
        write(".github/workflows/ci.yml", "- uses: docker/login-action@v3")?;
        write(
            "svc/go.mod",
            "require (\n\tgithub.com/stripe/stripe-go/v82 v82.0.0\n)",
        )?;
        // Nobody wrote these here.
        write(".gitignore", "/copies/\n")?;
        write("copies/package.json", r#"{"dependencies":{"vue":"3"}}"#)?;
        write(
            "node_modules/a/package.json",
            r#"{"dependencies":{"svelte":"5"}}"#,
        )?;
        let stack = read(temp.path());
        let names = stack.techs.iter().map(|t| t.name).collect::<BTreeSet<_>>();
        for name in [
            "Next.js",
            "Prisma",
            "Vitest",
            "TypeScript",
            "Python",
            "Django",
            "Postgres",
            "Redis",
            "AWS S3",
            "GitHub Actions",
            "Docker",
            "Stripe",
        ] {
            assert!(names.contains(name), "{name} in {names:?}");
        }
        assert!(!names.contains("Vue") && !names.contains("Svelte"));
        let next = stack.techs.iter().find(|t| t.name == "Next.js").unwrap();
        assert_eq!((&*next.what, &*next.file), ("next", "web/package.json"));
        Ok(())
    }
}
