// These two CLIs only expose their plan windows in an interactive /usage
// panel. Parse just the named rows, never return the terminal transcript.
use super::*;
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
        json!({"plan":plan.trim(),"limits":[{"label":"Monthly credits","percent":(1000.*number(used)?/max).round()/10.,"detail":format!("{used} / {cap} credits"),"resetLabel":format!("Resets {}",date.trim())}]}),
    )
}

fn screen(bin: &Path, is_kiro: bool) -> Result<String> {
    // Only the freshly created empty directory is trusted, for this Kiro
    // invocation. Claude runs in safe mode and must already trust its cwd.
    let temp = if is_kiro {
        Some(tempfile::tempdir()?)
    } else {
        None
    };
    let mut cmd = Command::new("/usr/bin/script");
    if let Some(dir) = &temp {
        cmd.current_dir(dir.path());
    }
    let args = if is_kiro {
        "chat --v3 --trust-workspace"
    } else {
        "--safe-mode --strict-mcp-config /usage"
    };
    let timeout = if is_kiro { 22 } else { 12 };
    let mut child=cmd.env("RR_CLI",bin).env("SHELL","/bin/sh").env("TERM","xterm-256color").env("DISABLE_AUTOUPDATER","1")
 .args(["-qefc",&format!(r#"stty rows 50 cols 132; exec /usr/bin/timeout --foreground -k 1 {timeout} "$RR_CLI" {args}"#),"/dev/null"])
 .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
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
pub(super) fn add_limits(info: &mut Value, bin: &Path, name: &str) {
    let is_kiro = name == "kiro-cli";
    let Ok(output) = screen(bin, is_kiro) else {
        return;
    };
    if is_kiro {
        if let Some(details) = kiro(&output) {
            info["plan"] = details["plan"].clone();
            info["limits"] = details["limits"].clone()
        }
    } else {
        info["limits"] = json!(claude(&output));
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
        assert!(kiro("Loading usage").is_none());
        assert!(claude("Accessing workspace").is_empty());
    }
}
