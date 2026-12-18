//! Claude shares one document with MCP and other services. Only move
//! Claude's account fields. Unknown fields always stay on this computer.
use super::*;

fn parts(doc: &Value) -> (Value, Value) {
    let mut shared = doc.clone();
    let mut account = json!({});
    for key in [
        "claudeAiOauth",
        "organizationUuid",
        "trustedDeviceToken",
        "enterpriseGateway",
        "designOauth",
        "trustedDeviceEnrolledAfterRefusalAtMs",
        "cloudSessionsOauth",
    ] {
        if let Some(v) = shared.as_object_mut().unwrap().remove(key) {
            account[key] = v;
        }
    }
    (account, shared)
}
fn fingerprint(account: &Value) -> Result<String> {
    ensure!(
        account["claudeAiOauth"].is_object(),
        "Unsupported Claude sign-in"
    );
    Ok(format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(account)?)
    ))
}
pub(super) fn stamp(path: &Path, default: bool) -> Result<Option<String>> {
    let data = read(path)?.context("Claude sign-in changed")?;
    let (account, shared) = parts(&data);
    ensure!(
        default || shared == json!({}),
        "Unexpected shared data in a saved sign-in"
    );
    if default && account == json!({}) {
        return Ok(None);
    }
    Ok(Some(fingerprint(&account)?))
}
pub(super) fn transfer(live: &Path, saved: &Path, park: bool, expected: &str) -> Result<()> {
    let before = read(live)?;
    let (current, mut shared) = parts(&before.clone().unwrap_or_else(|| json!({})));
    let parked = read(saved)?;
    // The destination is durable before the source is cleared. Recovery
    // may find both copies after interruption, but only resumes if identical.
    let account = if park {
        &current
    } else {
        parked.as_ref().context("Missing saved Claude sign-in")?
    };
    ensure!(fingerprint(account)? == expected, "Claude sign-in changed");
    if park {
        if let Some(copy) = &parked {
            ensure!(copy == &current, "Another saved sign-in exists");
        } else {
            write(saved, &current)?;
        }
    } else {
        ensure!(
            current == json!({}) || current == *account,
            "Another Claude login is active"
        );
        shared
            .as_object_mut()
            .unwrap()
            .extend(account.as_object().unwrap().clone());
    }
    ensure!(
        read(live)? == before,
        "Claude modified its sign-in. Close Claude and retry."
    );
    write(live, &shared)?;
    ensure!(
        read(live)?.as_ref() == Some(&shared),
        "Claude sign-in changed during switch"
    );
    if !park {
        ensure!(read(saved)? == parked, "Saved sign-in changed");
        fs::remove_file(saved)?;
        fs::File::open(saved.parent().unwrap())?.sync_all()?;
    }
    Ok(())
}
