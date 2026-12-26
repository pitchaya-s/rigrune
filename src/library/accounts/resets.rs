//! Resets that OpenAI saved on an account. Each one refills the limits once,
//! and nobody can take it back.
use super::*;
use crate::library::limits;

/// How many there are, and the ones that Codex tells more about, the first to
/// expire first.
pub(super) fn codex(limits: &Value) -> Option<Value> {
    let saved = &limits["rateLimitResetCredits"];
    let count = saved["availableCount"].as_u64()?;
    let mut resets = json!({ "count": count });
    if let Some(credits) = saved["credits"].as_array() {
        let mut items = credits
            .iter()
            .filter(|c| c["status"] == "available")
            .map(|c| {
                json!({"id":c["id"],"title":c["title"],"granted":c["grantedAt"],"expires":c["expiresAt"]})
            })
            .collect::<Vec<_>>();
        items.sort_by_key(|item| item["expires"].as_i64().unwrap_or(i64::MAX));
        resets["items"] = items.into();
    }
    Some(resets)
}

/// Use the saved reset that expires first. `expected` is the account that
/// someone agreed to do this for.
pub(super) fn redeem(
    root: &Path,
    home: &Path,
    bin: &Path,
    expected: Option<&str>,
) -> Result<Value> {
    app_server(bin, home, 35, |ask| {
        let a = ask("account/read", json!({"refreshToken":false}))?;
        let email = a["account"]["email"].as_str().unwrap_or_default();
        ensure!(
            expected.is_none_or(|name| name.eq_ignore_ascii_case(email)),
            "Codex is signed in to another account now. Refresh and try again."
        );
        let account = email.to_lowercase();
        let saved = ask("account/rateLimits/read", json!({}))
            .ok()
            .and_then(|r| codex(&r))
            .context("Codex didn't say how many resets are saved. Try again later.")?;
        let count = saved["count"].as_u64().unwrap_or_default();
        let ids = saved["items"].as_array().map(|items| {
            let ids = items.iter().filter_map(|item| item["id"].as_str());
            ids.collect::<Vec<_>>()
        });
        let first = ids.as_ref().and_then(|ids| ids.first().copied());
        let settle = |used: Option<&str>| limits::settle(root, "Codex", &account, used);
        let (attempt, again) = limits::attempt(root, "Codex", &account, first)?;
        let credit = attempt.credit.as_deref();
        // The answer to the last try got lost, but its reset is gone.
        let went = |id: &str| {
            let all = ids.as_ref().filter(|ids| ids.len() as u64 == count);
            all.is_some_and(|ids| !ids.contains(&id))
        };
        if again && credit.is_some_and(went) {
            settle(credit)?;
            return Ok(json!({"outcome":"earlier","left":count}));
        }
        if count == 0 && !again {
            settle(None)?;
            bail!("There is no saved reset on this account");
        }
        let mut params = json!({"idempotencyKey":attempt.key});
        if let Some(id) = credit {
            params["creditId"] = id.into();
        }
        let answer = ask("account/rateLimitResetCredit/consume", params).ok();
        let outcome = answer.as_ref().and_then(|a| a["outcome"].as_str());
        match outcome {
            Some("reset") => {
                settle(credit.or(Some(&attempt.key)))?;
                Ok(json!({"outcome":"reset","left":count.saturating_sub(1)}))
            }
            Some("alreadyRedeemed") => {
                settle(credit.or(Some(&attempt.key)))?;
                Ok(json!({"outcome":"earlier","left":count}))
            }
            Some("nothingToReset") => {
                settle(None)?;
                bail!("Your limits have too much left for a reset. It is still saved.")
            }
            Some("noCredit") => {
                settle(None)?;
                bail!("There is no saved reset on this account")
            }
            // Keep the key. With it, a second try can't use a second reset.
            _ => bail!(
                "Codex didn't confirm the reset. Refresh to see whether your limits are full again. If they aren't, try once more: that can't use a second reset."
            ),
        }
    })
}
