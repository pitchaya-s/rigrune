//! A copy of a project that a harness can look through: its own text files,
//! without keys, and without anything that a harness would load or start by
//! itself. Most programs start hooks and servers of a project without asking
//! when they only answer a prompt, so they never see the real folder.
use crate::{inventory, library::checkout, secrets, stack, system};
use anyhow::{Result, ensure};
use std::{
    collections::VecDeque,
    fs,
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
};

/// What to copy at most. What is close to the top of the project goes first.
const FILES: usize = 4000;
const LARGEST: u64 = 200_000;
const MOST: usize = 30 << 20;
/// How many names to look at without Git.
const SEEN: usize = 40_000;

/// Copy what there is to read in `folder`, and name the files: those that are
/// close to the top first.
pub(super) fn copy(home: &Path, folder: &Path, to: &Path) -> Result<Vec<PathBuf>> {
    let mut all = match checkout::find(home, folder) {
        Some(_) => tracked(folder)?,
        None => found(folder),
    };
    all.retain(|path| fits(path));
    all.sort_by_cached_key(|path| (path.components().count(), path.clone()));
    all.truncate(FILES);
    let texts = system::each(&all, |path| {
        let bytes = inventory::read_up_to(&folder.join(path), LARGEST).ok()?;
        let text = String::from_utf8(bytes).ok()?;
        (!text.contains('\0')).then(|| secrets::take_out(&text).0)
    });
    let (mut files, mut size) = (vec![], 0);
    for (path, text) in all.iter().zip(texts) {
        let Some(text) = text.filter(|text| !text.trim().is_empty()) else {
            continue;
        };
        size += text.len();
        if size > MOST {
            break;
        }
        let name = renamed(path);
        let file = to.join(&name);
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(file, text)?;
        files.push(name);
    }
    ensure!(
        !files.is_empty(),
        "There are no text files to read in this project"
    );
    Ok(files)
}

/// Everything that Git doesn't ignore.
fn tracked(folder: &Path) -> Result<Vec<PathBuf>> {
    let mut git = Command::new(system::tool("git"));
    for name in crate::library::sync::OUTSIDE {
        git.env_remove(name);
    }
    let out = git
        .arg("-C")
        .arg(folder)
        .args(["-c", "core.fsmonitor=false", "ls-files", "-z"])
        .args(["--cached", "--others", "--exclude-standard"])
        .stdin(Stdio::null())
        .output()?;
    ensure!(
        out.status.success(),
        "Git can't say which files of this project it ignores\n{}",
        String::from_utf8_lossy(&out.stderr).trim()
    );
    let names = String::from_utf8_lossy(&out.stdout);
    Ok(names.split_terminator('\0').map(PathBuf::from).collect())
}

/// Every file, level by level, for a project that isn't in Git.
fn found(folder: &Path) -> Vec<PathBuf> {
    let mut all = vec![];
    let mut seen = 0;
    let mut next = VecDeque::from([PathBuf::new()]);
    while let Some(inside) = next.pop_front() {
        let entries = folder.join(&inside).read_dir().into_iter().flatten();
        for entry in entries.flatten() {
            seen += 1;
            if seen > SEEN {
                return all;
            }
            let path = inside.join(entry.file_name());
            // This doesn't follow links.
            match entry.file_type() {
                Ok(kind) if kind.is_dir() && open(&path) => next.push_back(path),
                Ok(kind) if kind.is_file() => all.push(path),
                _ => {}
            }
        }
    }
    all
}

/// Whether these folders are the project's own work, and not settings.
/// Workflows say a lot about a project.
fn open(folder: &Path) -> bool {
    let names = folder.components().map(|part| match part {
        Component::Normal(name) => name.to_string_lossy().to_lowercase(),
        // Nothing outside of the project.
        _ => ".".into(),
    });
    let names = names.collect::<Vec<_>>();
    let rest = match &*names {
        [first, rest @ ..] if first == ".github" => {
            if rest.first().is_some_and(|name| name != "workflows") {
                return false;
            }
            rest
        }
        all => all,
    };
    rest.iter()
        .all(|name| !name.starts_with('.') && !stack::skipped(name))
}

fn fits(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let name = name.to_lowercase();
    let (stem, ending) = name.rsplit_once('.').unwrap_or((&name, ""));
    let keys = "pem key p12 pfx jks keystore ppk kdbx env tfvars tfstate";
    let data = "json yml yaml toml ini txt properties xml cfg conf csv";
    let secret = ["secret", "credential", "password", "service-account"];
    let made = [
        ".lock",
        "-lock.json",
        "-lock.yaml",
        ".min.js",
        ".min.css",
        ".map",
        ".svg",
    ];
    // These start servers and plugins.
    let settings = matches!(stem, "opencode" | "kilo") && ending.starts_with("json");
    let has = |words: &str| words.split(' ').any(|word| word == ending);
    open(path.parent().unwrap_or(Path::new("")))
        && !name.starts_with('.')
        && !settings
        && !has(keys)
        && !name.starts_with("id_")
        && !(has(data) && secret.iter().any(|word| stem.contains(word)))
        && !made.iter().any(|end| name.ends_with(end))
}

/// Harnesses follow these files. Here they are only something to read.
fn renamed(path: &Path) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let low = name.to_lowercase();
    let told = ["claude.", "agents.", "gemini."];
    match low.ends_with(".md") && told.iter().any(|start| low.starts_with(start)) {
        true => path.with_file_name(format!("{name}.txt")),
        false => path.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is here and what isn't decides what leaves the computer.
    #[test]
    fn copies_only_the_projects_own_text() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let project = temp.path().join("shop");
        let put = |name: &str, text: &str| -> Result<()> {
            let file = project.join(name);
            fs::create_dir_all(file.parent().unwrap_or(&project))?;
            Ok(fs::write(file, text)?)
        };
        let token = format!("ghp_{}", "a1B2c3D4e5".repeat(4));
        put("src/pay.rs", &format!("let token = \"{token}\";\n"))?;
        put("AGENTS.md", "Run the tests\n")?;
        put(".github/workflows/test.yml", "on: push\n")?;
        put("notes/plan.txt", "Sell tea\n")?;
        for name in [
            ".env",
            "prod.env",
            ".mcp.json",
            ".claude/settings.json",
            ".codex/config.toml",
            ".github/hooks/start.json",
            "opencode.jsonc",
            "deploy.pem",
            "config/secrets.yaml",
            "id_ed25519",
            "node_modules/left/index.js",
            "package-lock.json",
            "data.bin",
        ] {
            put(name, if name == "data.bin" { "a\0b" } else { "x\n" })?;
        }
        std::os::unix::fs::symlink("/etc/passwd", project.join("users.txt"))?;
        let files = |to: &str| -> Result<Vec<String>> {
            let to = temp.path().join(to);
            copy(temp.path(), &project, &to)?;
            let mut all = found(&to);
            all.sort();
            Ok(all.iter().map(|path| path.display().to_string()).collect())
        };
        let own = [
            ".github/workflows/test.yml",
            "AGENTS.md.txt",
            "notes/plan.txt",
            "src/pay.rs",
        ];
        assert_eq!(files("plain")?, own);
        let pay = fs::read_to_string(temp.path().join("plain/src/pay.rs"))?;
        assert!(!pay.contains(&token), "{pay}");

        // With Git, what it ignores stays out too.
        put(".gitignore", "notes/\n")?;
        let git = Command::new(system::tool("git"))
            .arg("-C")
            .arg(&project)
            .args(["init", "-q"])
            .status()?;
        ensure!(git.success(), "git init failed");
        assert_eq!(files("git")?, [own[0], own[1], own[3]]);
        Ok(())
    }
}
