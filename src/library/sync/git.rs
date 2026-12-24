//! The copy RigRune keeps of a repository. It has no working files. Git runs
//! with the sign-in this computer already uses, and never asks a question.
use crate::{deploy::hash, package::contents::Contents, system};
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const THEIRS: &str = "refs/rigrune/theirs";
const NEXT: &str = "refs/rigrune/next";
const LARGEST: usize = 128 * 1024 * 1024;

/// Variables that point Git at another repository, as inside a Git hook.
const OUTSIDE: [&str; 6] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_NAMESPACE",
];

pub(super) struct Git {
    dir: PathBuf,
    url: String,
}

/// The address Git reads, from what someone pasted.
pub(super) fn address(text: &str, home: &Path) -> Result<String> {
    let text = text.trim().trim_end_matches('/');
    ensure!(
        !text.is_empty()
            && text.len() <= 1000
            && !text.starts_with('-')
            && !text.chars().any(char::is_control),
        "Paste the address of a Git repository"
    );
    if let Some(rest) = text.strip_prefix("https://") {
        let host = rest.split('/').next().unwrap_or_default();
        let sign_in = host.rsplit_once('@').map(|(user, _)| user);
        ensure!(
            !sign_in.is_some_and(|user| user.contains(':'))
                && crate::secrets::take_out(text).1.is_empty(),
            "Take the password or token out of the address. Git uses the sign-in saved on this computer"
        );
        ensure!(rest.contains('/'), "This address names no repository");
        return Ok(text.into());
    }
    if text.starts_with("ssh://") || text.starts_with("file:///") {
        return Ok(text.into());
    }
    if let Some(rest) = text.strip_prefix("~/") {
        return Ok(home.join(rest).to_string_lossy().into());
    }
    if text.starts_with('/') {
        return Ok(text.into());
    }
    ensure!(
        !text.contains("://"),
        "Use an address that starts with https:// or ssh://"
    );
    // me@host:path, which Git reads as SSH.
    if let Some((host, path)) = text.split_once(':') {
        ensure!(
            !host.contains('/') && !host.is_empty() && !path.is_empty() && !path.starts_with(':'),
            "Paste the address of a Git repository"
        );
        return Ok(text.into());
    }
    let parts = text.split('/').collect::<Vec<_>>();
    ensure!(
        parts.len() == 2 && parts.iter().all(|part| crate::deploy::valid_name(part)),
        "Paste the address of a Git repository, or OWNER/NAME for one on GitHub"
    );
    Ok(format!("https://github.com/{text}.git"))
}

/// The address as people read it, without what only Git needs.
pub(super) fn shown(url: &str) -> String {
    let rest = match url.split_once("://") {
        Some(("file", path)) => path,
        Some((_, rest)) => rest,
        None => url,
    };
    let text = match rest.split_once('@') {
        Some((user, rest)) if !user.contains('/') => rest.replacen(':', "/", 1),
        _ => rest.to_owned(),
    };
    text.strip_suffix(".git").unwrap_or(&text).to_owned()
}

/// What every computer calls the repository at this address, such as
/// `github.com/owner/name`. None for a folder, which only this one has.
pub(super) fn identity(url: &str) -> Option<String> {
    let (host, path) = match url.split_once("://") {
        Some(("file", _)) => return None,
        Some((_, rest)) => rest.split_once('/')?,
        // me@host:path
        None => url
            .split_once(':')
            .filter(|(host, _)| !host.contains('/'))?,
    };
    let host = host.rsplit('@').next()?.split(':').next()?;
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let whole = !host.is_empty() && !path.is_empty();
    whole.then(|| format!("{host}/{path}").to_lowercase())
}

/// The address someone's own repository came from.
pub(super) fn origin(folder: &Path) -> Option<String> {
    let mut git = Command::new(system::tool("git"));
    for name in OUTSIDE {
        git.env_remove(name);
    }
    let out = git
        .arg("-C")
        .arg(folder)
        .args(["config", "--local", "--get-regexp", r"^remote\..*\.url$"])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    let mut all = text.lines().filter_map(|line| line.split_once(' '));
    let origin = all.clone().find(|(name, _)| *name == "remote.origin.url");
    // Or the only one it has.
    let only = || all.next().filter(|_| all.next().is_none());
    origin.or_else(only).map(|(_, url)| url.trim().to_owned())
}

/// What people call the repository at this address.
pub(super) fn name(url: &str) -> &str {
    let last = url.rsplit(['/', ':']).next().unwrap_or(url);
    last.strip_suffix(".git").unwrap_or(last)
}

/// One file to write, or None to delete the path and everything under it.
pub(super) type Changes = BTreeMap<String, Option<Vec<u8>>>;

/// A file in the repository. Links and submodules have no content here.
pub(super) struct Listed {
    pub path: String,
    size: usize,
    object: Option<String>,
    executable: bool,
}

impl Listed {
    /// Whether it's a link or a submodule.
    pub fn is_link(&self) -> bool {
        self.object.is_none()
    }
}

impl Git {
    pub fn new(root: &Path, url: &str) -> Self {
        Self {
            dir: root.join("sync").join(&hash(url)[..16]),
            url: url.into(),
        }
    }

    fn command(&self, args: &[&str], seconds: u64) -> Command {
        let mut git = system::limited(&system::tool("git"), 5, seconds);
        for name in OUTSIDE {
            git.env_remove(name);
        }
        git.env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_ALLOW_PROTOCOL", "https:ssh:file")
            .env("LC_ALL", "C")
            .arg("--git-dir")
            .arg(&self.dir)
            .args(["-c", "core.hooksPath=/dev/null", "-c", "gc.auto=0"])
            .args(["-c", "maintenance.auto=false"])
            .args(args);
        git
    }

    fn output(
        &self,
        mut command: Command,
        input: Option<&[u8]>,
    ) -> Result<(bool, Vec<u8>, String)> {
        ensure!(system::has("git"), "Install Git to sync with a repository");
        // From a file, so a long input can't block on a long output.
        let stdin = match input {
            Some(bytes) => {
                let mut file = tempfile::tempfile()?;
                file.write_all(bytes)?;
                file.rewind()?;
                Stdio::from(file)
            }
            None => Stdio::null(),
        };
        let out = command
            .stdin(stdin)
            .output()
            .context("Could not start Git")?;
        ensure!(
            out.status.code() != Some(124),
            "{} took too long to answer. Try again",
            self.host()
        );
        let error = String::from_utf8_lossy(&out.stderr).into_owned();
        Ok((out.status.success(), out.stdout, error))
    }

    fn run(&self, args: &[&str], input: Option<&[u8]>) -> Result<Vec<u8>> {
        let (done, out, error) = self.output(self.command(args, 60), input)?;
        ensure!(done, "Git failed. {}", last_line(&error));
        Ok(out)
    }

    fn line(&self, args: &[&str]) -> Option<String> {
        let out = self.run(args, None).ok()?;
        let text = String::from_utf8(out).ok()?.trim().to_owned();
        (!text.is_empty()).then_some(text)
    }

    /// Reach the repository, and explain it in words when that fails.
    fn network(&self, args: &[&str]) -> Result<Vec<u8>> {
        let mut command = self.command(args, 180);
        // Someone's own SSH settings for Git come first.
        if std::env::var_os("GIT_SSH_COMMAND").is_none()
            && std::env::var_os("GIT_SSH").is_none()
            && self.line(&["config", "--get", "core.sshCommand"]).is_none()
        {
            command.env("GIT_SSH_COMMAND", "ssh -oBatchMode=yes -oConnectTimeout=15");
        }
        let (done, out, error) = self.output(command, None)?;
        ensure!(done, "{}", self.explain(&error));
        Ok(out)
    }

    fn host(&self) -> &str {
        let url = &self.url;
        let rest = url.split_once("://").map_or(url.as_str(), |(_, rest)| rest);
        let host = rest.split(['/', ':']).next().unwrap_or_default();
        let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
        if host.is_empty() { "The folder" } else { host }
    }

    fn explain(&self, error: &str) -> String {
        let host = self.host();
        let has = |texts: &[&str]| texts.iter().any(|text| error.contains(text));
        if has(&["Host key verification failed"]) {
            return format!(
                "This computer doesn't know {host} yet. Run ssh {host} once in a terminal, check its fingerprint, then try again"
            );
        }
        if has(&["fetch first", "non-fast-forward", "cannot lock ref"]) {
            return "The repository changed in the meantime. Sync again".into();
        }
        if has(&["protected branch", "GH006", "GH013"]) {
            return format!("{host} doesn't let you send changes straight to this branch");
        }
        if has(&[
            "could not read Username",
            "could not read Password",
            "Authentication failed",
            "Permission denied (",
        ]) {
            let how = if host == "github.com" && self.url.starts_with("https") {
                " Run gh auth login, then gh auth setup-git".to_owned()
            } else {
                format!(
                    " Set that up with Git first. This should work in a terminal: git ls-remote {}",
                    self.url
                )
            };
            return format!("{host} asks you to sign in.{how}");
        }
        if has(&[
            "The requested URL returned error: 403",
            "Permission to",
            "denied to",
        ]) {
            return "You can read this repository, but not change it".into();
        }
        if has(&[
            "not found",
            "does not appear to be a git repository",
            "does not exist",
        ]) {
            return format!(
                "There is no repository at {}, or your account can't see it",
                self.url
            );
        }
        if has(&[
            "Could not resolve host",
            "Connection refused",
            "timed out",
            "unreachable",
        ]) {
            return format!("Couldn't reach {host}. Check your connection");
        }
        format!("Git couldn't reach the repository. {}", last_line(error))
    }

    /// Get the newest commit of the main branch. A new repository has none.
    pub fn fetch(&self) -> Result<()> {
        if !self.dir.join("HEAD").is_file() {
            let parent = self.dir.parent().context("Invalid folder")?;
            crate::deploy::directory(parent)?;
            self.run(&["init", "--quiet", "--bare"], None)?;
        }
        let args = [
            "ls-remote",
            "--symref",
            "--",
            &self.url,
            "HEAD",
            "refs/heads/*",
        ];
        let listed = String::from_utf8_lossy(&self.network(&args)?).into_owned();
        let rows = || listed.lines().filter_map(|line| line.split_once('\t'));
        let heads = rows()
            .filter_map(|(commit, name)| Some((name.strip_prefix("refs/heads/")?, commit)))
            .collect::<BTreeMap<_, _>>();
        let first = rows()
            .find(|(_, name)| *name == "HEAD")
            .and_then(|(from, _)| from.strip_prefix("ref: refs/heads/"));
        let branch = first
            .into_iter()
            .chain(["main", "master"])
            .find(|name| heads.contains_key(name))
            .or_else(|| heads.keys().next().copied())
            .unwrap_or("main");
        let head = format!("refs/heads/{branch}");
        self.run(&["check-ref-format", &head], None)?;
        self.run(&["symbolic-ref", "HEAD", &head], None)?;
        match heads.get(branch) {
            None => {
                if self.theirs().is_some() {
                    self.run(&["update-ref", "-d", THEIRS], None)?;
                }
            }
            Some(commit) if self.theirs().as_deref() == Some(*commit) => {}
            Some(_) => {
                let refs = format!("+{head}:{THEIRS}");
                let args = ["fetch", "--quiet", "--no-tags"];
                self.network(&[&args[..], &["--", &self.url, &refs]].concat())?;
            }
        }
        Ok(())
    }

    /// The repository's newest commit, as of the last fetch.
    pub fn theirs(&self) -> Option<String> {
        self.line(&["rev-parse", "--verify", "--quiet", THEIRS])
    }

    pub fn has(&self, commit: &str) -> bool {
        self.run(&["cat-file", "-e", &format!("{commit}^{{commit}}")], None)
            .is_ok()
    }

    pub fn list(&self, commit: &str) -> Result<Vec<Listed>> {
        let out = self.run(&["ls-tree", "-r", "-l", "-z", "--full-tree", commit], None)?;
        let mut files = vec![];
        for row in out.split(|b| *b == 0).filter(|row| !row.is_empty()) {
            // A name in another encoding is nothing RigRune could store.
            let Ok(row) = std::str::from_utf8(row) else {
                continue;
            };
            let (meta, path) = row.split_once('\t').context("Unexpected reply from Git")?;
            let meta = meta.split_whitespace().collect::<Vec<_>>();
            let [mode, _, object, size] = meta[..] else {
                bail!("Unexpected reply from Git")
            };
            files.push(Listed {
                path: path.into(),
                size: size.parse().unwrap_or(0),
                object: mode.starts_with("100").then(|| object.into()),
                executable: mode == "100755",
            });
        }
        Ok(files)
    }

    /// The content of these files. Links and submodules are left out.
    pub fn read(&self, files: &[&Listed]) -> Result<Contents> {
        let files = files
            .iter()
            .filter_map(|file| Some((file, file.object.as_ref()?)))
            .collect::<Vec<_>>();
        ensure!(
            files.iter().map(|(file, _)| file.size).sum::<usize>() <= LARGEST,
            "The files in this repository are too large to sync"
        );
        let wanted = files.iter().map(|(_, object)| format!("{object}\n"));
        let wanted = wanted.collect::<String>();
        let out = self.run(&["cat-file", "--batch"], Some(wanted.as_bytes()))?;
        let mut rest = out.as_slice();
        let mut found = Contents::new();
        for (file, _) in files {
            let end = rest.iter().position(|b| *b == b'\n');
            let (head, body) = rest.split_at(end.context("Unexpected reply from Git")?);
            let size = std::str::from_utf8(head)?.rsplit(' ').next();
            let size: usize = size.unwrap_or_default().parse()?;
            ensure!(body.len() >= size + 2, "Unexpected reply from Git");
            found.insert(file.path.clone(), body[1..=size].to_vec());
            rest = &body[size + 2..];
        }
        Ok(found)
    }

    /// Record `changes` on top of the repository's newest commit. Nothing
    /// leaves this computer yet.
    pub fn commit(&self, changes: &Changes, message: &str) -> Result<String> {
        fn data(out: &mut Vec<u8>, bytes: &[u8]) {
            out.extend(format!("data {}\n", bytes.len()).bytes());
            out.extend(bytes);
            out.push(b'\n');
        }
        let clean = |text: String| {
            let text = text.replace(['<', '>', '\n'], "");
            Some(text.trim().to_owned()).filter(|text| !text.is_empty())
        };
        let theirs = self.theirs();
        let listed = theirs.as_ref().map(|commit| self.list(commit));
        let listed = listed.transpose()?.unwrap_or_default();
        let modes = listed.iter().map(|f| (f.path.as_str(), f.executable));
        let modes = modes.collect::<BTreeMap<_, _>>();
        let setting = |key: &str| self.line(&["config", "--get", key]).and_then(clean);
        let name = setting("user.name").unwrap_or_else(|| "RigRune".into());
        let email = setting("user.email").unwrap_or_else(|| "rigrune@localhost".into());
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs();
        let head = format!("commit {NEXT}\ncommitter {name} <{email}> {now} +0000\n");
        let mut stream = head.into_bytes();
        data(&mut stream, message.as_bytes());
        match &theirs {
            Some(theirs) => stream.extend(format!("from {theirs}\n").bytes()),
            // Without this, it would continue an earlier attempt.
            None => stream.extend(b"deleteall\n"),
        }
        // Folders go before the files that take their place.
        for (path, _) in changes.iter().filter(|(_, body)| body.is_none()) {
            stream.extend(format!("D {}\n", quoted(path)?).bytes());
        }
        for (path, body) in changes {
            let Some(body) = body else { continue };
            let known = modes.get(path.as_str()).copied();
            let runs = known.unwrap_or_else(|| crate::package::executable(path, body));
            let mode = if runs { "100755" } else { "100644" };
            stream.extend(format!("M {mode} inline {}\n", quoted(path)?).bytes());
            data(&mut stream, body);
        }
        stream.extend(b"done\n");
        if theirs.is_none() {
            let _ = self.run(&["update-ref", "-d", NEXT], None);
        }
        self.run(
            &["fast-import", "--quiet", "--force", "--done"],
            Some(&stream),
        )?;
        self.line(&["rev-parse", "--verify", "--quiet", NEXT])
            .context("Git recorded no commit")
    }

    /// Send a commit. Git refuses it if someone else sent one first.
    pub fn push(&self, commit: &str) -> Result<()> {
        let head = self
            .line(&["symbolic-ref", "HEAD"])
            .context("Sync again to find the repository's branch")?;
        let refs = format!("{commit}:{head}");
        self.network(&["push", "--quiet", "--", &self.url, &refs])?;
        self.run(&["update-ref", THEIRS, commit], None)?;
        Ok(())
    }

    /// Keep the last synced commit, also when the repository's history is
    /// rewritten.
    pub fn keep(&self, commit: &str) -> Result<()> {
        self.run(&["update-ref", "refs/rigrune/base", commit], None)?;
        Ok(())
    }

    pub fn forget(&self) -> Result<()> {
        match fs::remove_dir_all(&self.dir) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }

    /// Both changes to a text file, or None where they touch the same lines.
    pub fn blend(&self, base: &[u8], ours: &[u8], theirs: &[u8]) -> Result<Option<Vec<u8>>> {
        let mut files = vec![];
        for text in [ours, base, theirs] {
            let mut file = tempfile::NamedTempFile::new()?;
            file.write_all(text)?;
            files.push(file);
        }
        let mut command = self.command(&["merge-file", "-p", "-q"], 30);
        command.args(files.iter().map(|file| file.path()));
        let mut merged = tempfile::tempfile()?;
        let status = command
            .stdin(Stdio::null())
            .stdout(merged.try_clone()?)
            .stderr(Stdio::null())
            .status()?;
        if !status.success() {
            return Ok(None);
        }
        let mut text = vec![];
        merged.rewind()?;
        merged.read_to_end(&mut text)?;
        Ok(Some(text))
    }
}

fn quoted(path: &str) -> Result<String> {
    ensure!(!path.chars().any(char::is_control), "Invalid file name");
    Ok(format!(
        "\"{}\"",
        path.replace('\\', "\\\\").replace('"', "\\\"")
    ))
}

fn last_line(text: &str) -> &str {
    let lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    lines
        .map(|line| line.trim_start_matches("fatal: "))
        .next_back()
        .unwrap_or_default()
}
