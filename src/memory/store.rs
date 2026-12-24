//! Where Claude Code keeps its notes, and which project each folder is for.
use super::{INDEX, index};
use crate::{
    Catalog,
    deploy::hash,
    inventory::{parse_config, read_settings},
    native::translate::frontmatter,
};
use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

/// Notes to read from one folder, and how far in to look for them.
const NOTES: usize = 1000;
const DEPTH: usize = 3;
/// Claude Code cuts a longer folder name here and adds a hash.
const NAME: usize = 200;

pub struct Note {
    /// Its path inside the folder.
    pub name: String,
    pub file: PathBuf,
    pub title: String,
    pub about: String,
    /// What Claude Code calls its type, such as feedback.
    pub kind: Option<String>,
    pub text: String,
    /// When the file last changed.
    pub changed: Option<u64>,
}

/// The notes of one project.
pub struct Folder {
    pub path: PathBuf,
    pub name: String,
    /// None for a folder that every project uses, or whose project RigRune
    /// can't tell.
    pub project: Option<PathBuf>,
    pub index: Option<Note>,
    pub notes: Vec<Note>,
}

#[derive(Default)]
pub struct Store {
    pub folders: Vec<Folder>,
    /// Files and folders that can't be read, with the reason.
    pub problems: Vec<String>,
    /// Whether Claude Code's settings turn its notes off.
    pub off: bool,
    /// Projects that RigRune or Claude Code knows, with or without notes.
    pub known: Vec<PathBuf>,
    /// Whether one folder has the notes of every project.
    pub single: bool,
}

/// `commit-rules.md` as a title, for a note that has none.
fn titled(name: &str) -> String {
    let stem = name.rsplit('/').next().unwrap_or(name);
    let stem = stem.strip_suffix(".md").unwrap_or(stem);
    let words = stem.replace(['-', '_'], " ");
    let mut letters = words.trim().chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => name.to_owned(),
    }
}

/// What the lines at the top of a note say, such as its description.
pub fn field(text: &str, key: &str) -> Option<String> {
    let (fields, _) = frontmatter(text).unwrap_or_default();
    let value = fields.get(key).or_else(|| fields.get("metadata")?.get(key));
    let words = value?.as_str()?.split_whitespace().collect::<Vec<_>>();
    Some(words.join(" ")).filter(|text| !text.is_empty())
}

impl Note {
    fn read(folder: &Path, name: String, index: &str) -> Result<Self> {
        let file = folder.join(&name);
        let text = read_settings(&file)?;
        let field = |key: &str| field(&text, key);
        let mut lines = index.lines().filter_map(index::line);
        let line = lines.find(|line| line.file == name);
        let listed = line.as_ref().map(|l| l.title).filter(|t| !t.is_empty());
        let changed = fs::metadata(&file).and_then(|meta| meta.modified()).ok();
        Ok(Self {
            title: listed.map_or_else(
                || titled(&field("name").unwrap_or_else(|| name.clone())),
                str::to_owned,
            ),
            about: field("description")
                .or_else(|| line.map(|l| l.about.to_owned()))
                .unwrap_or_default(),
            kind: field("type"),
            changed: changed
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|time| time.as_secs()),
            name,
            file,
            text,
        })
    }

    pub fn revision(&self) -> String {
        hash(&self.text)
    }

    /// Its line in the index.
    pub fn line(&self) -> String {
        let title = self.title.replace(['[', ']'], "");
        let link = format!("- [{title}]({})", self.name);
        match &*self.about {
            "" => link,
            about => format!("{link} — {about}"),
        }
    }

    /// Its text as a section for an instruction file.
    pub fn instruction(&self) -> String {
        let body = frontmatter(&self.text).map_or(&*self.text, |(_, body)| body);
        // Links between notes lead nowhere from there.
        let rows = body.lines().filter(|row| {
            let links = row.trim_start().starts_with("Related") && row.contains("[[");
            !links
        });
        let body = rows.collect::<Vec<_>>().join("\n");
        let body = body.replace("[[", "").replace("]]", "");
        let body = match body.trim() {
            "" => &self.about,
            body => body,
        };
        if body.starts_with('#') {
            return body.to_owned();
        }
        format!("## {}\n\n{body}", self.title)
    }
}

impl Folder {
    fn read(path: PathBuf, name: String, project: Option<PathBuf>, store: &mut Store) {
        let mut names = vec![];
        list(&path, "", DEPTH, &mut names);
        names.sort();
        let mut folder = Self {
            index: None,
            notes: vec![],
            path,
            name,
            project,
        };
        let at = names.iter().position(|name| name == INDEX);
        let mut read = |name: String, index: &str| {
            let note = Note::read(&folder.path, name.clone(), index);
            let place = folder.path.join(name);
            note.map_err(|e| store.problems.push(format!("{} · {e:#}", place.display())))
                .ok()
        };
        folder.index = at.and_then(|at| read(names.remove(at), ""));
        let index = folder.index.as_ref().map_or("", |note| &note.text);
        let notes = names.into_iter().filter_map(|name| read(name, index));
        folder.notes = notes.collect();
        if folder.index.is_some() || !folder.notes.is_empty() {
            store.folders.push(folder);
        }
    }

    /// Whether the project's own folder is gone.
    pub fn gone(&self) -> bool {
        self.project.as_ref().is_some_and(|path| !path.is_dir())
    }

    pub fn shown(&self) -> Value {
        let text = self.index.as_ref().map_or("", |index| &index.text);
        let read = index::read(text);
        let lists = |text: &str, name: &str| {
            text.lines()
                .filter_map(index::line)
                .any(|line| line.file == name)
                // Some name their files in a sentence.
                || text.contains(&format!("]({name})"))
        };
        let shown = |note: &Note| {
            json!({
                "file": note.file,
                "name": note.name,
                "title": note.title,
                "about": note.about,
                "type": note.kind,
                "text": note.text,
                "revision": note.revision(),
                "changed": note.changed,
                "instruction": note.instruction(),
                // Whether Claude Code learns about it when a session starts.
                "listed": match lists(read, &note.name) {
                    true => "read",
                    false if lists(text, &note.name) => "cut",
                    false => "missing",
                },
            })
        };
        json!({
            "path": self.path,
            "name": self.name,
            "project": self.project,
            "gone": self.gone(),
            "index": self.index.as_ref().map(|index| json!({
                "file": index.file,
                "text": index.text,
                "revision": index.revision(),
                "changed": index.changed,
                "lines": text.lines().count(),
                "bytes": text.len(),
                // Nothing after this many lines is read.
                "read": (read.len() < text.len()).then(|| read.lines().count()),
            })),
            "notes": self.notes.iter().map(shown).collect::<Vec<_>>(),
        })
    }
}

fn list(folder: &Path, inside: &str, depth: usize, names: &mut Vec<String>) {
    for entry in folder.read_dir().into_iter().flatten().flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str().filter(|name| !name.starts_with('.')) else {
            continue;
        };
        let path = entry.path();
        let name = format!("{inside}{name}");
        if names.len() >= NOTES {
            return;
        }
        // Notes can be links, but folders inside aren't followed.
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            if depth > 1 {
                list(&path, &format!("{name}/"), depth - 1, names);
            }
        } else if name.ends_with(".md") {
            names.push(name);
        }
    }
}

/// A path as Claude Code names its folder for that project.
pub fn encoded(path: &str) -> String {
    let dashes = |c: char| "-".repeat(c.len_utf16());
    path.chars()
        .map(|c| match c.is_ascii_alphanumeric() {
            true => c.to_string(),
            false => dashes(c),
        })
        .collect()
}

fn is_for(folder: &str, path: &Path) -> bool {
    let name = encoded(&path.to_string_lossy());
    match name.len() > NAME {
        true => {
            folder.len() > NAME && folder.is_char_boundary(NAME) && folder[..NAME] == name[..NAME]
        }
        false => folder == name,
    }
}

/// The folder below `at` whose encoded path is `rest`.
fn find(at: &Path, rest: &str) -> Option<PathBuf> {
    let entries = at.read_dir().into_iter().flatten().flatten();
    entries.into_iter().find_map(|entry| {
        let name = encoded(entry.file_name().to_str()?);
        let rest = rest.strip_prefix(&name)?;
        let path = entry.path();
        if rest.is_empty() {
            return path.is_dir().then_some(path);
        }
        find(&path, rest.strip_prefix('-')?)
    })
}

/// The project a folder of Claude Code's is for. `known` has the projects it
/// lists itself, also ones that are gone.
fn project(folder: &str, known: &[PathBuf]) -> Option<PathBuf> {
    let listed = known.iter().filter(|path| is_for(folder, path));
    let listed = listed.collect::<Vec<_>>();
    let there = listed.iter().find(|path| path.is_dir());
    there
        .map(|path| path.to_path_buf())
        .or_else(|| find(Path::new("/"), folder.strip_prefix('-')?))
        .or_else(|| listed.first().map(|path| path.to_path_buf()))
}

/// A folder someone chose for the notes in a settings file.
fn chosen(home: &Path, settings: &Path) -> Option<PathBuf> {
    let settings = parse_config(settings).ok()?;
    let path = settings["autoMemoryDirectory"].as_str()?;
    let path = match path.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => PathBuf::from(path),
    };
    path.is_absolute().then_some(path)
}

impl Store {
    pub fn read(home: &Path, catalog: &Catalog) -> Self {
        let mut store = Self::default();
        let claude = catalog.resolve_path(home, false, ".claude");
        let settings = claude.join("settings.json");
        store.off = parse_config(&settings).is_ok_and(|s| s["autoMemoryEnabled"] == false);
        let listed = parse_config(&catalog.at_home(home, ".claude.json")).unwrap_or_default();
        let listed = listed["projects"].as_object().into_iter().flatten();
        let mut known = catalog.projects.iter().cloned().collect::<Vec<_>>();
        known.extend(listed.map(|(path, _)| PathBuf::from(path)));
        if let Some(path) = chosen(home, &settings) {
            store.single = true;
            Folder::read(path, "All projects".into(), None, &mut store);
        }
        for path in &catalog.projects {
            let settings = ["settings.local.json", "settings.json"];
            let own = settings.map(|name| path.join(".claude").join(name));
            if let Some(notes) = own.iter().find_map(|file| chosen(home, file))
                && !store.folders.iter().any(|folder| folder.path == notes)
            {
                Folder::read(notes, name(path), Some(path.clone()), &mut store);
            }
        }
        let folders = claude.join("projects");
        let folders = folders.read_dir().into_iter().flatten().flatten();
        for folder in folders {
            let path = folder.path().join("memory");
            let folder = folder.file_name();
            let Some(folder) = folder.to_str().filter(|_| path.is_dir()) else {
                continue;
            };
            let project = project(folder, &known);
            let name = match &project {
                Some(path) => name(path),
                None => {
                    let above = encoded(&home.to_string_lossy());
                    let short = folder.strip_prefix(&above).unwrap_or(folder);
                    short.trim_start_matches('-').to_owned()
                }
            };
            Folder::read(path, name, project, &mut store);
        }
        store.known = known;
        store.folders.sort_by_cached_key(|folder| {
            (
                folder.gone(),
                folder.name.to_lowercase(),
                folder.path.clone(),
            )
        });
        store
    }

    /// Where Claude Code would keep the notes of this project. None when the
    /// path is so long that it adds something to the name.
    pub fn place(home: &Path, catalog: &Catalog, project: &Path) -> Option<PathBuf> {
        let name = encoded(&project.to_string_lossy());
        let folders = catalog.resolve_path(home, false, ".claude/projects");
        (name.len() <= NAME).then(|| folders.join(name).join("memory"))
    }

    /// The note in this file, or the index, and the folder it's in.
    pub fn note(&self, file: &Path) -> Result<(&Folder, &Note)> {
        self.folders
            .iter()
            .find_map(|folder| {
                let mut notes = folder.notes.iter().chain(&folder.index);
                Some((folder, notes.find(|note| note.file == file)?))
            })
            .with_context(|| format!("There is no note at {}", file.display()))
    }
}

fn name(project: &Path) -> String {
    let name = project.file_name().unwrap_or(project.as_os_str());
    name.to_string_lossy().into_owned()
}
