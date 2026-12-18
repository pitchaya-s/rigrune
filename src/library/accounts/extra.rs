use super::*;
use std::collections::BTreeSet;

// Never forward CLI output, arbitrary config values, labels, or secrets.
fn provider_names(root: &Value) -> Vec<String> {
    root.as_object()
        .into_iter()
        .flat_map(|m| m.iter())
        .filter(|(k, v)| {
            !v.is_null()
                && !v.as_array().is_some_and(Vec::is_empty)
                && k.len() <= 48
                && k.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        })
        .map(|(k, _)| k.clone())
        .collect()
}

fn load(home: &Path, file: &str) -> Value {
    crate::inventory::read_text(&home.join(file))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn editor(home: &Path, name: &str) -> Result<Value> {
    let product = if name == "windsurf" {
        "Windsurf"
    } else {
        "Cursor"
    };
    let path = home.join(format!(".config/{product}/User/globalStorage/state.vscdb"));
    ensure!(
        path.is_file() && !path.is_symlink(),
        "No local editor state"
    );
    let db =
        rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let query = if name == "windsurf" {
        "SELECT json_extract(value,'$.email') FROM ItemTable WHERE key='windsurfAuthStatus' AND json_valid(value)"
    } else {
        "SELECT value FROM ItemTable WHERE key='cursorAuth/cachedEmail'"
    };
    let email: String = db.query_row(query, [], |r| r.get(0))?;
    ensure!(email.contains('@') && email.len() <= 254, "No saved email");
    Ok(json!({"name":email,"method":"Saved editor account"}))
}

pub(super) fn status(bin: Option<&Path>, home: &Path, name: &str) -> Result<Value> {
    let mut providers = BTreeSet::new();
    let mut saved = provider_identity::Saved::default();
    match name {
        "cursor-agent" | "windsurf" => return editor(home, name),
        "amp" => {
            let output = command(bin.context("Missing Amp")?, home)
                .args(["account", "list", "--json"])
                .output()?;
            ensure!(output.status.success(), "Amp unavailable");
            let data: Value = serde_json::from_slice(&output.stdout)?;
            let list = data["accounts"].as_array().context("No account list")?;
            let active = list
                .iter()
                .find(|v| v["active"] == true || v["isActive"] == true)
                .or_else(|| if list.len() == 1 { list.first() } else { None });
            if let Some(account) = active {
                let email = account["email"]
                    .as_str()
                    .or_else(|| account["username"].as_str());
                return Ok(json!({"name":email,"method":"Saved Amp account"}));
            }
            return Ok(if list.is_empty() {
                json!({"connected":false})
            } else {
                json!({"saved":true})
            });
        }
        "hermes" | "pi" => {
            let data = if name == "hermes" {
                load(home, ".hermes/auth.json")["credential_pool"].take()
            } else {
                load(home, ".pi/agent/auth.json")
            };
            for provider in provider_names(&data) {
                let entry = &data[&provider];
                if let Some(pool) = entry.as_array() {
                    for profile in pool {
                        saved.record(&provider, profile);
                    }
                } else {
                    saved.record(&provider, entry);
                }
                providers.insert(provider);
            }
        }
        "openclaw" => {
            let root = home.join(".openclaw/agents");
            if !root.is_symlink()
                && let Ok(dirs) = std::fs::read_dir(root)
            {
                for dir in dirs
                    .flatten()
                    .filter(|d| d.file_type().is_ok_and(|t| t.is_dir()))
                {
                    let data = load(&dir.path(), "agent/auth-profiles.json");
                    for v in data["profiles"]
                        .as_object()
                        .into_iter()
                        .flat_map(|m| m.values())
                    {
                        if let Some(p) = v["provider"].as_str().filter(|s| s.len() <= 48) {
                            saved.record(p, v);
                            providers.insert(p.to_owned());
                        }
                    }
                }
            }
        }
        "goose" => {
            if let Ok(cfg) = crate::inventory::read_text(&home.join(".config/goose/config.yaml")) {
                for line in cfg.lines() {
                    if let Some(p) = line.strip_prefix("GOOSE_PROVIDER:") {
                        let p = p.trim().trim_matches(['"', '\'']);
                        if !p.is_empty()
                            && p.len() <= 48
                            && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                        {
                            providers.insert(p.to_owned());
                        }
                    }
                }
            }
        }
        "grok" => return Ok(json!({"saved":home.join(".grok/auth.json").is_file()})),
        "cline" => return Ok(json!({"saved":home.join(".cline/data/globalState.json").is_file()})),
        _ => bail!("No adapter"),
    }
    Ok(saved.attach(json!({"providers":providers})))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn provider_metadata_excludes_credentials_and_profile_labels() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let home = tmp.path();
        for (name, path, data) in [
            (
                "pi",
                ".pi/agent/auth.json",
                json!({"anthropic":{"type":"api_key","key":"hidden"}}),
            ),
            (
                "hermes",
                ".hermes/auth.json",
                json!({"credential_pool":{"anthropic":[{"label":"hidden","access_token":"hidden"}]}}),
            ),
            (
                "openclaw",
                ".openclaw/agents/main/agent/auth-profiles.json",
                json!({"profiles":{"anthropic:hidden":{"provider":"anthropic","token":"hidden"}}}),
            ),
        ] {
            let path = home.join(path);
            std::fs::create_dir_all(path.parent().unwrap())?;
            std::fs::write(path, data.to_string())?;
            assert_eq!(
                status(None, home, name)?,
                json!({"providers":["anthropic"]})
            );
        }
        Ok(())
    }
    #[test]
    fn editor_metadata_only_returns_saved_email() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        for (product, tool, key, val) in [
            (
                "Cursor",
                "cursor-agent",
                "cursorAuth/cachedEmail",
                "demo@example.test",
            ),
            (
                "Windsurf",
                "windsurf",
                "windsurfAuthStatus",
                r#"{"email":"demo@example.test","token":"hidden"}"#,
            ),
        ] {
            let dir = tmp
                .path()
                .join(".config")
                .join(product)
                .join("User/globalStorage");
            std::fs::create_dir_all(&dir)?;
            let db = rusqlite::Connection::open(dir.join("state.vscdb"))?;
            db.execute_batch("CREATE TABLE ItemTable(key,value)")?;
            db.execute("INSERT INTO ItemTable VALUES(?1,?2)", [key, val])?;
            assert_eq!(
                status(None, tmp.path(), tool)?,
                json!({"name":"demo@example.test","method":"Saved editor account"})
            );
        }
        Ok(())
    }
}
