//! Keep version probes separate from account and quota checks. Only parsed
//! versions and fixed updater names leave the machine.
use super::*;
use semver::Version;
use std::io::Read;

fn parse(raw: &str) -> Option<Version> {
    raw.split_whitespace().find_map(|part| {
        let word = part
            .trim_matches(['(', ')', ',', '.'])
            .trim_start_matches('v');
        Version::parse(word).ok()
    })
}

fn probe(home: &Path, bin: &Path, args: &[&str]) -> Option<String> {
    let mut child = command(bin, home)
        .args(args)
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let mut text = String::new();
    child
        .stdout
        .take()?
        .take(32768)
        .read_to_string(&mut text)
        .ok()?;
    child.wait().ok()?.success().then_some(text)
}

fn installed(home: &Path, bin: &Path) -> Option<Version> {
    let text = probe(home, bin, &["--version"])?;
    parse(text.lines().next()?)
}

fn package(tool: &str) -> Option<&'static str> {
    Some(match tool {
        "codex" => "@openai/codex",
        "claude" => "@anthropic-ai/claude-code",
        "gemini" => "@google/gemini-cli",
        "opencode" => "opencode-ai",
        "copilot" => "@github/copilot",
        "kilo" => "@kilocode/cli",
        _ => return None,
    })
}
fn registry(url: &str, key: &str) -> Option<Version> {
    let raw = crate::package::discovery::fetch(url, 1024 * 1024).ok()?;
    let data: Value = serde_json::from_slice(&raw).ok()?;
    parse(data[key].as_str()?)
}

// `kiro-cli update --check` reports either "You are on the current version
// (3.12.1)" or the available upgrade after an arrow.
fn kiro_latest(text: &str, current: &Version) -> Option<Version> {
    if let Some((_, next)) = text.split_once('→') {
        return parse(next);
    }
    let text = text.to_lowercase();
    (text.contains("you are on the current version") || text.contains("up to date"))
        .then(|| current.clone())
}

fn grok_latest(json: &str) -> Option<Version> {
    let data: Value = serde_json::from_str(json).ok()?;
    parse(data["latestVersion"].as_str()?)
}

fn latest(home: &Path, bin: &Path, tool: &str, current: &Version) -> Option<Version> {
    if let Some(pkg) = package(tool) {
        return registry(
            &format!("https://registry.npmjs.org/{pkg}/latest"),
            "version",
        );
    }
    match tool {
        "agy" => {
            let arch = match std::env::consts::ARCH {
                "x86_64" => "amd64",
                "aarch64" => "arm64",
                _ => return None,
            };
            let system = if crate::system::MACOS {
                "darwin"
            } else {
                "linux"
            };
            let suffix = if cfg!(target_env = "musl") {
                "_musl"
            } else {
                ""
            };
            registry(
                &format!(
                    "https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests/{system}_{arch}{suffix}.json"
                ),
                "version",
            )
        }
        "kiro-cli" => kiro_latest(&probe(home, bin, &["update", "--check"])?, current),
        "grok" => grok_latest(&probe(home, bin, &["update", "--check", "--json"])?),
        _ => None,
    }
}

fn updater(bin: &Path, tool: &str) -> Option<&'static str> {
    // Don't let a standalone updater replace a package-manager installation.
    let target = bin.canonicalize().ok()?;
    if target.components().any(|c| {
        // Homebrew keeps formulas and casks in these, on macOS and Linux.
        ["node_modules", "Cellar", "Caskroom"]
            .iter()
            .any(|name| c.as_os_str() == *name)
    }) || target.starts_with("/usr")
        || target.starts_with("/nix")
    {
        return None;
    }
    match tool {
        "codex" | "claude" | "copilot" | "kiro-cli" | "grok" | "agy" => Some("update"),
        "opencode" | "kilo" => Some("upgrade"),
        _ => None,
    }
}

pub(in crate::library) fn report(home: &Path, enabled: &[String], check: bool) -> Value {
    let versions = thread::scope(|scope| {
        let jobs = TOOLS
            .iter()
            .filter(|(label, _)| enabled.iter().any(|x| x == label))
            .map(|&(label, tool)| {
                scope.spawn(move || {
                    let bin = binary(home, tool)?;
                    let version = installed(home, &bin)?;
                    let mut result = json!({"tool":label,"version":version.to_string()});
                    if check && let Some(next) = latest(home, &bin, tool, &version) {
                        result["latest"] = json!(next.to_string());
                        if next.cmp_precedence(&version).is_gt() {
                            result["available"] = json!(true);
                            if let Some(action) = updater(&bin, tool) {
                                result["command"] = json!(format!("{tool} {action}"));
                            }
                        }
                    }
                    Some(result)
                })
            })
            .collect::<Vec<_>>();
        jobs.into_iter()
            .filter_map(|job| job.join().ok().flatten())
            .collect::<Vec<_>>()
    });
    json!({"versions":versions})
}

pub(in crate::library) fn upgrade(
    home: &Path,
    label: &str,
    expected: &str,
    target: &str,
) -> Result<Value> {
    let (_, tool) = TOOLS
        .iter()
        .find(|(name, _)| *name == label)
        .context("Unknown harness")?;
    let bin = binary(home, tool).context("Harness unavailable")?;
    let action = updater(&bin, tool).context("Use the original installer for this harness")?;
    let lock = std::fs::File::open(&bin)?;
    lock.try_lock().context("An upgrade is already running")?;
    let current = installed(home, &bin).context("Cannot confirm installed version")?;
    ensure!(
        current.to_string() == expected,
        "Version changed. Check for updates again."
    );
    let next = latest(home, &bin, tool, &current).context("Cannot confirm the latest release")?;
    ensure!(
        next.to_string() == target && next.cmp_precedence(&current).is_gt(),
        "Release changed. Check for updates again."
    );
    let ok = crate::system::limited(&bin, 10, 220)
        .arg(action)
        .current_dir(home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    let updated =
        installed(home, &bin).context("Cannot verify the new version. Check your installation.")?;
    ensure!(
        ok.success() && updated.cmp_precedence(&current).is_gt(),
        "No upgrade confirmed. Run {tool} {action} manually or use your package manager."
    );
    Ok(json!({"version":updated.to_string()}))
}

#[test]
fn version_output_is_parsed_without_transcripts() {
    for (raw, v) in [
        ("codex-cli 0.177.3", "0.177.3"),
        ("GitHub Copilot CLI 1.0.126.", "1.0.126"),
        ("Kiro CLI v0.20.6 (2026.8.27)", "0.20.6"),
        ("2.1.341 (Claude Code)", "2.1.341"),
        ("v1.2.3-beta.4", "1.2.3-beta.4"),
    ] {
        assert_eq!(parse(raw).unwrap().to_string(), v);
    }
    assert!(parse("invalid output").is_none());
}

#[test]
fn kiro_and_grok_update_checks_report_the_latest_release() {
    let current = Version::new(3, 12, 1);
    let latest = |text| kiro_latest(text, &current).map(|v| v.to_string());
    assert_eq!(
        latest("Checking for updates...\nYou are on the current version (3.12.1)").as_deref(),
        Some("3.12.1")
    );
    assert_eq!(
        latest("Update available: 3.12.1 → 3.13.0").as_deref(),
        Some("3.13.0")
    );
    assert_eq!(latest("Checking for updates..."), None);
    let grok = r#"{"currentVersion":"1.0.50","latestVersion":"1.0.112","updateAvailable":true}"#;
    assert_eq!(grok_latest(grok).unwrap().to_string(), "1.0.112");
    assert!(grok_latest(r#"{"error":"offline"}"#).is_none());
}
