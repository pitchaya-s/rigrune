//! Display only explicit profile metadata. Configured accounts may rotate
//! across requests, so a saved email is never a claim of a live session.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

fn email(value: &Value) -> Option<&str> {
    let email = value.as_str()?.trim();
    let (user, domain) = email.split_once('@')?;
    (!user.is_empty()
        && domain.contains('.')
        && !domain.contains('@')
        && email.len() <= 254
        && !email.chars().any(|c| c.is_whitespace() || c.is_control()))
    .then_some(email)
}

#[derive(Default)]
pub(super) struct Saved(BTreeMap<String, BTreeSet<String>>);
impl Saved {
    pub(super) fn record(&mut self, provider: &str, profile: &Value) {
        if let Some(address) = email(&profile["email"]) {
            self.0
                .entry(provider.into())
                .or_default()
                .insert(address.into());
        }
    }
    pub(super) fn attach(self, mut info: Value) -> Value {
        if !self.0.is_empty() {
            info["providerEmails"] = json!(self.0);
        }
        info
    }
}
fn read(path: &Path) -> Value {
    crate::inventory::read_text(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}
pub(super) fn for_cli(home: &Path, tool: &str, providers: &[String]) -> Saved {
    let root = |var: &str, fallback: &str| {
        std::env::var_os(var)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(fallback))
    };
    let data = read(
        &root("XDG_DATA_HOME", ".local/share")
            .join(tool)
            .join("auth.json"),
    );
    let mut saved = Saved::default();
    for label in providers {
        let id = match label.as_str() {
            "OpenAI" => "openai",
            "Anthropic" => "anthropic",
            "Google" => "google",
            "GitHub Copilot" => "github-copilot",
            "OpenRouter" => "openrouter",
            _ => continue,
        };
        let entry = &data[id];
        if entry["type"] != "oauth" {
            continue;
        }
        saved.record(label, entry);
        if tool == "opencode" && id == "google" && email(&entry["email"]).is_none() {
            let config =
                root("XDG_CONFIG_HOME", ".config").join("opencode/antigravity-accounts.json");
            let accounts = read(&config);
            for profile in accounts["accounts"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|a| a["enabled"] != false)
            {
                saved.record(label, profile);
            }
        }
    }
    saved
}

pub(super) fn kilo(bin: &Path, home: &Path) -> Value {
    let Ok(out) = command(bin, home)
        .args(["profile", "--json", "--pure"])
        .stderr(Stdio::piped())
        .output()
    else {
        return json!({});
    };
    kilo_status(out.status.success(), &out.stdout, &out.stderr)
}
fn kilo_status(success: bool, stdout: &[u8], stderr: &[u8]) -> Value {
    if success {
        if let Ok(data) = serde_json::from_slice::<Value>(stdout)
            && let Some(address) = email(&data["email"])
        {
            return json!({"name":address,"connected":true,"method":"Kilo Gateway"});
        }
    } else if [stdout, stderr].iter().any(|line| {
        let message = String::from_utf8_lossy(line);
        message.contains("Not authenticated with Kilo Gateway")
            || message.contains("Not signed in to Kilo.")
    }) {
        return json!({"connected":false,"method":"Kilo Gateway"});
    }
    json!({})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kilo_projects_only_the_signed_in_address() {
        assert_eq!(
            kilo_status(
                true,
                br#"{"email":"dev@example.test","name":"private","team":"private","balance":29}"#,
                b""
            ),
            json!({"connected":true,"name":"dev@example.test","method":"Kilo Gateway"})
        );
        assert_eq!(
            kilo_status(false, b"", b"Not authenticated with Kilo Gateway")["connected"],
            false
        );
        assert_eq!(kilo_status(false, b"", b"network unavailable"), json!({}));
        assert_eq!(
            kilo_status(true, br#"{"email":"bad value"}"#, b""),
            json!({})
        );
    }
    #[test]
    fn deduplicate_explicit_metadata_and_ignore_unknown_fields() {
        let mut saved = Saved::default();
        for _ in 0..2 {
            saved.record(
                "Google",
                &json!({"email":"test@example.org","label":"private","refreshToken":"private"}),
            );
        }
        saved.record("Other", &json!({"label":"foo@example.org"}));
        assert_eq!(
            saved.attach(json!({})),
            json!({"providerEmails":{"Google":["test@example.org"]}})
        );
    }
}
