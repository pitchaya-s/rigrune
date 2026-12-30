//! Keep what RigRune puts into a project out of Git, only on this machine.
//! Git reads `info/exclude` in a repository's own folder like a `.gitignore`,
//! and never commits it. RigRune keeps a few marked lines there that name
//! exactly what it deployed, and takes them out along with a deployment.
use super::{Assignment, Operation, Owned};
use crate::{Catalog, State, inventory::links, inventory::read_text, system};
use anyhow::{Context, Result, ensure};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsStr,
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const START: &str = "# Deployed by RigRune, which keeps these lines up to date.";
const END: &str = "# End of what RigRune deployed.";

/// The checkout a folder is in, and the file that hides things in it. All
/// worktrees of a repository share that file.
struct Repository {
    root: PathBuf,
    exclude: PathBuf,
}

impl Repository {
    fn find(folder: &Path) -> Option<Self> {
        let root = folder.ancestors().find(|path| path.join(".git").exists())?;
        let mut git = root.join(".git");
        if git.is_file() {
            // A worktree or a submodule names the folder that Git uses for it.
            git = root.join(read_text(&git).ok()?.trim().strip_prefix("gitdir:")?.trim());
        }
        if let Ok(shared) = read_text(&git.join("commondir")) {
            git = git.join(shared.trim());
        }
        let git = git.canonicalize().ok()?;
        git.join("HEAD").exists().then(|| Self {
            root: root.to_owned(),
            exclude: git.join("info/exclude"),
        })
    }

    /// The line that hides this path and nothing else.
    fn line(&self, catalog: &Catalog, path: &Path) -> Option<String> {
        let path = links::place(catalog, path);
        let mut line = String::from("/");
        for c in path.strip_prefix(&self.root).ok()?.to_str()?.chars() {
            match c {
                '\n' | '\r' => return None,
                '\\' | '*' | '?' | '[' | ' ' => line.extend(['\\', c]),
                c => line.push(c),
            }
        }
        Some(line)
    }

    /// Which of these Git shows whatever is hidden, and why.
    fn shown<'a>(&self, paths: &'a BTreeSet<PathBuf>) -> BTreeMap<&'a Path, &'static str> {
        let inside: Vec<_> = paths
            .iter()
            .filter_map(|path| Some((&**path, path.strip_prefix(&self.root).ok()?)))
            .collect();
        if inside.is_empty() {
            return BTreeMap::new();
        }
        let names = || inside.iter().map(|(_, rel)| rel.as_os_str());
        let tracked = self.git(&["--literal-pathspecs", "ls-files", "--"], names());
        let rules = self.git(&["check-ignore", "--no-index", "-v", "--"], names());
        // A `.gitignore` counts for more than what RigRune hides, and can ask
        // for a file. Each line is `file:line:!pattern`, a tab and the path.
        let kept: Vec<_> = rules
            .lines()
            .filter_map(|line| line.rsplit_once('\t'))
            .filter(|(rule, _)| rule.contains(":!"))
            .map(|(_, path)| path)
            .collect();
        let why = |rel: &Path| {
            if tracked.lines().any(|name| Path::new(name).starts_with(rel)) {
                Some("is part of the repository")
            } else {
                let kept = kept.iter().any(|name| Path::new(name) == rel);
                kept.then_some("has a rule in .gitignore that keeps it visible")
            }
        };
        let shown = inside.iter();
        shown
            .filter_map(|(path, rel)| Some((*path, why(rel)?)))
            .collect()
    }

    /// What Git says about these paths, or nothing when it can't.
    fn git<'a>(&self, args: &[&str], paths: impl Iterator<Item = &'a OsStr>) -> String {
        let mut git = Command::new(system::tool("git"));
        for name in crate::library::sync::OUTSIDE {
            git.env_remove(name);
        }
        let out = git
            .arg("-C")
            .arg(&self.root)
            .args(["-c", "core.fsmonitor=false", "-c", "core.quotePath=false"])
            .args(args)
            .args(paths)
            .stdin(Stdio::null())
            .output();
        let out = out.map(|out| out.stdout).unwrap_or_default();
        String::from_utf8_lossy(&out).into_owned()
    }
}

const HIDDEN: &str = "Hidden from Git";
const SHOWN: &str = "Shown in Git";

pub(super) fn is_note(line: &str) -> bool {
    line.starts_with(HIDDEN) || line.starts_with(SHOWN)
}

/// What a review says about the files these operations leave in a project.
pub(super) fn notes(state: &State, base: &Path, operations: &[Operation]) -> Vec<String> {
    let Some(repository) = Repository::find(base) else {
        return vec![];
    };
    // Files RigRune makes, and all that it changes.
    let mut made_here = BTreeSet::new();
    let mut touched = BTreeSet::new();
    for mut operation in operations {
        while let Operation::Replace(_, next) | Operation::Rebase(_, next) = operation {
            operation = next;
        }
        let whole = match operation {
            Operation::Link(..) | Operation::Adopt(..) | Operation::Copy { .. } => true,
            Operation::Remember(_, receipt) => made(receipt),
            Operation::Write { body: None, .. } => continue,
            Operation::Write { after, .. } => after.as_ref().is_some_and(made),
            _ => continue,
        };
        let path = links::place(&state.catalog, operation.destination());
        if path.starts_with(&repository.root) {
            if whole {
                made_here.insert(path.clone());
            }
            touched.insert(path);
        }
    }
    let shown = repository.shown(&touched);
    let mut notes: Vec<_> = shown
        .iter()
        .map(|(path, why)| format!("{SHOWN} · {} {why}", path.display()))
        .collect();
    if made_here.iter().all(|path| shown.contains_key(&**path)) {
        return notes;
    }
    notes.push(if writable(&repository.exclude) {
        format!(
            "{HIDDEN} · Only this computer ignores what this adds to {}",
            base.display()
        )
    } else {
        format!(
            "{SHOWN} · RigRune can't change {}, so nothing is hidden",
            repository.exclude.display()
        )
    });
    notes
}

/// Whether RigRune made the whole file. One that it only added to belongs to
/// someone else, who may want to commit it.
fn made(receipt: &Owned) -> bool {
    match receipt {
        Owned::Link(_) | Owned::Copy { .. } | Owned::Document(_) | Owned::Folder(_) => true,
        Owned::Patch { created, .. } | Owned::Hooks { created, .. } => *created,
        Owned::Native { .. } => false,
    }
}

/// The lines each repository needs now.
fn lines(state: &State) -> BTreeMap<PathBuf, BTreeSet<String>> {
    let mut lines = BTreeMap::<PathBuf, BTreeSet<String>>::new();
    let catalog = &state.catalog;
    if catalog.hide_from_git == Some(false) {
        return lines;
    }
    // Copies can be for committing. A link out of the project never is, such
    // as one from before someone chose copies.
    let hides = |path: &&PathBuf| match state.owned.get(*path) {
        Some(Owned::Link(to)) if to.is_absolute() => true,
        Some(receipt) => catalog.hides_from_git() && made(receipt),
        None => false,
    };
    for Assignment { target, claims, .. } in &state.assignments {
        let Some(repository) = target.project.as_deref().and_then(Repository::find) else {
            continue;
        };
        let made = claims
            .keys()
            .filter(hides)
            .filter_map(|path| repository.line(catalog, path))
            .collect::<Vec<_>>();
        lines.entry(repository.exclude).or_default().extend(made);
    }
    lines
}

/// Bring every repository in line with what is deployed now. What Git shows is
/// a convenience, so a file that can't be changed never stops a deployment.
/// The review said so before.
pub(crate) fn sync(state: &mut State) {
    if state.journal.pending() {
        return;
    }
    let lines = lines(state);
    // Only these, as another library can have lines in other repositories.
    let mut files = std::mem::take(&mut state.hidden);
    files.extend(lines.keys().cloned());
    let none = BTreeSet::new();
    for file in files {
        let lines = lines.get(&file).unwrap_or(&none);
        // Try again later to take out what couldn't be taken out now.
        if write(&file, lines).is_err() || !lines.is_empty() {
            state.hidden.insert(file);
        }
    }
}

/// Refuse a link, as a project may come from someone else.
fn read(file: &Path) -> Result<Option<Vec<u8>>> {
    match fs::symlink_metadata(file) {
        Ok(meta) => {
            ensure!(meta.is_file(), "{} is not a file", file.display());
            Ok(Some(fs::read(file)?))
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// Whether `sync` could change this file.
fn writable(file: &Path) -> bool {
    use rustix::fs::{Access, access};
    let folder = file.ancestors().skip(1).find(|folder| folder.is_dir());
    read(file).is_ok()
        && folder.is_some_and(|folder| access(folder, Access::WRITE_OK | Access::EXEC_OK).is_ok())
}

fn write(file: &Path, lines: &BTreeSet<String>) -> Result<()> {
    let before = read(file)?;
    let old = before.as_deref().unwrap_or_default();
    let mut new = without(old);
    if !lines.is_empty() {
        if !new.is_empty() && !new.ends_with(b"\n") {
            new.push(b'\n');
        }
        let lines = lines.iter().map(String::as_str);
        for line in [START].into_iter().chain(lines).chain([END]) {
            new.extend_from_slice(line.as_bytes());
            new.push(b'\n');
        }
    }
    if new == old {
        return Ok(());
    }
    // Nothing was there before RigRune.
    if new.is_empty() {
        return Ok(fs::remove_file(file)?);
    }
    let folder = file.parent().context("Invalid path")?;
    fs::create_dir_all(folder)?;
    let mut next = tempfile::NamedTempFile::new_in(folder)?;
    next.write_all(&new)?;
    let mode = std::os::unix::fs::PermissionsExt::from_mode(0o644);
    next.as_file().set_permissions(match before {
        Some(_) => fs::metadata(file)?.permissions(),
        None => mode,
    })?;
    next.persist(file)?;
    Ok(())
}

/// The file without RigRune's lines.
fn without(text: &[u8]) -> Vec<u8> {
    let mut rest = vec![];
    let mut ours = false;
    for line in text.split_inclusive(|byte| *byte == b'\n') {
        let words = line.trim_ascii_end();
        if words == START.as_bytes() {
            ours = true;
        } else if ours && words == END.as_bytes() {
            ours = false;
        } else if !ours || !line.starts_with(b"/") {
            // Someone may have taken out the last line.
            ours = false;
            rest.extend_from_slice(line);
        }
    }
    rest
}
