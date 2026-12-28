//! Locate system tools without trusting PATH. A tool is accepted only from a
//! fixed list of system directories, and only when the resolved executable is
//! root-owned and not writable by group or others. This keeps PATH hijacking
//! out while supporting layouts such as NixOS, where nothing lives in /usr/bin.
//!
//! macOS comes without coreutils, D-Bus and /proc. What replaces them is here
//! or beside its Linux counterpart.

use anyhow::{Context, Result};
use std::{
    ffi::OsString,
    os::unix::{fs::MetadataExt, process::ExitStatusExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

pub(crate) const MACOS: bool = cfg!(target_os = "macos");
pub(crate) const LINUX: bool = cfg!(target_os = "linux");

const DIRECTORIES: [&str; 5] = [
    "/usr/bin",
    "/bin",
    "/usr/local/bin",
    "/run/current-system/sw/bin",
    "/nix/var/nix/profiles/default/bin",
];

fn trusted(path: &Path) -> bool {
    let Ok(real) = path.canonicalize() else {
        return false;
    };
    let Ok(meta) = real.metadata() else {
        return false;
    };
    meta.is_file() && meta.uid() == 0 && meta.mode() & 0o022 == 0 && meta.mode() & 0o111 != 0
}

/// Do the same for each of them, on every core.
pub(crate) fn each<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let run = || {
        let mut done = vec![];
        while let at = next.fetch_add(1, Ordering::Relaxed)
            && let Some(item) = items.get(at)
        {
            done.push((at, work(item)));
        }
        done
    };
    let mut done = std::thread::scope(|scope| {
        let threads = (0..cores.min(items.len())).map(|_| scope.spawn(run));
        let threads = threads.collect::<Vec<_>>().into_iter();
        let done = threads.flat_map(|thread| match thread.join() {
            Ok(done) => done,
            Err(panic) => std::panic::resume_unwind(panic),
        });
        done.collect::<Vec<_>>()
    });
    done.sort_unstable_by_key(|(at, _)| *at);
    done.into_iter().map(|(_, result)| result).collect()
}

/// Return the first trusted copy of `name`. When none exists, return the
/// conventional /usr/bin path so the caller reports the usual "not found".
pub(crate) fn tool(name: &str) -> PathBuf {
    find(name, &DIRECTORIES).unwrap_or_else(|| Path::new("/usr/bin").join(name))
}

/// Whether a trusted copy of `name` is installed.
pub(crate) fn has(name: &str) -> bool {
    find(name, &DIRECTORIES).is_some()
}

/// The command that opens a file or address in its usual app.
pub(crate) fn opener() -> PathBuf {
    tool(if MACOS { "open" } else { "xdg-open" })
}

/// Open an address in the browser.
pub(crate) fn browse(url: &str) -> std::io::Result<()> {
    let mut child = Command::new(opener())
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Open one of RigRune's own pages, which Settings links to.
#[cfg(feature = "desktop")]
#[tauri::command]
pub(crate) fn open_page(url: String) -> Result<(), String> {
    let own = [
        "https://pitchaya-s.github.io/rigrune/",
        "https://github.com/pitchaya-s/rigrune/",
    ];
    // Where people use the resets that Anthropic saved for them.
    let usage = "https://claude.ai/settings/usage";
    if url != usage && !own.iter().any(|page| url.starts_with(page)) {
        return Err("Unexpected page".into());
    }
    browse(&url).map_err(|e| e.to_string())
}

/// RigRune's own path. After an update replaced the running program, Linux
/// adds a note to the path, and the new program is at the path without it.
pub(crate) fn program() -> std::io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let replaced = exe.to_str().and_then(|s| s.strip_suffix(" (deleted)"));
    Ok(match replaced.map(PathBuf::from) {
        Some(path) if path.exists() && !exe.exists() => path,
        _ => exe,
    })
}

/// Text without the SGR and cursor escapes some programs emit even in a pipe.
pub(crate) fn uncolored(text: &str) -> String {
    let mut chars = text.chars();
    let mut clean = String::new();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.next() == Some('[') {
            chars.find(|c| ('@'..='~').contains(c));
        } else if c != '\x1b' {
            clean.push(c);
        }
    }
    clean
}

/// Run `program` for at most `seconds`. It then has `grace` seconds to stop
/// before it is killed, together with anything it started.
pub(crate) fn limited(program: &Path, grace: u64, seconds: u64) -> Command {
    let (grace, seconds) = (grace.to_string(), seconds.to_string());
    if !MACOS {
        let mut command = Command::new(tool("timeout"));
        command.args(["-k", &grace, &seconds]).arg(program);
        return command;
    }
    // Unit tests aren't the CLI, so there is nothing to run `limit` with.
    let Some(rigrune) = self::program().ok().filter(|_| !cfg!(test)) else {
        return Command::new(program);
    };
    let mut command = Command::new(rigrune);
    command.args(["limit", &grace, &seconds, "--"]).arg(program);
    command
}

/// What `timeout -k GRACE SECONDS COMMAND` does.
pub(crate) fn limit(grace: u64, seconds: u64, command: &[OsString]) -> Result<i32> {
    use rustix::process::{Signal, getpid, kill_process_group, setpgid};
    use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
    use wait_timeout::ChildExt;

    let (program, args) = command.split_first().context("Missing command")?;
    let stop = Arc::new(AtomicBool::new(false));
    for signal in [SIGHUP, SIGINT, SIGTERM] {
        signal_hook::flag::register(signal, stop.clone())?;
    }
    // A group of its own holds everything the command starts.
    setpgid(None, None)?;
    let mut child = Command::new(program).args(args).spawn()?;
    let mut wait = |time: Duration, stop: &AtomicBool| -> Result<Option<i32>> {
        let until = Instant::now() + time;
        while !stop.load(Ordering::Relaxed) {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            if let Some(status) = child.wait_timeout(left.min(Duration::from_millis(100)))? {
                let signal = 128 + status.signal().unwrap_or_default();
                return Ok(Some(status.code().unwrap_or(signal)));
            }
        }
        Ok(None)
    };
    if let Some(code) = wait(Duration::from_secs(seconds), &stop)? {
        return Ok(code);
    }
    // This process has a handler for the signal and lives on.
    kill_process_group(getpid(), Signal::TERM)?;
    if wait(Duration::from_secs(grace), &AtomicBool::new(false))?.is_none() {
        kill_process_group(getpid(), Signal::KILL)?;
    }
    Ok(124)
}

fn find(name: &str, directories: &[&str]) -> Option<PathBuf> {
    debug_assert!(!name.contains('/'));
    directories
        .iter()
        .map(|dir| Path::new(dir).join(name))
        .find(|path| trusted(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn system_tools_resolve_from_root_owned_directories() {
        let sh = tool("sh");
        assert!(sh.is_absolute() && trusted(&sh));
        assert!(!has("rigrune-definitely-missing-tool"));
        assert_eq!(
            tool("rigrune-definitely-missing-tool"),
            Path::new("/usr/bin/rigrune-definitely-missing-tool")
        );
    }

    #[test]
    fn user_owned_or_writable_files_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("curl");
        std::fs::write(&fake, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        // A file the current user owns is never trusted unless we run as root.
        if rustix::process::getuid().as_raw() != 0 {
            assert!(!trusted(&fake));
            assert_eq!(find("curl", &[dir.path().to_str().unwrap()]), None);
        }
    }
}
