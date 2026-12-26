use super::*;

/// What someone wrote themselves, which has to stay as it is.
const FILES: [(&str, &str); 10] = [
    (
        ".claude/settings.json",
        "{\n  // Mine\n  \"permissions\": {\n    \"deny\": [\"Read(.env)\"]\n  },\n  \"hooks\": {}\n}\n",
    ),
    (
        ".codex/config.toml",
        "# Mine\nmodel = \"gpt-6-luna\" # cheap\n\n[mcp_servers.docs]\ncommand = \"docs\"\n",
    ),
    (
        ".config/opencode/opencode.json",
        "{\n  \"permission\": {\n    \"bash\": {\n      \"git push *\": \"deny\"\n    }\n  }\n}\n",
    ),
    (
        ".cursor/cli-config.json",
        "{\n  \"version\": 1,\n  \"permissions\": {\n    \"allow\": [\"Shell(ls)\"],\n    \"deny\": []\n  }\n}\n",
    ),
    (
        ".copilot/settings.json",
        "{\n  // Mine\n  \"beep\": true\n}\n",
    ),
    (".gemini/antigravity-cli/settings.json", "{}\n"),
    (
        ".gemini/settings.json",
        "{\n  \"tools\": {\n    \"exclude\": [\"save_memory\"]\n  }\n}\n",
    ),
    (
        ".kiro/settings/permissions.yaml",
        "rules:\n  - capability: shell\n    match: [\"git *\"]\n    effect: ask # mine\n",
    ),
    (".config/kilo/kilo.jsonc", "{\n  // Mine\n}\n"),
    (
        ".grok/config.toml",
        "[mcp_servers.docs]\ncommand = \"docs\" # mine\n",
    ),
];

struct Config(Fixture);

impl Config {
    fn new() -> Result<Self> {
        let config = Self(Fixture::new()?);
        for (path, text) in FILES {
            let path = config.0.lib.home.join(path);
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(path, text)?;
        }
        Ok(config)
    }
    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.lib.home.join(path)).unwrap_or_default()
    }
    fn run(&self, request: Value) -> Result<Value> {
        self.0.lib.execute(serde_json::from_value(request)?)
    }
    fn list(&self) -> Result<Value> {
        self.run(json!({"action": "config", "operation": "list"}))
    }
    fn harnesses(&self) -> Result<Vec<String>> {
        let list = self.list()?;
        let hosts = list["harnesses"].as_array().unwrap().iter();
        let ready = hosts.filter(|host| host["ready"] == true);
        Ok(ready
            .map(|host| host["harness"].as_str().unwrap().into())
            .collect())
    }
    /// Review and apply. Returns what the review said.
    fn set(&self, setting: &str, harness: Option<&str>, value: Option<&str>) -> Result<String> {
        let change = json!({"setting": setting, "harness": harness, "value": value});
        let mut request = json!({
            "action": "config", "operation": "set", "changes": [change],
            "harnesses": self.harnesses()?,
        });
        let plan = self.run(request.clone())?;
        ensure!(plan["blocked"] == json!([]), "{}", plan["blocked"]);
        request["review"] = plan["review"].clone();
        self.run(request)?;
        Ok(plan["changes"].to_string())
    }
    fn undo(&self) -> Result<()> {
        let scan = self.run(json!({"action": "scan"}))?;
        let id = &scan["history"]["restore"]["id"];
        self.run(json!({"action": "restore", "id": id}))?;
        Ok(())
    }
}

#[test]
fn every_value_reaches_every_harness_and_undo_puts_it_back() -> Result<()> {
    let config = Config::new()?;
    let list = config.list()?;
    assert_eq!(config.harnesses()?.len(), 10, "{}", list["harnesses"]);
    // There are many of them, so each group has a home folder of its own.
    std::thread::scope(|scope| {
        let groups = list["groups"].as_array().unwrap().iter();
        let work = groups.map(|group| scope.spawn(|| try_group(&group["settings"])));
        let work = work.collect::<Vec<_>>();
        work.into_iter().try_for_each(|work| work.join().unwrap())
    })
}

fn try_group(settings: &Value) -> Result<()> {
    let config = Config::new()?;
    for setting in settings.as_array().unwrap() {
        let id = setting["id"].as_str().unwrap();
        let choices = setting["choices"].as_array().unwrap().iter();
        let mut values = choices
            .map(|choice| choice["id"].as_str().unwrap())
            .collect::<Vec<_>>();
        let mut harness = None;
        match setting["kind"].as_str().unwrap() {
            "days" => values = vec!["45", "forever"],
            "text" => (harness, values) = (Some("Claude Code"), vec!["haiku"]),
            _ => (),
        }
        for value in values {
            config.set(id, harness, Some(value))?;
            let cells = &config.list()?["cells"][id];
            for (name, cell) in cells.as_object().unwrap() {
                let reason = !cell["none"].is_null() || !cell["why"].is_null();
                let here = harness.is_none_or(|harness| harness == name);
                assert!(
                    !here || cell["met"] == true || reason,
                    "{id} {value} in {name}: {cell}"
                );
            }
            config.undo()?;
            for (path, text) in FILES {
                assert_eq!(config.read(path), text, "{id} {value} in {path}");
            }
        }
    }
    Ok(())
}

#[test]
fn what_cannot_be_is_left_out_and_not_called_a_difference() -> Result<()> {
    let config = Config::new()?;
    config.set("approvals", None, Some("ask"))?;
    let changes = config.set("sandbox", None, Some("off"))?;
    assert!(
        changes.contains("Left out · Sandbox: Off, in Codex"),
        "{changes}"
    );
    let cell = |setting: &str, harness: &str| -> Result<Value> {
        Ok(config.list()?["cells"][setting][harness].clone())
    };
    assert_eq!(cell("approvals", "Codex")?["met"], true);
    assert_eq!(cell("sandbox", "Codex")?["met"], Value::Null);
    assert!(cell("sandbox", "Codex")?["why"].is_string());
    // A value of its own holds when the shared one changes.
    config.set("effort", Some("Codex"), Some("low"))?;
    config.set("effort", None, Some("high"))?;
    assert_eq!(cell("effort", "Codex")?["now"]["value"], "low");
    assert_eq!(cell("effort", "Claude Code")?["now"]["value"], "high");
    // Someone else's change shows, and nothing is written over it.
    let path = config.0.lib.home.join(".codex/config.toml");
    let text = config.read(".codex/config.toml").replace("low", "xhigh");
    assert!(text.contains("model = \"gpt-6-luna\" # cheap"), "{text}");
    fs::write(&path, &text)?;
    assert_eq!(cell("effort", "Codex")?["met"], false);
    config.set("theme", None, Some("dark"))?;
    assert_eq!(config.read(".codex/config.toml"), text);
    // The same as nothing at all, so it says nothing about approvals.
    fs::write(&path, "approvals_reviewer = \"user\"\n")?;
    assert_eq!(cell("approvals", "Codex")?["now"]["label"], Value::Null);
    // Other entries of a list aren't about web search.
    assert_eq!(cell("search", "Claude Code")?["now"]["label"], Value::Null);
    Ok(())
}
