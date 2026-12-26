//! The notes Claude Code keeps about a project, as a repository has them. Each
//! project has a folder named after the address of its own repository, so that
//! every computer finds the same one. A note goes with its line in the index.
//! Whatever else the index says is a resource of its own.
use super::{
    files, git,
    here::Edits,
    setup::{Key, Setup, key, parts},
    text,
};
use crate::{
    State,
    library::checkout,
    memory::{INDEX, Store, index},
    package::contents::Contents,
};
use anyhow::Result;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

pub(super) const KIND: &str = "Note";
/// The folder for all of them in the repository.
pub(super) const FOLDER: &str = "memory";

/// The project a note belongs to, and the note's file.
pub(super) fn place(key: &Key) -> Option<(&str, &str)> {
    let (kind, name) = parts(key);
    name.rsplit_once('/').filter(|_| kind == KIND)
}

/// What people call it, as `rigrune memory` does.
pub(super) fn title(project: &str, file: &str) -> String {
    let name = project.rsplit('/').next().unwrap_or(project);
    let file = file.strip_suffix(".md").filter(|_| file != INDEX);
    format!("{name}/{}", file.unwrap_or(INDEX))
}

/// Whether a name can be a folder or a file on every computer.
fn plain(name: &str) -> bool {
    name.len() <= 200
        && !name.trim_matches(['.', ' ']).is_empty()
        && !name.eq_ignore_ascii_case(".git")
        && !name.contains(['/', '\\', ':'])
        && !name.chars().any(char::is_control)
}

/// Whether the repository can have this file as a note.
pub(super) fn valid(project: &str, file: &str) -> bool {
    project.split('/').all(plain) && plain(file) && !file.starts_with('.') && file.ends_with(".md")
}

/// What an index says apart from its lines for notes, also for ones that are
/// gone. Empty when that is only headings, which every computer can have its
/// own of. `names` has notes in folders inside.
fn rest<'a>(index: &str, names: impl IntoIterator<Item = &'a String>) -> String {
    let lines = index.lines().filter_map(index::line).map(|line| line.file);
    let notes = lines.filter(|file| file.ends_with(".md") && !file.contains('/'));
    let mut left = index.to_owned();
    for name in notes {
        left = index::without(&left, name);
    }
    for name in names {
        left = index::without(&left, name);
    }
    let rows = left.lines().map(str::trim_end).collect::<Vec<_>>();
    match rows.iter().any(|r| !r.is_empty() && !r.starts_with('#')) {
        true => rows.join("\n").trim().to_owned(),
        false => String::new(),
    }
}

/// What a folder of notes holds, by file.
type Units = BTreeMap<String, Contents>;

/// Take a folder apart. `others` are notes in it that don't sync.
pub(super) fn units<'a>(
    index: &str,
    files: &BTreeMap<String, String>,
    others: impl IntoIterator<Item = &'a String>,
) -> Units {
    let mut units = Units::new();
    for (name, text) in files {
        let mut contents = Contents::from([(String::new(), text.clone().into_bytes())]);
        if let Some(item) = index::item(index, name) {
            contents.insert(INDEX.into(), index[item].trim_end().into());
        }
        units.insert(name.clone(), contents);
    }
    let rest = rest(index, others);
    if !rest.is_empty() {
        let contents = Contents::from([(String::new(), rest.into_bytes())]);
        units.insert(INDEX.into(), contents);
    }
    units
}

/// The notes of one project in a setup, by file.
pub(super) fn of(setup: &Setup, project: &str) -> Units {
    let start = key(KIND, &format!("{project}/"));
    let keys = setup.resources.range(start.clone()..);
    keys.take_while(|(key, _)| key.starts_with(&start))
        .filter(|(key, _)| place(key).is_some_and(|(at, _)| at == project))
        .map(|(key, contents)| (key[start.len()..].to_owned(), files::plain(contents)))
        .collect()
}

/// Put an index together from the lines notes should have there, by file, and
/// what else it should say. It keeps the arrangement of the first template that
/// says the same.
fn assemble(templates: &[&str], lines: &BTreeMap<String, Option<String>>, says: &str) -> String {
    let mut templates = templates.iter();
    let same = templates.find(|index| rest(index, lines.keys()) == says);
    let mut index = match same {
        Some(index) => (*index).to_owned(),
        None if says.is_empty() => String::new(),
        None => format!("{says}\n"),
    };
    for (name, line) in lines {
        let now = index::item(&index, name).map(|item| index[item].trim_end().to_owned());
        index = match line {
            _ if now == *line => continue,
            Some(line) => index::with(&index, name, line),
            None => index::without(&index, name),
        };
    }
    index
}

fn part(contents: Option<&Contents>, name: &str) -> Option<String> {
    contents?.get(name).and_then(|bytes| text(bytes))
}

/// A folder of notes on this computer.
pub(super) struct Folder {
    path: PathBuf,
    index: Option<String>,
    files: BTreeMap<String, String>,
    /// Notes in folders inside, which stay here.
    inside: BTreeSet<String>,
}

impl Folder {
    pub fn units(&self) -> Units {
        let index = self.index.as_deref().unwrap_or_default();
        units(index, &self.files, &self.inside)
    }

    pub fn at(&self, file: &str) -> PathBuf {
        self.path.join(file)
    }
}

/// This computer's notes, by project.
#[derive(Default)]
pub(super) struct Notes {
    /// Two clones of a repository have a folder each.
    pub folders: BTreeMap<String, Vec<Folder>>,
    /// What takes no part, in words.
    pub apart: Vec<String>,
}

/// "a", "a and b" or "a, b and 3 more".
fn named(names: &[String]) -> String {
    match names {
        [first @ .., last] if !first.is_empty() && names.len() <= 4 => {
            format!("{} and {last}", first.join(", "))
        }
        [a, b, c, rest @ ..] if !rest.is_empty() => {
            format!("{a}, {b}, {c} and {} more", rest.len())
        }
        names => names.concat(),
    }
}

impl Notes {
    pub fn read(home: &Path, state: &State) -> Self {
        let store = Store::read(home, &state.catalog);
        let mut notes = Self::default();
        if store.single {
            let why = "Claude Code keeps the notes of all projects in one folder here, so none of them sync";
            notes.apart.push(why.into());
            return notes;
        }
        // Many projects are in one repository, and it has one address.
        let mut addresses = BTreeMap::new();
        let mut project = |path: &Path| {
            let (root, inside) = checkout::find(home, path)?;
            let address = addresses.entry(root.clone());
            let address = address.or_insert_with(|| git::identity(&git::origin(&root)?));
            let mut id = address.clone()?;
            for name in &inside {
                id = format!("{id}/{}", name.to_str()?);
            }
            id.split('/').all(plain).then_some(id)
        };
        let (mut gone, mut alone, mut inside, mut links) = (vec![], vec![], vec![], vec![]);
        let mut seen = BTreeSet::new();
        for folder in &store.folders {
            let Some(path) = folder.project.as_ref().filter(|_| !folder.gone()) else {
                gone.push(folder.name.clone());
                continue;
            };
            seen.insert(checkout::main(home, path));
            let Some(id) = project(path) else {
                alone.push(folder.name.clone());
                continue;
            };
            // An edit has to keep the kind of file that is there.
            let index = folder.index.as_ref();
            if index.is_some_and(|note| crate::mcp::own_file(&note.file).is_err()) {
                links.push(folder.name.clone());
                continue;
            }
            let (own, others) = folder
                .notes
                .iter()
                .partition::<Vec<_>, _>(|note| plain(&note.name));
            let others = others.iter().map(|note| note.name.clone());
            let others = others.collect::<BTreeSet<_>>();
            inside.extend(others.iter().map(|file| title(&id, file)));
            notes.folders.entry(id).or_default().push(Folder {
                path: folder
                    .path
                    .canonicalize()
                    .unwrap_or_else(|_| folder.path.clone()),
                index: index.map(|note| note.text.clone()),
                files: own
                    .iter()
                    .map(|note| (note.name.clone(), note.text.clone()))
                    .collect(),
                inside: others,
            });
        }
        // Projects that have no notes here yet.
        for path in &store.known {
            let path = checkout::main(home, path);
            if !path.is_dir() || !seen.insert(path.clone()) {
                continue;
            }
            // Claude Code keeps one folder for a whole repository.
            let root = checkout::find(home, &path).is_some_and(|(root, _)| root == path);
            if let Some(id) = project(&path).filter(|id| root && !notes.folders.contains_key(id))
                && let Some(at) = Store::place(home, &state.catalog, &path)
            {
                let folder = Folder {
                    path: at,
                    index: None,
                    files: BTreeMap::new(),
                    inside: BTreeSet::new(),
                };
                notes.folders.insert(id, vec![folder]);
            }
        }
        let stay = "stay on this computer";
        for (names, why) in [
            (
                alone,
                "Without a Git remote, nothing tells other computers which project they belong to",
            ),
            (gone, "RigRune can't find the project"),
            (
                links,
                "RigRune doesn't edit MEMORY.md there, because it's a link or has special permissions",
            ),
        ] {
            if !names.is_empty() {
                let line = format!("The notes of {} {stay}. {why}", named(&names));
                notes.apart.push(line);
            }
        }
        if !inside.is_empty() {
            let line = format!("Notes inside other folders {stay}: {}", named(&inside));
            notes.apart.push(line);
        }
        notes
    }

    /// Whether this computer has the project of a note. True for anything else.
    pub fn takes(&self, key: &Key) -> bool {
        parts(key).0 != KIND || place(key).is_some_and(|(id, _)| self.folders.contains_key(id))
    }

    /// Whether there is anything to compare. Someone who deletes one note
    /// leaves an index. A folder without anything was never there, or got lost
    /// with the rest of Claude Code's files.
    pub fn started(&self, project: &str) -> bool {
        let folders = self.folders.get(project).into_iter().flatten();
        folders
            .into_iter()
            .any(|folder| folder.index.is_some() || !folder.files.is_empty())
    }

    /// Say which projects in the repository this computer doesn't have.
    pub fn wait<'a>(&mut self, keys: impl Iterator<Item = &'a Key>) {
        let away = keys.filter(|key| !self.takes(key));
        let names = away.filter_map(|key| {
            let project = place(key)?.0;
            Some(project.split_once('/').map_or(project, |(_, name)| name))
        });
        let names = names.collect::<BTreeSet<_>>();
        if !names.is_empty() {
            let names = names.into_iter().map(str::to_owned).collect::<Vec<_>>();
            self.apart.push(format!(
                "The notes of {} wait in the repository until this computer has {}",
                named(&names),
                if names.len() == 1 {
                    "that project"
                } else {
                    "those projects"
                }
            ));
        }
    }

    /// The index the repository should have for a project.
    pub fn index(&self, project: &str, theirs: Option<&str>, now: &Setup, next: &Setup) -> String {
        let wanted = of(next, project);
        let folders = self.folders.get(project).into_iter().flatten();
        let mut templates = Vec::from_iter(theirs);
        // A line for a note that stays here has no place there.
        let mut lines = BTreeMap::new();
        for folder in folders {
            templates.extend(folder.index.as_deref());
            let names = folder.files.keys().chain(&folder.inside);
            lines.extend(names.map(|name| (name.clone(), None)));
        }
        lines.extend(of(now, project).into_keys().map(|name| (name, None)));
        lines.extend(wanted.iter().map(|(name, note)| {
            let line = part(Some(note), INDEX);
            (name.clone(), line)
        }));
        lines.remove(INDEX);
        let says = part(wanted.get(INDEX), "").unwrap_or_default();
        assemble(&templates, &lines, &says)
    }

    /// Bring this computer's folders from `now` to `next`.
    pub fn update(
        &self,
        now: &Setup,
        next: &Setup,
        held: &BTreeMap<Key, String>,
        theirs: &BTreeMap<String, String>,
        edits: &mut Edits,
    ) -> Result<()> {
        for (project, folders) in &self.folders {
            let (before, after) = (of(now, project), of(next, project));
            for folder in folders {
                let own = folder.units();
                let mut wanted = own.clone();
                for file in before.keys().chain(after.keys()) {
                    let (old, new) = (before.get(file), after.get(file));
                    if old == new || held.contains_key(&key(KIND, &format!("{project}/{file}"))) {
                        continue;
                    }
                    match new {
                        None => _ = wanted.remove(file),
                        // Another clone of the project may not have this one.
                        Some(new) if own.contains_key(file) || old.is_none() => {
                            wanted.insert(file.clone(), new.clone());
                        }
                        Some(_) => (),
                    }
                }
                if wanted == own {
                    continue;
                }
                let index = folder.index.as_deref().unwrap_or_default();
                let mut lines = BTreeMap::new();
                for file in own.keys().chain(wanted.keys()).filter(|f| *f != INDEX) {
                    let (old, new) = (part(own.get(file), ""), part(wanted.get(file), ""));
                    if old != new {
                        edits.put(folder.at(file), new.map(String::into_bytes))?;
                    }
                    lines.insert(file.clone(), part(wanted.get(file), INDEX));
                }
                for file in &folder.inside {
                    let line = index::item(index, file).map(|at| index[at].trim_end().to_owned());
                    lines.insert(file.clone(), line);
                }
                let says = part(wanted.get(INDEX), "").unwrap_or_default();
                let mut templates = vec![index];
                templates.extend(theirs.get(project).map(String::as_str));
                let new = assemble(&templates, &lines, &says);
                if new != index {
                    edits.put(folder.at(INDEX), Some(new.into_bytes()))?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_index_comes_apart_and_goes_together_again() {
        let index = "# Shop\n\nBuild with make.\n\n## Work\n- [A](a.md) — one\n  and more\n- [B](b.md)\n\n## Ports\n- [C](c.md) — 3000\n";
        let files = ["a.md", "b.md", "c.md"].map(|name| (name.to_owned(), format!("{name}\n")));
        let files = BTreeMap::from(files);
        let units = units(index, &files, []);
        assert_eq!(
            part(units.get("a.md"), INDEX).as_deref(),
            Some("- [A](a.md) — one\n  and more")
        );
        let says = part(units.get(INDEX), "").unwrap();
        assert_eq!(says, "# Shop\n\nBuild with make.\n\n## Work\n\n## Ports");
        let line = |name: &str| part(units.get(name), INDEX);
        let mut lines = files.keys().map(|n| (n.clone(), line(n))).collect();
        assert_eq!(assemble(&[index], &lines, &says), index);
        // Every line keeps its place, and a new one goes last.
        lines.insert("b.md".into(), None);
        lines.insert("c.md".into(), Some("- [C](c.md) — 4000".into()));
        lines.insert("d.md".into(), Some("- [D](d.md)".into()));
        assert_eq!(
            assemble(&["Other words.\n", index], &lines, &says),
            index.replace("- [B](b.md)\n", "").replace("3000", "4000") + "- [D](d.md)\n"
        );
        // Without an arrangement to follow, nothing is lost either.
        assert_eq!(
            assemble(&[], &lines, "Use tabs."),
            "Use tabs.\n- [A](a.md) — one\n  and more\n- [C](c.md) — 4000\n- [D](d.md)\n"
        );
        // Headings alone are no reason to ask which side to keep.
        assert_eq!(rest("# Notes\n\n- [A](a.md)\n", []), "");
    }
}
