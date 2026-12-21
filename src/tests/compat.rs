use super::*;

fn run(f: &Fixture, request: Value) -> Result<Value> {
    f.lib.execute(serde_json::from_value(request)?)
}

/// Review, then apply, one request.
fn apply(f: &Fixture, mut request: Value) -> Result<(Value, Value)> {
    let plan = run(f, request.clone())?;
    assert_eq!(plan["blocked"], json!([]), "{plan}");
    request["review"] = plan["review"].clone();
    Ok((plan.clone(), run(f, request)?))
}

fn rows(f: &Fixture, hosts: &[&str], action: &str, version: &Value) -> Value {
    let rows = hosts
        .iter()
        .map(|h| json!({"target":{"group":"Shared","harness":h,"project":f.project},"action":action}))
        .collect::<Vec<_>>();
    json!({"action":"batch","version":version,"rows":rows})
}

fn changes(plan: &Value) -> String {
    plan["changes"].to_string()
}

/// Flip a switch the way the settings page does: at once, no review.
fn toggle(f: &Fixture, harness: &str, on: bool) -> Result<Value> {
    run(
        f,
        json!({"action":"compat","harness":harness,"on":on,"now":true}),
    )
}

fn switch(snap: &Value, h: &str) -> Value {
    snap["compat"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["harness"] == h)
        .cloned()
        .unwrap()
}

fn readers(snap: &Value) -> Vec<Value> {
    snap["inventory"]["items"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|i| i["name"] == "review" && i["kind"] == "Skill")
        .and_then(|i| i["readers"].as_array().cloned())
        .unwrap_or_default()
}

#[test]
fn skill_sharing_is_on_by_default_and_follows_deployments() -> Result<()> {
    let f = Fixture::new()?;
    let home = &f.lib.home;
    let settings = home.join(".copilot/settings.json");
    let original = "{\n  // mine\n  \"theme\": \"dark\"\n}\n";
    fs::create_dir_all(settings.parent().unwrap())?;
    fs::write(&settings, original)?;
    let config = home.join(".config/opencode/opencode.jsonc");
    fs::create_dir_all(config.parent().unwrap())?;
    let rules = || -> Value {
        let text = fs::read_to_string(&config).unwrap_or_default();
        serde_json::from_str::<Value>(&text).unwrap_or_default()["permission"]["skill"].clone()
    };
    let snap = f.lib.execute(Request::Scan)?;
    for s in snap["compat"].as_array().unwrap() {
        assert_eq!(s["on"], true, "{s}");
        assert_eq!(s["waiting"], false, "{s}");
    }

    // The first deployment to Claude Code keeps its skills to Claude Code.
    let (plan, snap) = apply(&f, rows(&f, &["Claude Code"], "enable", &json!(1)))?;
    let text = changes(&plan);
    assert!(
        text.contains("GitHub Copilot stops reading .claude/skills"),
        "{text}"
    );
    assert!(text.contains("OpenCode hides review"), "{text}");
    let written = fs::read_to_string(&settings)?;
    assert!(written.contains("// mine") && written.contains("\"ignoredSkillsLocations\""));
    assert_eq!(rules(), json!({"review": "deny"}));
    assert!(!readers(&snap).contains(&json!("OpenCode")));
    assert!(readers(&snap).contains(&json!("Claude Code")));
    // Harnesses that aren't set up here get no settings files.
    assert!(!home.join(".grok").exists() && !home.join(".config/kilo").exists());

    // Copilot no longer reads Claude Code's folder, so it gets its own copy.
    let (plan, _) = apply(
        &f,
        rows(&f, &["GitHub Copilot"], "enable", &snap["version"]),
    )?;
    assert!(
        !changes(&plan).contains("Already read"),
        "{}",
        changes(&plan)
    );
    assert!(f.project.join(".github/skills/review").is_symlink());

    // Turning a switch off applies at once and sticks through deployments.
    let snap = toggle(&f, "GitHub Copilot", false)?;
    assert_eq!(switch(&snap, "GitHub Copilot")["on"], false);
    assert_eq!(fs::read_to_string(&settings)?, original);
    let (plan, _) = apply(&f, rows(&f, &["Codex"], "enable", &snap["version"]))?;
    assert!(
        !changes(&plan).contains("Copilot stops"),
        "{}",
        changes(&plan)
    );
    assert_eq!(fs::read_to_string(&settings)?, original);
    // Copilot gets the skill itself now, so turning the switch back on has
    // nothing to hide yet and writes nothing.
    let snap = toggle(&f, "GitHub Copilot", true)?;
    assert_eq!(switch(&snap, "GitHub Copilot")["on"], true);
    assert_eq!(fs::read_to_string(&settings)?, original);

    // Deploying the skill to OpenCode too lifts its rule in the same review.
    let snap = f.lib.execute(Request::Scan)?;
    let (plan, snap) = apply(&f, rows(&f, &["OpenCode"], "enable", &snap["version"]))?;
    assert!(
        changes(&plan).contains("OpenCode reads review again"),
        "{}",
        changes(&plan)
    );
    assert_eq!(rules(), Value::Null);
    apply(&f, rows(&f, &["OpenCode"], "disable", &snap["version"]))?;
    assert_eq!(rules(), json!({"review": "deny"}));

    // OpenCode may write its own settings beside RigRune's rules. Turning
    // the switch off keeps them and drops RigRune's.
    let mut doc: Value = serde_json::from_str(&fs::read_to_string(&config)?)?;
    doc["theme"] = json!("dark");
    fs::write(&config, serde_json::to_string_pretty(&doc)?)?;
    let snap = toggle(&f, "OpenCode", false)?;
    assert_eq!(switch(&snap, "OpenCode")["on"], false);
    let doc: Value = serde_json::from_str(&fs::read_to_string(&config)?)?;
    assert_eq!(doc, json!({"theme": "dark"}));
    Ok(())
}

#[test]
fn switches_wait_for_a_deployment_and_untouched_ones_only_remember() -> Result<()> {
    let f = Fixture::new()?;
    let kilo = f.lib.home.join(".config/kilo");
    // Nothing deployed yet: switching only records the choice.
    let snap = toggle(&f, "Kilo Code", false)?;
    assert_eq!(switch(&snap, "Kilo Code")["on"], false);
    let snap = toggle(&f, "Kilo Code", true)?;
    assert_eq!(switch(&snap, "Kilo Code")["on"], true);
    assert!(!kilo.exists());
    assert!(toggle(&f, "Cursor", true).is_err());

    // Kilo Code set up after skills went to Claude Code waits for the next
    // deployment, or for the switch.
    let snap = f.lib.execute(Request::Scan)?;
    apply(&f, rows(&f, &["Claude Code"], "enable", &snap["version"]))?;
    fs::create_dir_all(&kilo)?;
    let snap = f.lib.execute(Request::Scan)?;
    assert_eq!(switch(&snap, "Kilo Code")["waiting"], true);
    let snap = toggle(&f, "Kilo Code", false)?;
    assert_eq!(switch(&snap, "Kilo Code")["waiting"], false);
    let snap = toggle(&f, "Kilo Code", true)?;
    assert_eq!(switch(&snap, "Kilo Code")["waiting"], false);
    assert!(kilo.join("config.json").exists());
    Ok(())
}

#[test]
fn skills_in_a_retired_folder_are_flagged_and_moved_by_an_update() -> Result<()> {
    let f = Fixture::new()?;
    apply(&f, rows(&f, &["Codex"], "enable", &json!(1)))?;
    // Earlier versions deployed Codex skills to .agents/skills.
    let (new, old) = (
        f.project.join(".codex/skills/review"),
        f.project.join(".agents/skills/review"),
    );
    fs::create_dir_all(old.parent().unwrap())?;
    fs::rename(&new, &old)?;
    let state = f.lib.root.join("library-v1.json");
    let text = fs::read_to_string(&state)?;
    let moved_text = text.replace(&new.display().to_string(), &old.display().to_string());
    assert_ne!(text, moved_text);
    fs::write(&state, moved_text)?;

    let snap = f.lib.execute(Request::Scan)?;
    let codex = &snap["assignments"][0];
    assert_eq!(codex["moved"].as_array().map(Vec::len), Some(1), "{codex}");
    apply(&f, rows(&f, &["Codex"], "refresh", &snap["version"]))?;
    assert!(new.is_symlink() && !old.exists());
    let snap = f.lib.execute(Request::Scan)?;
    assert!(snap["assignments"][0].get("moved").is_none());
    Ok(())
}

#[test]
fn opencode_rules_move_out_of_config_json() -> Result<()> {
    let f = Fixture::new()?;
    let dir = f.lib.home.join(".config/opencode");
    let (old, new) = (dir.join("config.json"), dir.join("opencode.jsonc"));
    fs::create_dir_all(&dir)?;
    let (_, snap) = apply(&f, rows(&f, &["Claude Code"], "enable", &json!(1)))?;
    // Earlier versions kept the rules in config.json, which OpenCode 2 ignores.
    fs::rename(&new, &old)?;
    let state = f.lib.root.join("library-v1.json");
    let text = fs::read_to_string(&state)?;
    fs::write(
        &state,
        text.replace(&new.display().to_string(), &old.display().to_string()),
    )?;
    let snap2 = f.lib.execute(Request::Scan)?;
    assert_eq!(snap2["compat"][3]["on"], true, "{}", snap2["compat"]);

    // The next deployment moves them.
    let (plan, _) = apply(&f, rows(&f, &["Codex"], "enable", &snap2["version"]))?;
    assert!(
        changes(&plan).contains("Move OpenCode skill rules"),
        "{}",
        changes(&plan)
    );
    assert!(!old.exists());
    let doc: Value = serde_json::from_str(&fs::read_to_string(&new)?)?;
    assert_eq!(doc["permission"]["skill"], json!({"review": "deny"}));
    let _ = snap;
    Ok(())
}

#[test]
fn opencode_2_servers_are_found_and_kept_in_place() -> Result<()> {
    let f = Fixture::new()?;
    let file = f.lib.home.join(".config/opencode/opencode.json");
    fs::create_dir_all(file.parent().unwrap())?;
    fs::write(
        &file,
        r#"{"mcp":{"timeout":{"catalog":10000},"servers":{"docs":{"type":"local","command":["docs","serve"]}},"legacy":{"type":"local","command":["old"]}}}"#,
    )?;
    let snap = f.lib.execute(Request::Scan)?;
    let names = snap["inventory"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["kind"] == "MCP" && i["path"] == json!(file))
        .map(|i| i["name"].as_str().unwrap().to_owned())
        .collect::<Vec<_>>();
    assert_eq!(names, ["docs", "legacy"]);
    Ok(())
}
