//! Launch the harness directly as an argv vector, including when the user
//! selects a terminal with $TERMINAL. Never pass sign-in arguments to a shell,
//! except on macOS, where Terminal only opens scripts. They are quoted there.
use crate::hooks::quote;

use super::*;
use std::{env, ffi::OsStr, fs, os::unix::fs::PermissionsExt, time::Duration};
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

fn locate(name: &Path, path: &OsStr) -> Option<PathBuf> {
    if name.is_absolute() {
        return executable(name).then(|| name.to_owned());
    }
    if name.file_name() != Some(name.as_os_str()) {
        return None;
    }
    env::split_paths(path)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(name))
        .find(|p| executable(p))
}

fn find(preferred: Option<&OsStr>, path: &OsStr) -> Result<PathBuf> {
    let message = "No terminal found. Set TERMINAL to the terminal executable (for example, TERMINAL=kitty) and restart RigRune.";
    preferred
        .into_iter()
        .map(Path::new)
        .chain(TERMINALS.iter().map(Path::new))
        .find_map(|name| locate(name, path))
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

/// A script that starts the harness, for a terminal that can't be given a
/// command. It removes the folder it is in, which holds nothing else.
fn script(dir: &Path, bin: &Path, home: &Path, args: &[&str]) -> Result<String> {
    let word = |path: &Path| path.to_str().map(quote).context("Expected a UTF-8 path");
    let mut line = word(bin)?;
    for arg in args {
        line = format!("{line} {}", quote(arg));
    }
    Ok(format!(
        "#!/bin/sh\nrm -rf {}\ncd {} && exec {line}\n",
        word(dir)?,
        word(home)?,
    ))
}

pub(in crate::library) enum Launcher {
    Program(PathBuf),
    /// The name of a macOS app
    App(String),
}

impl Launcher {
    pub(in crate::library) fn detect() -> Result<Self> {
        let path = env::var_os("PATH").unwrap_or_else(|| "/usr/local/bin:/usr/bin:/bin".into());
        let preferred = env::var_os("TERMINAL");
        if !crate::system::MACOS {
            return find(preferred.as_deref(), &path).map(Self::Program);
        }
        let name = preferred.unwrap_or_else(|| "Terminal".into());
        Ok(match locate(Path::new(&name), &path) {
            Some(program) => Self::Program(program),
            None => Self::App(name.to_string_lossy().into()),
        })
    }

    pub(in crate::library) fn launch(&self, bin: &Path, home: &Path, args: &[&str]) -> Result<()> {
        match self {
            Self::Program(terminal) => run(terminal, bin, home, args),
            Self::App(name) => open(name, bin, home, args),
        }
    }
}

fn open(app: &str, bin: &Path, home: &Path, args: &[&str]) -> Result<()> {
    let dir = tempfile::Builder::new().prefix("rigrune-").tempdir()?;
    let file = dir.path().join("sign-in.command");
    fs::write(&file, script(dir.path(), bin, home, args)?)?;
    fs::set_permissions(&file, fs::Permissions::from_mode(0o700))?;
    let status = Command::new(crate::system::opener())
        .args(["-a", app])
        .arg(file)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    ensure!(
        status.success(),
        "Could not open {app}. Set TERMINAL to the name of your terminal app and restart RigRune."
    );
    let _ = dir.keep();
    Ok(())
}

fn run(terminal: &Path, bin: &Path, home: &Path, args: &[&str]) -> Result<()> {
    let mut child = Command::new(terminal)
        .args(prefix(terminal))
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
                terminal.display()
            )
        })?;
    // A terminal that rejects its arguments or cannot reach the display
    // often exits immediately. Let the caller restore the previous login.
    if let Some(status) = child.wait_timeout(Duration::from_millis(300))? {
        ensure!(
            status.success(),
            "{} exited with {status}. Set TERMINAL to another terminal and restart RigRune.",
            terminal.display()
        );
    } else {
        thread::spawn(move || {
            let _ = child.wait();
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn terminal_script_keeps_arguments_and_removes_itself() -> Result<()> {
        let home = tempfile::Builder::new().prefix("it's $HOME ").tempdir()?;
        let dir = home.path().join("script");
        fs::create_dir(&dir)?;
        let args = ["%s\\n", "me$USER@example.test", "it's `id`"];
        let file = dir.join("sign-in.command");
        fs::write(
            &file,
            script(&dir, Path::new("/usr/bin/printf"), home.path(), &args)?,
        )?;
        let out = Command::new("/bin/sh").arg(file).output()?;
        assert_eq!(
            String::from_utf8(out.stdout)?,
            "me$USER@example.test\nit's `id`\n"
        );
        assert!(!dir.exists());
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
            Launcher::Program(terminal).launch(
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
            Launcher::Program("/bin/false".into())
                .launch(Path::new("/bin/true"), temp.path(), &[])
                .is_err()
        );
        Ok(())
    }
}
