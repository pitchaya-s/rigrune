use super::*;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

fn reset(value: &Value) -> Option<i64> {
    OffsetDateTime::parse(value.as_str()?, &Rfc3339)
        .ok()
        .map(|d| d.unix_timestamp())
}

fn percent(remaining: f64) -> f64 {
    ((100. - remaining).clamp(0., 100.) * 10.).round() / 10.
}

fn agy_limits(data: &Value) -> Vec<Value> {
    let mut limits = Vec::new();
    for group in data["groups"].as_array().into_iter().flatten() {
        for bucket in group["buckets"].as_array().into_iter().flatten() {
            let Some(fraction) = bucket["remaining_fraction"].as_f64() else {
                continue;
            };
            let name = group["name"].as_str().unwrap_or("Models");
            let window = bucket["window"].as_str().unwrap_or("quota");
            limits.push(json!({"label":format!("{name} · {window}"),"percent":percent(fraction*100.),"reset":reset(&bucket["reset_time"])}));
        }
    }
    limits
}
fn agy_email(status: &str) -> Option<&str> {
    let email = status
        .lines()
        .find_map(|line| line.trim().strip_prefix("Signed in as "))?
        .split_whitespace()
        .next()?;
    let (user, domain) = email.split_once('@')?;
    (!user.is_empty()
        && domain.contains('.')
        && !domain.contains('@')
        && email.len() <= 254
        && !email.chars().any(char::is_control))
    .then_some(email)
}

pub(super) fn agy(bin: &Path, home: &Path, quota: bool) -> Result<Value> {
    let name = command(bin, home)
        .args(["login", "--status"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| agy_email(std::str::from_utf8(&out.stdout).ok()?).map(str::to_owned));
    if !quota {
        return Ok(json!({"connected":name.is_some(),"name":name}));
    }
    let limits = command(bin, home)
        .args(["usage", "--json"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| serde_json::from_slice::<Value>(&out.stdout).ok())
        .map(|d| agy_limits(&d["command"]["data"]))
        .unwrap_or_default();
    ensure!(name.is_some() || !limits.is_empty(), "No Antigravity data");
    Ok(json!({"connected":true,"name":name,"limits":limits}))
}

fn copilot_limits(data: &Value) -> Vec<Value> {
    let mut limits = Vec::new();
    for (key, label) in [
        ("premium_interactions", "Plan"),
        ("chat", "Chat"),
        ("completions", "Completions"),
    ] {
        let v = &data["quotaSnapshots"][key];
        if v["isUnlimitedEntitlement"] == true || v["hasQuota"] == false {
            continue;
        }
        let Some(left) = v["remainingPercentage"].as_f64() else {
            continue;
        };
        let unit = if v["tokenBasedBilling"] == true {
            "AI credits"
        } else {
            "requests"
        };
        let detail = v["usedRequests"]
            .as_f64()
            .zip(v["entitlementRequests"].as_f64())
            .map(|(used, max)| format!("{used} / {max} {unit}"));
        limits.push(json!({"label":label,"percent":percent(left),"detail":detail,"reset":reset(&v["resetDate"])}))
    }
    limits
}

// The Copilot SDK uses length-prefixed JSON-RPC on stdio. Ask the CLI
// about its active user without starting an agent session.
pub(super) fn copilot(bin: &Path, home: &Path) -> Result<Value> {
    let mut child = command(bin, home)
        .args([
            "--headless",
            "--stdio",
            "--no-auto-update",
            "--disable-builtin-mcps",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut stdin = child.stdin.take().unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut rpc = |id: u8, method: &str| -> Result<Value> {
        use std::io::Read;
        let body = json!({"id":id,"jsonrpc":"2.0","method":method,"params":{}}).to_string();
        write!(stdin, "Content-Length: {}\r\n\r\n{}", body.len(), body)?;
        loop {
            let mut size = None;
            loop {
                let mut header = String::new();
                ensure!(reader.read_line(&mut header)? > 0, "Copilot stopped");
                if header.trim().is_empty() {
                    break;
                }
                if let Some(n) = header.strip_prefix("Content-Length:") {
                    size = Some(n.trim().parse::<usize>()?)
                }
            }
            let n = size.context("No length")?;
            ensure!(n < 2_000_000, "Unexpected response size");
            let mut frame = vec![0; n];
            reader.read_exact(&mut frame)?;
            let msg: Value = serde_json::from_slice(&frame)?;
            if msg["id"] == id && msg.get("method").is_none() {
                return msg
                    .get("result")
                    .cloned()
                    .context("Copilot data unavailable");
            }
        }
    };
    let auth = rpc(1, "auth.getStatus");
    let quota = if auth.as_ref().is_ok_and(|a| a["isAuthenticated"] == true) {
        rpc(2, "account.getQuota").unwrap_or_default()
    } else {
        Value::Null
    };
    drop(stdin);
    let _ = child.wait();
    let a = auth?;
    Ok(json!({"connected":a["isAuthenticated"],"name":a["login"],"limits":copilot_limits(&quota)}))
}
pub(super) fn opencode(bin: &Path, home: &Path, tool: &str) -> Result<Value> {
    let (mut account, out) = std::thread::scope(|scope| {
        let profile = (tool == "kilo").then(|| scope.spawn(|| provider_identity::kilo(bin, home)));
        let out = command(bin, home).args(["auth", "list", "--pure"]).output();
        (
            profile
                .and_then(|job| job.join().ok())
                .unwrap_or_else(|| json!({})),
            out,
        )
    });
    let Ok(out) = out else { return Ok(account) };
    let mut providers = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Some(rest) = line.trim_start().strip_prefix('●') else {
            continue;
        };
        let label = rest
            .split('\x1b')
            .next()
            .unwrap_or_default()
            .trim()
            .trim_end_matches(" oauth")
            .trim_end_matches(" api");
        if !label.is_empty() && label.len() <= 80 && !providers.contains(&label.to_owned()) {
            providers.push(label.to_owned())
        }
    }
    let saved = provider_identity::for_cli(home, tool, &providers);
    account["providers"] = json!(providers);
    Ok(saved.attach(account))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn antigravity_only_reads_the_signed_in_email() {
        assert_eq!(
            agy_email("Signed in as example@test.dev (Google OAuth)\n"),
            Some("example@test.dev")
        );
        assert_eq!(agy_email("Sign in failed for example@test.dev"), None);
        assert_eq!(agy_email("Signed in as unknown"), None);
    }
    #[test]
    fn remaining_quota_is_converted_to_used_and_unlimited_is_omitted() {
        let limits = copilot_limits(
            &json!({"quotaSnapshots":{"chat":{"isUnlimitedEntitlement":true,"remainingPercentage":100},"premium_interactions":{"remainingPercentage":75,"entitlementRequests":200,"usedRequests":50,"tokenBasedBilling":true,"resetDate":"2027-01-01T00:00:00.000Z"}}}),
        );
        assert_eq!(limits.len(), 1);
        assert_eq!(limits[0]["percent"], 25.0);
        assert_eq!(limits[0]["reset"], 1798761600);
        assert_eq!(limits[0]["detail"], "50 / 200 AI credits");
        let limits = agy_limits(
            &json!({"groups":[{"name":"Gemini","buckets":[{"window":"weekly","remaining_fraction":0.932},{"window":"daily","remaining_fraction":0.5}]}]}),
        );
        assert_eq!(limits[0]["percent"], 6.8);
        assert_eq!(limits[1]["label"], "Gemini · daily");
    }
}
