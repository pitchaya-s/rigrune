use super::*;
use crate::library::accounts::TOOLS;
use anyhow::{Context, ensure};
use serde_json::json;

pub(super) struct Client {
    pub host: Option<String>,
    pub identity: Option<String>,
    pub json: bool,
}
impl Client {
    pub fn new(host: Option<String>, mut identity: Option<String>, json: bool) -> Result<Self> {
        if let Some(alias) = &host
            && identity.is_none()
        {
            identity = preferences()?["machines"]
                .as_array()
                .and_then(|items| items.iter().find(|m| m["alias"] == *alias))
                .and_then(|v| v["identity"].as_str())
                .map(str::to_owned);
        }
        Ok(Self {
            host,
            identity,
            json,
        })
    }
    pub fn name(&self) -> &str {
        self.host.as_deref().unwrap_or("local")
    }
    pub fn key(&self) -> String {
        json!([
            self.host.as_deref().unwrap_or(""),
            self.identity.as_deref().unwrap_or("local")
        ])
        .to_string()
    }
    pub fn call(&self, req: Request) -> Result<Value> {
        let review = match &req {
            Request::McpConsolidate { review, .. }
            | Request::McpMode { review, .. }
            | Request::McpEditConfig { review, .. }
            | Request::Batch { review, .. }
            | Request::Switch { review, .. }
            | Request::Refresh { review, .. }
            | Request::Compat { review, .. }
            | Request::DeleteResources { review, .. }
            | Request::Edit { review, .. } => review.clone(),
            _ => None,
        };
        let outcome = if let Request::Outcome { id } = &req {
            Some(id.clone())
        } else {
            None
        };
        if let Some(id) = &review {
            set(&format!("pending:{}:{id}", self.key()), json!(id))?;
        }
        let response = dispatch(req, self.host.clone(), self.identity.clone());
        // A lost SSH reply can follow a successful commit.
        if let Some(id) = review.or(outcome)
            && (response.is_ok() || self.host.is_none())
        {
            let _ = set(&format!("pending:{}:{id}", self.key()), Value::Null);
        }
        response
    }
    pub fn version(&self, version: Option<u64>) -> Result<u64> {
        if let Some(v) = version {
            return Ok(v);
        }
        self.call(Request::Scan)?["version"]
            .as_u64()
            .context("Missing catalog revision")
    }
    pub fn print(&self, data: &Value) -> Result<()> {
        if self.json {
            write_line(data)
        } else {
            write_line(serde_json::to_string_pretty(data)?)
        }
    }
    pub fn machines(&self, all: bool, prefs: &Value) -> Result<Vec<Client>> {
        ensure!(
            !all || self.host.is_none(),
            "Choose either --all-machines or --ssh"
        );
        let mut clients = vec![Client {
            host: self.host.clone(),
            identity: self.identity.clone(),
            json: self.json,
        }];
        if all {
            for m in prefs["machines"].as_array().into_iter().flatten() {
                clients.push(Client {
                    host: Some(text(&m["alias"]).into()),
                    identity: Some(text(&m["identity"]).into()),
                    json: self.json,
                });
            }
        }
        Ok(clients)
    }
}
pub(super) fn write_line(line: impl std::fmt::Display) -> Result<()> {
    if let Err(e) = writeln!(std::io::stdout().lock(), "{line}")
        && e.kind() != std::io::ErrorKind::BrokenPipe
    {
        return Err(e.into());
    }
    Ok(())
}
pub(super) fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
pub(super) fn safe(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect()
}
pub(super) fn preferences() -> Result<Value> {
    Library::local()?.preferences(None)
}
pub(super) fn set(key: &str, value: Value) -> Result<()> {
    Library::local()?.preferences(Some([(key.to_owned(), value)].into_iter().collect()))?;
    Ok(())
}
pub(super) fn tool(s: &str) -> Result<(&'static str, &'static str)> {
    let norm = |s: &str| s.to_ascii_lowercase().replace([' ', '-', '_'], "");
    let key = norm(s);
    TOOLS
        .into_iter()
        .find(|(name, bin)| norm(name) == key || norm(bin) == key)
        .with_context(|| format!("Unknown harness {s}. Run rigrune harnesses."))
}
pub(super) fn enabled(names: &[String], prefs: &Value) -> Result<Vec<String>> {
    if !names.is_empty() {
        return names.iter().map(|n| Ok(tool(n)?.0.to_owned())).collect();
    }
    let mut tools = TOOLS
        .iter()
        .map(|(name, _)| name.to_string())
        .collect::<Vec<_>>();
    if let Some(order) = prefs["harness:order"].as_array() {
        tools.sort_by_key(|s| order.iter().position(|v| v == s).unwrap_or(usize::MAX))
    }
    if let Some(hidden) = prefs["deploy:hidden-harnesses"].as_array() {
        tools.retain(|s| !hidden.contains(&json!(s)))
    }
    Ok(tools)
}
pub(super) fn input() -> Result<String> {
    let mut data = String::new();
    std::io::stdin()
        .take(16_000_001)
        .read_to_string(&mut data)?;
    ensure!(data.len() <= 16_000_000, "Input exceeds 16 MB");
    Ok(data)
}
pub(super) fn read_json<T: serde::de::DeserializeOwned>() -> Result<T> {
    let data = input()?;
    crate::mcp::unique_json(&data)?;
    Ok(serde_json::from_str(&data)?)
}
pub(super) fn confirm(question: &str, yes: bool) -> Result<()> {
    use std::io::IsTerminal;
    if yes {
        return Ok(());
    }
    ensure!(
        std::io::stdin().is_terminal(),
        "{} Pass --yes to confirm.",
        safe(question)
    );
    eprint!("{} [y/N] ", safe(question));
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    ensure!(
        matches!(line.trim().to_lowercase().as_str(), "y" | "yes"),
        "Cancelled"
    );
    Ok(())
}
