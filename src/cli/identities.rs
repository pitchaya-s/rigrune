//! Identity view for accounts. A shared quota is a snapshot, not a counter.
use super::{client::*, *};
use serde_json::json;
use std::collections::BTreeMap;

#[derive(clap::Args, Default)]
pub(super) struct View {
    /// Merge matching identities across selected machines
    #[arg(long)]
    identities: bool,
    #[arg(long)]
    search: Option<String>,
    #[arg(long,value_parser=["active","saved","quota"])]
    status: Option<String>,
    #[arg(long,value_parser=["name","provider","usage","reset"])]
    sort: Option<String>,
}

fn limits(a: &Value) -> impl Iterator<Item = &Value> {
    a["limits"].as_array().into_iter().flatten()
}

fn merge(rows: &[Value], prefs: &Value) -> Vec<Value> {
    let mut output = Vec::<Value>::new();
    let mut index = BTreeMap::new();
    for row in rows {
        let tool = text(&row["tool"]);
        let machine = text(&row["machine"]);
        let linked = |name: &str| {
            rows.iter()
                .find(|r| r["machine"] == machine && r["tool"] == name)
        };
        if tool == "OpenCode"
            || tool == "Gemini CLI"
                && row["sharesAntigravityAccount"] == true
                && linked("Antigravity").is_some_and(|a| a["connected"] == true)
        {
            continue;
        }
        let mut accounts = Vec::new();
        if row["connected"] != false
            && (row["connected"] == true || row["name"].is_string() || limits(row).next().is_some())
        {
            accounts.push(row.clone());
        }
        for saved in row["savedAccounts"]
            .as_array()
            .into_iter()
            .flatten()
            .chain(row["remembered"].as_array().into_iter().flatten())
        {
            let name = saved.as_str().unwrap_or_else(|| text(&saved["name"]));
            if name.eq_ignore_ascii_case(text(&row["name"])) {
                continue;
            }
            let key = super::accounts::label_key(tool, name, saved["plan"].as_str());
            let display = prefs
                .get(&key)
                .or_else(|| prefs.get(super::accounts::label_key(tool, name, None)));
            accounts.push(json!({"tool":tool,"name":name,"plan":saved["plan"],"label":display,"inactive":true,"savedLogin":saved.is_object()}));
        }
        for mut a in accounts {
            let name = text(&a["name"]).to_lowercase();
            let key = json!([
                tool,
                name,
                text(&a["plan"]).to_lowercase(),
                name.is_empty().then_some(machine),
                a["inactive"] == true
            ])
            .to_string();
            let mut active = Vec::new();
            if a["connected"] == true {
                active.push(tool);
                if tool == "Codex" {
                    for name in ["OpenCode", "Kilo Code"] {
                        if linked(name).is_some_and(|v| v["sharesCodexAccount"] == true) {
                            active.push(name);
                        }
                    }
                }
            }
            if let Some(&i) = index.get(&key) {
                let current: &mut Value = &mut output[i];
                current["machines"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!(machine));
                for tool in active {
                    let tools = current["activeIn"].as_array_mut().unwrap();
                    if !tools.contains(&json!(tool)) {
                        tools.push(json!(tool))
                    }
                }
                let windows = current["limits"].as_array_mut().unwrap();
                for (idx, window) in limits(&a).enumerate() {
                    let same = windows.iter().enumerate().position(|(i, w)| {
                        w["label"] == window["label"]
                            && (w["label"].is_string()
                                || w["minutes"] == window["minutes"]
                                    && (w["minutes"].is_number() || idx == i))
                    });
                    if let Some(i) = same {
                        if windows[i]["percent"].as_f64() < window["percent"].as_f64() {
                            windows[i] = window.clone()
                        }
                    } else {
                        windows.push(window.clone())
                    }
                }
                if current["resets"].is_null() {
                    current["resets"] = a["resets"].take();
                }
            } else {
                index.insert(key, output.len());
                a["machines"] = json!([machine]);
                a["activeIn"] = json!(active);
                if !a["limits"].is_array() {
                    a["limits"] = json!([])
                }
                for key in [
                    "machine",
                    "remembered",
                    "savedAccounts",
                    "actions",
                    "canPark",
                    "browserLogin",
                ] {
                    a.as_object_mut().unwrap().remove(key);
                }
                output.push(a)
            }
        }
    }
    output
}
impl View {
    pub fn apply(&self, rows: &mut Vec<Value>, prefs: &Value) {
        if self.identities || self.status.as_deref() == Some("saved") {
            *rows = merge(rows, prefs)
        }
        let query = self.search.as_deref().unwrap_or_default().to_lowercase();
        rows.retain(|a| {
            let visible = match self.status.as_deref() {
                Some("active") => a["connected"] == true,
                Some("saved") => a["inactive"] == true,
                Some("quota") => limits(a).next().is_some(),
                _ => true,
            };
            visible
                && ["label", "tool", "name", "plan", "method"]
                    .iter()
                    .any(|&k| text(&a[k]).to_lowercase().contains(&query))
        });
        let now = time::OffsetDateTime::now_utc().unix_timestamp();
        match self.sort.as_deref() {
            Some("provider") => rows.sort_by_key(|a| text(&a["tool"]).to_lowercase()),
            Some("name") => rows.sort_by_key(|a| {
                a["label"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| text(&a["name"]))
                    .to_lowercase()
            }),
            Some("usage") => rows.sort_by_key(|a| {
                std::cmp::Reverse(
                    limits(a)
                        .filter_map(|l| l["percent"].as_f64())
                        .map(|p| (p * 100.) as i64)
                        .max(),
                )
            }),
            Some("reset") => rows.sort_by_key(|a| {
                limits(a)
                    .filter_map(|l| l["reset"].as_i64())
                    .filter(|t| *t > now)
                    .min()
                    .unwrap_or(i64::MAX)
            }),
            _ => {}
        }
    }
}
