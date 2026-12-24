//! User-level integration for local installations. Package managers own /usr.
use crate::Library;
use anyhow::{Context, Result, ensure};
use semver::Version;
use serde::Deserialize;
use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
};

fn cargo_root(exe: &Path, home: &Path) -> Option<PathBuf> {
    let root = env::var_os("CARGO_INSTALL_ROOT")
        .or_else(|| env::var_os("CARGO_HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".cargo"))
        .canonicalize()
        .ok()?;
    (root.join("bin/rigrune") == exe && !root.starts_with("/usr")).then_some(root)
}

#[derive(Deserialize)]
struct Release {
    vers: String,
    yanked: bool,
}

fn latest(index: &str, current: &Version) -> Result<Version> {
    let mut latest = current.clone();
    for line in index.lines() {
        let Release { vers, yanked } = serde_json::from_str(line)?;
        let vers = Version::parse(&vers)?;
        if !yanked
            && (vers.pre.is_empty() || !current.pre.is_empty())
            && vers.cmp_precedence(&latest).is_gt()
        {
            latest = vers;
        }
    }
    Ok(latest)
}

pub(super) fn update(apply: Option<Version>) -> Result<serde_json::Value> {
    let current = Version::parse(env!("CARGO_PKG_VERSION"))?;
    let root = cargo_root(&crate::system::program()?, &Library::local()?.home);
    let bytes =
        crate::package::discovery::fetch("https://index.crates.io/ri/gr/rigrune", 2_000_000)?;
    let next = latest(std::str::from_utf8(&bytes)?, &current)?;
    let command =
        (root.is_some() && next != current).then(|| format!("rigrune self-update --apply {next}"));
    let message = if let Some(version) = apply {
        let root = root.context("Use the package manager or archive that installed this binary")?;
        ensure!(
            version == next && next != current,
            "Release changed or already installed. Run rigrune self-update again."
        );
        let mut cargo = Command::new("cargo");
        cargo
            .args(["install", "--locked", "--registry", "crates-io", "--root"])
            .arg(root)
            .args(["--version", &format!("={next}")]);
        if cfg!(feature = "desktop") {
            cargo.args(["--features", "desktop"]);
        }
        let status = cargo
            .arg("rigrune")
            .current_dir(Library::local()?.home)
            .status()
            .context("Could not start Cargo")?;
        ensure!(status.success(), "Cargo could not upgrade RigRune");
        format!("Installed RigRune {next}. Reopen any running windows.")
    } else if next == current {
        format!("RigRune {current} is up to date.")
    } else if root.is_some() {
        format!("RigRune {next} is available. Upgrade with rigrune self-update --apply {next}")
    } else {
        format!(
            "RigRune {next} is available. Upgrade with your package manager or download the matching release archive."
        )
    };
    Ok(serde_json::json!({
        "current": current.to_string(),
        "latest": next.to_string(),
        "message": message,
        "command": command,
    }))
}

/// Open the window from another process when a terminal started this one, so
/// the terminal stays free and closing it leaves the window open. macOS has no
/// menu entry to start RigRune from.
#[cfg(feature = "desktop")]
pub(super) fn detach() -> Result<bool> {
    use std::{
        io::{IsTerminal, Read, Seek},
        process::Stdio,
        time::Duration,
    };
    use wait_timeout::ChildExt;
    if cfg!(debug_assertions) || !std::io::stdin().is_terminal() {
        // Leave the terminal, so nothing the app runs asks a question there.
        let _ = rustix::process::setsid();
        return Ok(false);
    }
    let mut log = tempfile::tempfile()?;
    let mut child = Command::new(crate::system::program()?)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log.try_clone()?)
        .spawn()?;
    if let Some(status) = child.wait_timeout(Duration::from_secs(1))?
        && !status.success()
    {
        let mut text = String::new();
        log.rewind()?;
        log.read_to_string(&mut text)?;
        anyhow::bail!("RigRune could not open its window\n{}", text.trim());
    }
    Ok(true)
}

#[cfg(all(feature = "desktop", not(target_os = "macos")))]
pub(super) mod launcher {
    use super::*;
    use std::{fs, io::Write};
    const MARKER: &str = "X-RigRune-Managed=true";
    const DESKTOP: &str = include_str!("../../packaging/rigrune.desktop");
    const ICON: &[u8] = include_bytes!("../../icons/icon.png");

    // Exec is parsed twice, first as a desktop string, then as a quoted
    // argument. Percent signs otherwise introduce field codes.
    fn entry(exe: &Path, icon: &Path) -> Result<String> {
        let program = exe
            .to_str()
            .context("Launcher needs a UTF-8 executable path")?;
        let icon = icon.to_str().context("Launcher needs a UTF-8 icon path")?;
        ensure!(
            !program.contains(char::is_control) && !icon.contains(char::is_control),
            "Unsupported launcher path"
        );
        let mut quoted = String::new();
        for c in program.chars() {
            match c {
                '\\' | '"' | '$' | '`' => quoted.push('\\'),
                '%' => quoted.push('%'),
                _ => {}
            }
            quoted.push(c);
        }
        let desktop = DESKTOP
            .replace(
                "Exec=rigrune\n",
                &format!("Exec=\"{}\"\n", quoted.replace('\\', "\\\\")),
            )
            .replace(
                "Icon=rigrune\n",
                &format!("Icon={}\n", icon.replace('\\', "\\\\")),
            );
        Ok(format!("{desktop}{MARKER}\n"))
    }

    fn install_file(path: &Path, bytes: &[u8]) -> Result<()> {
        let dir = path.parent().context("Missing launcher directory")?;
        fs::create_dir_all(dir)?;
        if fs::read(path).is_ok_and(|prev| prev == bytes) {
            return Ok(());
        }
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        file.write_all(bytes)?;
        file.persist(path)?;
        Ok(())
    }

    pub(in crate::cli) fn install(automatic: bool) -> Result<Option<PathBuf>> {
        let library = Library::local()?;
        let exe = crate::system::program()?;
        if automatic && cargo_root(&exe, &library.home).is_none() {
            return Ok(None);
        }
        let data = library.root.parent().context("Missing data directory")?;
        let file = data.join("applications/rigrune.desktop");
        // Desktops remember an icon by its path, so a new one needs a new name.
        let icons = library.root.join("icons");
        let icon = icons.join(format!("rigrune-{}.png", &crate::deploy::hash(ICON)[..8]));
        if file.try_exists()? {
            let previous = fs::read_to_string(&file)?;
            if !previous.lines().any(|l| l == MARKER) {
                if automatic {
                    return Ok(None);
                }
                anyhow::bail!("An existing custom launcher is at {}", file.display());
            }
        }
        let content = entry(&exe, &icon)?;
        install_file(&icon, ICON)?;
        install_file(&file, content.as_bytes())?;
        for old in fs::read_dir(&icons)?.flatten() {
            if old.path() != icon && old.file_name().to_string_lossy().starts_with("rigrune") {
                let _ = fs::remove_file(old.path());
            }
        }
        Ok(Some(file))
    }
    #[test]
    fn quoted_exec_handles_spaces_and_field_codes() -> Result<()> {
        let text = entry(
            Path::new("/a b/100%/$dir/rigrune"),
            Path::new("/test/icon.png"),
        )?;
        assert!(text.contains(r#"Exec="/a b/100%%/\\$dir/rigrune""#));
        assert!(text.contains("Icon=/test/icon.png"));
        assert!(entry(Path::new("/a\nExec=b"), Path::new("/icon")).is_err());
        Ok(())
    }
}

#[test]
fn updates_respect_release_channel_and_yanks() -> Result<()> {
    let index = r#"{"vers":"0.2.0-alpha.1","yanked":false}
{"vers":"0.1.1","yanked":false}
{"vers":"0.3.0","yanked":true}"#;
    assert_eq!(
        latest(index, &Version::parse("0.1.0")?)?.to_string(),
        "0.1.1"
    );
    assert_eq!(
        latest(index, &Version::parse("0.1.0-alpha.1")?)?.to_string(),
        "0.2.0-alpha.1"
    );
    Ok(())
}
