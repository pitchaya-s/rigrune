//! Linux Secret Service. Change the lookup attributes only. This adapter
//! never opens a secret session, retrieves a value or puts it on a command line.
use super::*;
use std::process::Command;

pub(super) struct Keyring {
    unified: bool,
}
#[cfg(not(test))]
const SERVICE: &str = "gemini";
#[cfg(test)]
const SERVICE: &str = "rigrune-test-only";
const ITEM: &str = "org.freedesktop.Secret.Item";
fn call(verb: &str, args: &[&str]) -> Result<Value> {
    let output = Command::new(crate::system::tool("busctl"))
        .args([
            "--user",
            "--timeout=4s",
            "--json=short",
            verb,
            "org.freedesktop.secrets",
        ])
        .args(args)
        .output()
        .context("Linux Secret Service is unavailable")?;
    ensure!(
        output.status.success(),
        "Keyring unavailable or locked. Unlock it and retry."
    );
    if output.stdout.is_empty() {
        return Ok(Value::Null);
    }
    Ok(serde_json::from_slice::<Value>(&output.stdout)?["data"].take())
}
impl Keyring {
    pub(super) fn new(home: &Path) -> Self {
        Self {
            unified: home.join(".gemini/antigravity-unified-session").exists(),
        }
    }
    fn username(&self, slot: Option<&str>) -> String {
        let base = if self.unified {
            "antigravity-unified"
        } else {
            "antigravity"
        };
        match slot {
            None => base.into(),
            Some(id) => format!("rigrune-{base}-{id}"),
        }
    }
    pub(super) fn stamp(&self, slot: Option<&str>) -> Result<Option<String>> {
        let result = call(
            "call",
            &[
                "/org/freedesktop/secrets",
                "org.freedesktop.Secret.Service",
                "SearchItems",
                "a{ss}",
                "2",
                "service",
                SERVICE,
                "username",
                &self.username(slot),
            ],
        )?;
        let (items, locked) = parse_items(&result)?;
        ensure!(
            locked.is_empty() && items.len() <= 1,
            "Ambiguous or locked Antigravity sign-in. Use native sign-in."
        );
        Ok(items.first().cloned())
    }
    pub(super) fn relabel(&self, path: &str, to: Option<&str>) -> Result<()> {
        let value = call("get-property", &[path, ITEM, "Attributes"])?;
        let attrs = value
            .as_object()
            .context("Unsupported keyring attributes")?;
        let user = self.username(to);
        let size = attrs.len().to_string();
        let mut args = vec![path, ITEM, "Attributes", "a{ss}", &size];
        for (k, v) in attrs {
            args.push(k);
            args.push(if k == "username" {
                &user
            } else {
                v.as_str().context("Invalid keyring attribute")?
            });
        }
        ensure!(
            attrs.contains_key("username") && value["service"] == SERVICE,
            "Antigravity item changed"
        );
        call("set-property", &args)?;
        ensure!(
            self.stamp(to)?.as_deref() == Some(path),
            "Could not verify keyring selection"
        );
        Ok(())
    }
}
fn parse_items(result: &Value) -> Result<(Vec<String>, Vec<String>)> {
    serde_json::from_value(result.clone()).context("Unsupported keyring response")
}
