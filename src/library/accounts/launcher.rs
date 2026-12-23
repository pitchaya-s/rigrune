//! Launch the harness directly as an argv vector, including when the user
//! selects a terminal with $TERMINAL. Never pass sign-in arguments to a shell.
use super::*;
use std::{env, ffi::OsStr, os::unix::fs::PermissionsExt, time::Duration};
use wait_timeout::ChildExt;

const TERMINALS: &[&str] = &[
    "xdg-terminal-exec",
    "x-terminal-emulator",
    "konsole",
    "ptyxis",
    "gnome-terminal",
    "kgx",
    "xfce4-terminal",
    "kitty",
    "ghostty",
    "alacritty",
    "foot",
    "footclient",
    "wezterm",
    "mate-terminal",
    "tilix",
    "xterm",
    "urxvt",
    "st",
    "zutty",
];

fn executable(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

fn find(preferred: Option<&OsStr>, path: &OsStr) -> Result<PathBuf> {
    let dirs: Vec<_> = env::split_paths(path)
        .filter(|dir| dir.is_absolute())
        .collect();
    let message = "No terminal found. Set TERMINAL to the terminal executable (for example, TERMINAL=kitty) and restart RigRune.";
    preferred
        .into_iter()
        .map(Path::new)
        .chain(TERMINALS.iter().map(Path::new))
        .find_map(|name| {
            if name.is_absolute() {
                return executable(name).then(|| name.to_owned());
            }
            if name.file_name() != Some(name.as_os_str()) {
                return None;
            }
            dirs.iter()
                .map(|dir| dir.join(name))
                .find(|p| executable(p))
        })
        .context(message)
}

fn prefix(path: &Path) -> &'static [&'static str] {
    match path.file_name().and_then(OsStr::to_str) {
        Some("xdg-terminal-exec" | "gnome-terminal" | "kgx") => &["--"],
        Some("xfce4-terminal" | "mate-terminal" | "tilix" | "ptyxis") => &["-x"],
        Some("wezterm") => &["start", "--"],
        Some("kitty" | "foot" | "footclient") => &[],
        _ => &["-e"],
    }
}

pub(super) struct Launcher(PathBuf);

impl Launcher {
    pub(super) fn detect() -> Result<Self> {
        let path = env::var_os("PATH").unwrap_or_else(|| "/usr/local/bin:/usr/bin:/bin".into());
        find(env::var_os("TERMINAL").as_deref(), &path).map(Self)
    }

    pub(super) fn launch(&self, bin: &Path, home: &Path, args: &[&str]) -> Result<()> {
        let mut child = Command::new(&self.0)
            .args(prefix(&self.0))
            .arg(bin)
            .args(args)
            .current_dir(home)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .with_context(|| {
                format!(
                    "Could not launch {}. Check TERMINAL and the desktop session.",
                    self.0.display()
                )
            })?;
        // A terminal that rejects its arguments or cannot reach the display
        // often exits immediately. Let the caller restore the previous login.
        if let Some(status) = child.wait_timeout(Duration::from_millis(300))? {
            ensure!(
                status.success(),
                "{} exited with {status}. Set TERMINAL to another terminal and restart RigRune.",
                self.0.display()
            );
        } else {
            thread::spawn(move || {
                let _ = child.wait();
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn discovers_arch_terminals_and_respects_the_user_preference() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let dir = temp.path();
        let path = dir.as_os_str();
        assert!(find(None, path).is_err());
        for name in ["kitty", "konsole", "xdg-terminal-exec"] {
            let file = dir.join(name);
            fs::write(&file, "#!/bin/sh\nexit 0\n")?;
            fs::set_permissions(&file, fs::Permissions::from_mode(0o700))?;
            assert_eq!(find(None, path)?, file);
        }
        assert_eq!(find(Some("kitty".as_ref()), path)?, dir.join("kitty"));
        assert_eq!(
            find(Some("missing".as_ref()), path)?,
            dir.join("xdg-terminal-exec")
        );
        assert_eq!(
            find(Some(dir.join("konsole").as_os_str()), OsStr::new(""))?,
            dir.join("konsole")
        );
        Ok(())
    }

    #[test]
    fn forwards_arguments_without_shell_expansion() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let script = temp.path().join("script");
        fs::write(&script, "#!/bin/sh\nprintf '%s\\n' \"$@\" > args\n")?;
        for (name, expected) in [
            ("kitty", ""),
            ("ghostty", "-e\n"),
            ("konsole", "-e\n"),
            ("gnome-terminal", "--\n"),
            ("wezterm", "start\n--\n"),
            ("xfce4-terminal", "-x\n"),
        ] {
            let terminal = temp.path().join(name);
            // Another test may fork while this process still has the file open
            // for writing, and then it can't run. Let another process write it.
            let installed = Command::new("install")
                .args(["-m", "700"])
                .args([&script, &terminal])
                .status()?;
            assert!(installed.success());
            Launcher(terminal).launch(
                Path::new("/path with spaces/claude"),
                temp.path(),
                &["auth", "login", "--email", "me$USER@example.test"],
            )?;
            assert_eq!(
                fs::read_to_string(temp.path().join("args"))?,
                format!(
                    "{expected}/path with spaces/claude\nauth\nlogin\n--email\nme$USER@example.test\n"
                )
            );
        }
        assert!(
            Launcher("/bin/false".into())
                .launch(Path::new("/bin/true"), temp.path(), &[])
                .is_err()
        );
        Ok(())
    }
}
