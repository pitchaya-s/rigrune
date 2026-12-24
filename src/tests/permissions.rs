use super::*;

const EVERY: [&str; 9] = [
    "Claude Code",
    "Codex",
    "OpenCode",
    "Cursor",
    "Antigravity",
    "Gemini CLI",
    "Kiro",
    "Kilo Code",
    "Grok",
];

struct Rules(Fixture);

impl Rules {
    /// A home folder with these files, given as (path, text).
    fn new(files: &[(&str, &str)]) -> Result<Self> {
        let rules = Self(Fixture::new()?);
        for (path, text) in files {
            rules.write(path, text)?;
        }
        Ok(rules)
    }
    fn write(&self, path: &str, text: &str) -> Result<()> {
        let path = self.0.lib.home.join(path);
        fs::create_dir_all(path.parent().unwrap())?;
        Ok(fs::write(path, text)?)
    }
    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.lib.home.join(path)).unwrap_or_default()
    }
    fn run(&self, request: Value) -> Result<Value> {
        self.0.lib.execute(serde_json::from_value(request)?)
    }
    fn request(command: &str, harnesses: &[&str], decision: Option<&str>) -> Value {
        let changes = harnesses
            .iter()
            .map(|h| json!({"command": command, "harness": h, "decision": decision}))
            .collect::<Vec<_>>();
        json!({"action":"permissions","operation":"set","changes":changes})
    }
    fn plan(&self, command: &str, harness: &str, decision: Option<&str>) -> Result<Value> {
        self.run(Self::request(command, &[harness], decision))
    }
    /// Review and apply. Returns what the review said.
    fn set(&self, command: &str, harnesses: &[&str], decision: Option<&str>) -> Result<String> {
        let mut request = Self::request(command, harnesses, decision);
        let plan = self.run(request.clone())?;
        ensure!(plan["blocked"] == json!([]), "{}", plan["blocked"]);
        request["review"] = plan["review"].clone();
        self.run(request)?;
        Ok(plan["changes"].to_string())
    }
    fn decision(&self, command: &str, harness: &str) -> Value {
        let list = self
            .run(json!({"action":"permissions","operation":"list"}))
            .unwrap();
        let rules = list["rules"].as_array().unwrap();
        rules
            .iter()
            .find(|rule| rule["command"] == command)
            .map(|rule| rule["harnesses"][harness]["decision"].clone())
            .unwrap_or_default()
    }
}

#[test]
fn one_rule_reaches_every_harness_and_comes_back_out() -> Result<()> {
    let files = [
        (
            ".claude/settings.json",
            "{\n  // Mine\n  \"model\": \"opus\",\n  \"permissions\": {\n    \"allow\": [\"Bash(git *)\"],\n    \"deny\": [\n      \"Read(.env)\"\n    ]\n  }\n}\n",
        ),
        (
            ".codex/rules/default.rules",
            "prefix_rule(pattern=[\"git\"], decision=\"allow\")\n",
        ),
        (
            ".config/opencode/opencode.json",
            "{\n  \"permission\": {\n    \"edit\": \"ask\",\n    \"bash\": {\n      \"*\": \"allow\"\n    }\n  }\n}\n",
        ),
        (
            ".cursor/cli-config.json",
            "{\n  \"version\": 1,\n  \"permissions\": {\n    \"allow\": [\n      \"Shell(ls)\"\n    ],\n    \"deny\": []\n  }\n}\n",
        ),
        (".gemini/antigravity-cli/settings.json", "{}\n"),
        (
            ".gemini/policies/mine.toml",
            "[[rule]]\ntoolName = \"run_shell_command\"\ncommandPrefix = \"git\"\ndecision = \"allow\"\npriority = 100\n",
        ),
        (
            ".kiro/settings/permissions.yaml",
            "rules:\n  - capability: shell\n    match: [\"git *\"]\n    effect: allow # mine\n",
        ),
        (
            ".config/kilo/kilo.jsonc",
            "{\n  \"permission\": \"ask\"\n}\n",
        ),
        (
            ".grok/config.toml",
            "[ui]\ntheme = \"auto\"\n\n[mcp_servers.docs]\ncommand = \"docs\"\n",
        ),
    ];
    let rules = Rules::new(&files)?;
    for harness in EVERY {
        assert_eq!(rules.decision("git push", harness), Value::Null);
    }
    rules.set("git  push", &EVERY, Some("block"))?;
    for harness in EVERY {
        assert_eq!(rules.decision("git push", harness), "block", "{harness}");
    }
    let expect = [
        (".claude/settings.json", "\"Bash(git push *)\""),
        (".codex/rules/rigrune.rules", "[\"git\", \"push\"]"),
        (
            ".config/opencode/opencode.json",
            "\"*\": \"allow\",\n      \"git push *\": \"deny\"",
        ),
        (".cursor/cli-config.json", "\"Shell(git push)\""),
        (
            ".gemini/antigravity-cli/settings.json",
            "\"command(git push)\"",
        ),
        (".gemini/policies/rigrune.toml", "priority = 999"),
        (
            ".kiro/settings/permissions.yaml",
            "effect: allow # mine\n  - capability: shell\n    match: [\"git push\", \"git push *\"]\n    effect: deny\n",
        ),
        (".config/kilo/kilo.jsonc", "\"*\": \"ask\""),
        (".grok/config.toml", "deny = [\"Bash(git push)\"]"),
    ];
    for (path, text) in expect {
        assert!(rules.read(path).contains(text), "{}", rules.read(path));
    }
    // The other way of deciding replaces it, except where there isn't one.
    let changes = rules.set("git push", &EVERY, Some("ask"))?;
    assert!(
        changes.contains("Left out · git push in Cursor"),
        "{changes}"
    );
    for harness in EVERY.iter().filter(|h| **h != "Cursor") {
        assert_eq!(rules.decision("git push", harness), "ask", "{harness}");
    }
    assert_eq!(rules.decision("git push", "Cursor"), "block");
    rules.set("git push", &EVERY, None)?;
    for (path, text) in files {
        match path {
            // The word became the first of several rules.
            ".config/kilo/kilo.jsonc" => assert!(rules.read(path).contains("\"*\": \"ask\"")),
            _ => assert_eq!(rules.read(path), text, "{path}"),
        }
    }
    for own in [
        ".codex/rules/rigrune.rules",
        ".gemini/policies/rigrune.toml",
    ] {
        assert!(!rules.0.lib.home.join(own).exists(), "{own}");
    }
    Ok(())
}

#[test]
fn undo_puts_every_file_back() -> Result<()> {
    let mine = "{ \"permissions\": {\"ask\": [\"Bash(rm *)\"]} }\n";
    let rules = Rules::new(&[(".claude/settings.json", mine), (".codex/config.toml", "")])?;
    rules.set("rm", &["Claude Code", "Codex"], Some("block"))?;
    assert!(!rules.read(".claude/settings.json").contains("ask"));
    let scan = rules.run(json!({"action":"scan"}))?;
    let last = &scan["history"]["restore"];
    assert_eq!(last["title"], "Block rm");
    rules.run(json!({"action":"restore","id":last["id"]}))?;
    assert_eq!(rules.read(".claude/settings.json"), mine);
    assert_eq!(rules.read(".codex/rules/rigrune.rules"), "");
    Ok(())
}

#[test]
fn a_rule_that_would_not_hold_is_refused() -> Result<()> {
    let blocked = |rules: &Rules, command: &str, harness: &str, decision: &str| {
        let plan = rules.plan(command, harness, Some(decision)).unwrap();
        plan["blocked"].to_string()
    };
    // Something wider already blocks it.
    let rules = Rules::new(&[(
        ".claude/settings.json",
        r#"{"permissions":{"deny":["Bash(git:*)"]}}"#,
    )])?;
    let said = blocked(&rules, "git push", "Claude Code", "ask");
    assert!(said.contains("Bash(git:*) in"), "{said}");
    let plan = rules.plan("git push", "Claude Code", Some("block"))?;
    assert!(plan["changes"].to_string().contains("Already there"));

    // A policy that comes first could let some of these commands through.
    let policy = |decision: &str, rest: &str| {
        format!("[[rule]]\ntoolName = \"run_shell_command\"\ndecision = \"{decision}\"\n{rest}\n")
    };
    let first = policy(
        "allow",
        "commandRegex = \"git push origin .*\"\npriority = 950",
    );
    let rules = Rules::new(&[(".gemini/policies/mine.toml", &first)])?;
    assert_eq!(blocked(&rules, "git push", "Gemini CLI", "block"), "[]");
    let said = blocked(&rules, "git push", "Gemini CLI", "ask");
    assert!(said.contains("comes first"), "{said}");
    // Asking first must not loosen a rule that blocks part of it.
    let strict = policy(
        "deny",
        "commandPrefix = \"git push --force\"\npriority = 10",
    );
    let rules = Rules::new(&[(".gemini/policies/mine.toml", &strict)])?;
    let said = blocked(&rules, "git push", "Gemini CLI", "ask");
    assert!(said.contains("would lose its effect"), "{said}");

    // Everything after `bash` overrides it.
    let last = r#"{"permission":{"bash":{"*":"ask"},"*":"allow"}}"#;
    let rules = Rules::new(&[(".config/opencode/opencode.json", last)])?;
    let said = blocked(&rules, "git push", "OpenCode", "block");
    assert!(said.contains("The rule for *"), "{said}");

    // Grok ignores this list as soon as there is another one.
    let own =
        "[permission]\nrules = [{ action = \"deny\", tool = \"bash\", pattern = \"rm -rf *\" }]\n";
    let rules = Rules::new(&[(".grok/config.toml", own)])?;
    assert_eq!(rules.decision("rm -rf", "Grok"), "block");
    let said = blocked(&rules, "git push", "Grok", "block");
    assert!(said.contains("permission.rules"), "{said}");

    // Grok follows Claude Code's rules too. It gets one of its own anyway, and
    // one that only Claude Code's settings hold can't be taken from it.
    let deny = r#"{"permissions":{"deny":["Bash(rm *)"]}}"#;
    let rules = Rules::new(&[(".claude/settings.json", deny), (".grok/config.toml", "")])?;
    assert_eq!(rules.decision("rm", "Grok"), "block");
    let plan = rules.plan("rm", "Grok", None)?;
    assert!(
        plan["blocked"].to_string().contains("Bash(rm *) in"),
        "{plan}"
    );
    assert!(blocked(&rules, "rm", "Grok", "ask").contains("decides about it first"));
    rules.set("rm", &["Grok"], Some("block"))?;
    assert!(rules.read(".grok/config.toml").contains("Bash(rm)"));
    rules.set("rm", &["Grok", "Claude Code"], Some("ask"))?;
    assert_eq!(rules.decision("rm", "Grok"), "ask");

    // RigRune's own file, with a line someone added.
    let rules = Rules::new(&[(".codex/config.toml", "")])?;
    rules.set("rm", &["Codex"], Some("block"))?;
    let own = rules.read(".codex/rules/rigrune.rules") + "x = 1\n";
    rules.write(".codex/rules/rigrune.rules", &own)?;
    let said = blocked(&rules, "git push", "Codex", "block");
    assert!(said.contains("Someone edited"), "{said}");

    // Not set up, unknown to the harness, or not a plain command.
    let rules = Rules::new(&[])?;
    assert!(blocked(&rules, "rm", "Claude Code", "block").contains("set up"));
    assert!(blocked(&rules, "rm", "GitHub Copilot", "block").contains("--deny-tool"));
    for odd in [
        "",
        "rm *",
        "git push; ls",
        "--force",
        "A=1 rm",
        "echo \"x\"",
    ] {
        let plan = rules.plan(odd, "Codex", Some("block"));
        assert!(plan.is_err(), "{odd}");
    }
    Ok(())
}

#[test]
fn a_rule_that_asks_leaves_stricter_ones_in_force() -> Result<()> {
    let text = "{\n  \"permission\": {\n    \"bash\": {\n      \"*\": \"allow\",\n      \"git push --force *\": \"deny\",\n      \"rm * /\": \"deny\"\n    }\n  }\n}\n";
    let rules = Rules::new(&[(".config/opencode/opencode.jsonc", text)])?;
    for command in ["git push", "rm"] {
        rules.set(command, &["OpenCode"], Some("ask"))?;
    }
    assert_eq!(rules.decision("git push --force", "OpenCode"), "block");
    let now = rules.read(".config/opencode/opencode.jsonc");
    let at = |text: &str| now.find(text).unwrap();
    assert!(at("\"git push *\"") < at("\"git push --force *\""), "{now}");
    assert!(at("\"rm *\"") < at("\"rm * /\""), "{now}");
    assert!(at("\"*\"") < at("\"git push *\""), "{now}");
    rules.set("git push", &["OpenCode"], None)?;
    rules.set("rm", &["OpenCode"], None)?;
    assert_eq!(rules.read(".config/opencode/opencode.jsonc"), text);

    // OpenCode 2 keeps a list in the same order.
    let two = "{\n  \"permissions\": [\n    {\"action\": \"shell\", \"resource\": \"*\", \"effect\": \"allow\"},\n    {\"action\": \"shell\", \"resource\": \"git push --force *\", \"effect\": \"deny\"}\n  ]\n}\n";
    let rules = Rules::new(&[(".config/opencode/opencode.json", two)])?;
    rules.set("git push", &["OpenCode"], Some("ask"))?;
    assert_eq!(rules.decision("git push", "OpenCode"), "ask");
    assert_eq!(rules.decision("git push --force", "OpenCode"), "block");
    rules.set("git push", &["OpenCode"], None)?;
    let doc = |text: &str| serde_json::from_str::<Value>(text).unwrap();
    assert_eq!(doc(&rules.read(".config/opencode/opencode.json")), doc(two));
    Ok(())
}

#[test]
fn files_with_deployments_and_links_keep_both() -> Result<()> {
    let rules = Rules::new(&[(".grok/config.toml", "[ui]\ntheme = \"auto\"\n")])?;
    let row = |action: &str| json!([{"target":{"group":"Work/Review","harness":"Grok","project":null},"action":action}]);
    let deploy = |action: &str| -> Result<Value> {
        let version = rules.run(json!({"action":"scan"}))?["version"].clone();
        let mut request = json!({"action":"batch","version":version,"rows":row(action)});
        let plan = rules.run(request.clone())?;
        assert_eq!(plan["blocked"], json!([]), "{plan}");
        request["review"] = plan["review"].clone();
        rules.run(request)
    };
    deploy("enable")?;
    assert!(
        rules
            .read(".grok/config.toml")
            .contains("[mcp_servers.docs]")
    );
    rules.set("git push", &["Grok"], Some("block"))?;
    let after = deploy("disable")?;
    assert_eq!(after["inventory"]["warnings"], json!([]));
    let left = rules.read(".grok/config.toml");
    assert!(!left.contains("mcp_servers"), "{left}");
    assert_eq!(rules.decision("git push", "Grok"), "block");

    let dotfiles = rules.0.lib.home.join("dotfiles.json");
    fs::write(&dotfiles, "{}\n")?;
    fs::create_dir_all(rules.0.lib.home.join(".claude"))?;
    let link = rules.0.lib.home.join(".claude/settings.json");
    symlink(&dotfiles, &link)?;
    let said = rules.set("git push", &["Claude Code"], Some("block"))?;
    assert!(said.contains("Linked file"), "{said}");
    assert!(link.is_symlink());
    assert!(fs::read_to_string(&dotfiles)?.contains("git push"));
    Ok(())
}
