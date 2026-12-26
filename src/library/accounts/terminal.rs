// These two CLIs only expose their plan windows in an interactive /usage
// panel. Parse just the named rows, never return the terminal transcript.
use super::*;
use crate::library::limits;
use std::fs;
use std::io::Read;

fn claude(screen: &str) -> Vec<Value> {
    let mut limits = Vec::new();
    let mut label = None;
    for raw in screen.lines() {
        let line = raw.trim();
        if line.contains("contributing") || line.starts_with("Usage credits") {
            break;
        }
        if line.starts_with("Current session") {
            label = Some("Session")
        } else if line.starts_with("Current week") {
            label = Some(if line.contains("all models") {
                "Weekly"
            } else if line.to_lowercase().contains("sonnet") {
                "Sonnet weekly"
            } else {
                "Weekly model limit"
            })
        }
        if let Some((left, _)) = line.split_once("% used")
            && let Some(amount) = left
                .split_whitespace()
                .next_back()
                .and_then(|s| s.parse::<f64>().ok())
            && let Some(name) = label.take()
        {
            limits.push(json!({"label":name,"percent":amount}));
        }
        if line.starts_with("Resets ")
            && let Some(last) = limits.last_mut()
        {
            last["resetLabel"] = json!(line.split('·').next().unwrap().trim());
        }
    }
    limits
}

fn kiro(screen: &str) -> Option<Value> {
    let header = screen
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("Estimated Usage |"))?;
    let (_, tail) = header.split_once("resets on ")?;
    let (date, plan) = tail.split_once('|')?;
    let detail = screen
        .lines()
        .map(str::trim)
        .find_map(|s| s.strip_prefix("Credits ("))?
        .split_once(" covered")?
        .0;
    let (used, cap) = detail.split_once(" of ")?;
    let number = |s: &str| s.replace(',', "").parse::<f64>().ok();
    let max = number(cap)?;
    if max <= 0. {
        return None;
    }
    Some(
        json!({"plan":plan.trim(),"limits":[{"label":"Monthly credits","percent":(1000.*number(used)?/max).round()/10.,"detail":format!("{used} / {cap} credits"),"resetLabel":format!("Resets {}",date.trim()),
        // Kiro's months start at midnight UTC.
        "reset":limits::seconds(&format!("{}T00:00:00Z",date.trim()).into())}]}),
    )
}

/// Shown when Claude Code has no folder it trusts, so /usage cannot open.
const UNTRUSTED: &str = "Claude Code shows quota only in a folder you have trusted. Open Claude Code in any project, accept its trust prompt, then refresh.";

/// What Claude Code keeps about itself.
fn config(home: &Path) -> Option<Value> {
    let config = std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(|dir| PathBuf::from(dir).join(".claude.json"))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| home.join(".claude.json"));
    let mut text = String::new();
    fs::File::open(config)
        .ok()?
        .take(32 << 20)
        .read_to_string(&mut text)
        .ok()?;
    serde_json::from_str(&text).ok()
}

/// The panel says when a limit resets in words. Claude Code keeps the answer
/// it is from in its config, with exact times and any saved resets.
fn exact(info: &mut Value, config: &Value, now: i64) {
    let cached = &config["cachedUsageUtilization"];
    let account = &config["oauthAccount"]["accountUuid"];
    if !account.is_string() || cached["accountUuid"] != *account {
        return;
    }
    let usage = &cached["utilization"];
    for limit in info["limits"].as_array_mut().into_iter().flatten() {
        let (minutes, window) = match limit["label"].as_str() {
            Some("Session") => (300, &usage["five_hour"]),
            Some("Weekly") => (10080, &usage["seven_day"]),
            Some("Sonnet weekly") => (10080, &usage["seven_day_sonnet"]),
            _ => {
                let mut rows = usage["limits"].as_array().into_iter().flatten();
                let model = rows.find(|row| row["kind"] == "weekly_scoped");
                (10080, model.unwrap_or(&Value::Null))
            }
        };
        limit["minutes"] = minutes.into();
        // One that has passed is from an earlier answer.
        if let Some(reset) = limits::seconds(&window["resets_at"]).filter(|t| *t > now) {
            limit["reset"] = reset.into();
        }
    }
    let first = |grant: &Value, keys: &[&str]| {
        let mut found = keys.iter().map(|key| &grant[*key]);
        found.find(|v| !v.is_null()).cloned()
    };
    let grants = usage["cedar_ember"]["grants"].as_array();
    let mut items = Vec::new();
    let mut count = 0;
    for grant in grants.into_iter().flatten() {
        let left = first(grant, &["resets_left", "resets_remaining", "remaining"]);
        let expires = first(grant, &["expires_at", "ends_at", "use_by"]);
        let expires = expires.and_then(|time| limits::seconds(&time));
        let left = left.and_then(|n| n.as_u64()).unwrap_or(1);
        if left > 0 && expires.is_none_or(|t| t > now) {
            count += left;
            items.push(json!({"id": grant["id"], "expires": expires}));
        }
    }
    // Claude Code lists none where it can't offer them, so that isn't a zero.
    if count > 0 {
        items.sort_by_key(|item| item["expires"].as_i64().unwrap_or(i64::MAX));
        info["resets"] = json!({"count": count, "items": items});
    }
}

/// A folder Claude Code already trusts: the current one if it qualifies,
/// otherwise the first trusted project that still exists. Claude opens /usage
/// only in a trusted folder. Safe mode keeps that folder's CLAUDE.md, hooks,
/// settings and MCP servers off, and RigRune never adds trust itself.
fn trusted_folder(home: &Path) -> Option<PathBuf> {
    let d = config(home)?;
    let projects = d["projects"].as_object()?;
    let trusted = |p: &Path| {
        projects
            .get(p.to_str()?)
            .is_some_and(|v| v["hasTrustDialogAccepted"] == true)
            .then_some(())
    };
    let usable = |p: &Path| p.is_absolute() && fs::metadata(p).is_ok_and(|m| m.is_dir());
    std::env::current_dir()
        .ok()
        .filter(|cwd| trusted(cwd).is_some())
        .or_else(|| {
            projects
                .iter()
                .filter(|(_, v)| v["hasTrustDialogAccepted"] == true)
                .map(|(path, _)| PathBuf::from(path))
                .find(|p| usable(p))
        })
}

fn screen(bin: &Path, is_kiro: bool, folder: Option<&Path>) -> Result<String> {
    // Only the freshly created empty directory is trusted, for this Kiro
    // invocation. Claude runs in safe mode in a folder it already trusts.
    let temp = if is_kiro {
        Some(tempfile::tempdir()?)
    } else {
        None
    };
    let timeout = if is_kiro { 22 } else { 12 };
    let args = if is_kiro {
        "chat --v3 --trust-workspace"
    } else {
        "--safe-mode --strict-mcp-config /usage"
    };
    let size = "stty rows 50 cols 132";
    let script = crate::system::tool("script");
    // The two systems have a different `script`.
    let mut cmd = if crate::system::MACOS {
        let mut cmd = crate::system::limited(&script, 1, timeout);
        cmd.args(["-q", "/dev/null", "/bin/sh", "-c"])
            .arg(format!(r#"{size}; exec "$RR_CLI" {args}"#));
        cmd
    } else {
        let mut cmd = Command::new(script);
        cmd.arg("-qefc")
            .arg(format!(
                r#"{size}; exec "$RR_TIMEOUT" --foreground -k 1 {timeout} "$RR_CLI" {args}"#
            ))
            .arg("/dev/null")
            .env("RR_TIMEOUT", crate::system::tool("timeout"));
        cmd
    };
    if let Some(dir) = temp.as_ref().map(|t| t.path()).or(folder) {
        cmd.current_dir(dir);
    }
    let mut child = cmd
        .env("RR_CLI", bin)
        .env("SHELL", "/bin/sh")
        .env("TERM", "xterm-256color")
        .env("DISABLE_AUTOUPDATER", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut input = child.stdin.take().unwrap();
    let mut stream = child.stdout.take().unwrap().take(2_000_000);
    let mut terminal = vt100::Parser::new(50, 132, 0);
    let mut buf = [0; 16384];
    let mut stage = 0;
    while let Ok(n) = stream.read(&mut buf) {
        if n == 0 {
            break;
        }
        terminal.process(&buf[..n]);
        let view = terminal.screen().contents();
        if view.contains("Trust this workspace?") || view.contains("Quick safety check:") {
            break;
        }
        if is_kiro {
            if stage == 0 && view.contains("ask a question or describe a task") {
                let _ = input.write_all(b"/usage");
                stage = 1;
            } else if stage == 1 && view.contains("Show plan usage and billing information") {
                let _ = input.write_all(b"\r");
                stage = 2;
            } else if stage == 2 && view.contains("covered in plan") {
                break;
            }
        } else if view.contains("contributing")
            || (view.contains("% used") && view.contains("Usage credits"))
        {
            break;
        }
    }
    let _ = input.write_all(b"\x03\x03");
    drop(input);
    drop(temp);
    thread::spawn(move || {
        let _ = std::io::copy(&mut stream, &mut std::io::sink());
        let _ = child.wait();
    });
    Ok(terminal.screen().contents())
}
pub(super) fn add_limits(info: &mut Value, bin: &Path, home: &Path, name: &str) {
    let is_kiro = name == "kiro-cli";
    let folder = if is_kiro {
        None
    } else {
        let Some(folder) = trusted_folder(home) else {
            info["limitsNote"] = json!(UNTRUSTED);
            return;
        };
        Some(folder)
    };
    let Ok(output) = screen(bin, is_kiro, folder.as_deref()) else {
        return;
    };
    if !is_kiro && (output.contains("Trust this") || output.contains("Quick safety check")) {
        info["limitsNote"] = json!(UNTRUSTED);
        return;
    }
    if is_kiro {
        if let Some(details) = kiro(&output) {
            info["plan"] = details["plan"].clone();
            info["limits"] = details["limits"].clone()
        }
    } else {
        info["limits"] = json!(claude(&output));
        if let Some(config) = config(home) {
            exact(info, &config, limits::now());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_only_quota_windows_from_usage_panels() {
        let limits = claude(
            "Current session\n0% used\nCurrent week (all models)\n█████ 63% used\nResets Dec 20, 3am · day 3 of 7\nWhat's contributing to your usage?\n100% used",
        );
        assert_eq!(limits.len(), 2);
        assert_eq!(limits[1]["percent"], 63.0);
        assert_eq!(limits[1]["resetLabel"], "Resets Dec 20, 3am");
        let credits=kiro("Estimated Usage | resets on 2027-01-01 | KIRO STUDENT\nCredits (25.00 of 1,000 covered in plan)").unwrap();
        assert_eq!(credits["limits"][0]["percent"], 2.5);
        assert_eq!(credits["limits"][0]["reset"], 1798761600);
        assert!(kiro("Loading usage").is_none());
        assert!(claude("Accessing workspace").is_empty());
    }

    #[test]
    fn claude_config_gives_exact_times_and_saved_resets() {
        let mut config = json!({
            "oauthAccount": {"accountUuid": "a"},
            "cachedUsageUtilization": {"accountUuid": "a", "utilization": {
                "five_hour": {"resets_at": "2026-12-26T06:30:00+00:00"},
                "seven_day": {"resets_at": "2026-12-26T19:00:00+00:00"},
                "cedar_ember": {"grants": [
                    {"id": "g", "resets_left": 2, "expires_at": "2027-01-02T00:00:00Z"},
                    {"id": "old", "expires_at": "2026-12-01T00:00:00Z"},
                ]},
            }},
        });
        let now = 1798270000;
        let shown = json!({"limits": [
            {"label": "Session", "percent": 1.0},
            {"label": "Weekly", "percent": 43.0},
        ]});
        let mut info = shown.clone();
        exact(&mut info, &config, now);
        // This session's window started after the answer Claude kept.
        assert!(info["limits"][0]["reset"].is_null());
        assert_eq!(info["limits"][1]["reset"], 1798311600);
        assert_eq!(info["limits"][1]["minutes"], 10080);
        assert_eq!(info["resets"]["count"], 2);
        assert_eq!(info["resets"]["items"].as_array().unwrap().len(), 1);
        // It is the answer for another account after a switch.
        config["oauthAccount"]["accountUuid"] = json!("b");
        let mut info = shown.clone();
        exact(&mut info, &config, now);
        assert_eq!(info, shown);
    }

    #[test]
    fn panel_is_read_from_a_terminal_of_the_right_size() -> Result<()> {
        if !crate::system::has("script") {
            return Ok(());
        }
        let dir = tempfile::tempdir()?;
        let (source, bin) = (dir.path().join("source"), dir.path().join("claude"));
        fs::write(
            &source,
            "#!/bin/sh\nstty size\necho \"$*\"\nprintf 'Current session\\n42%% used\\ncontributing'\nread -r x\n",
        )?;
        // Another test may fork while this process has the file open to write.
        let installed = Command::new("install")
            .args(["-m", "700"])
            .args([&source, &bin])
            .status()?;
        assert!(installed.success());
        let text = screen(&bin, false, Some(dir.path()))?;
        assert!(text.contains("50 132"), "{text}");
        assert!(text.contains("--safe-mode --strict-mcp-config /usage"));
        assert_eq!(claude(&text)[0]["percent"], 42.0);
        Ok(())
    }

    #[test]
    fn quota_runs_in_a_folder_claude_already_trusts() -> Result<()> {
        if std::env::var_os("CLAUDE_CONFIG_DIR").is_some() {
            return Ok(());
        }
        let home = tempfile::tempdir()?;
        let path = |name: &str| home.path().join(name);
        fs::create_dir(path("kept"))?;
        fs::create_dir(path("other"))?;
        let mut projects = serde_json::Map::new();
        for (name, accepted) in [("gone", true), ("other", false), ("kept", true)] {
            projects.insert(
                path(name).to_string_lossy().into_owned(),
                json!({"hasTrustDialogAccepted": accepted}),
            );
        }
        let config = path(".claude.json");
        fs::write(&config, json!({ "projects": projects }).to_string())?;
        assert_eq!(trusted_folder(home.path()), Some(path("kept")));
        fs::write(&config, "{}")?;
        assert_eq!(trusted_folder(home.path()), None);
        Ok(())
    }
}
