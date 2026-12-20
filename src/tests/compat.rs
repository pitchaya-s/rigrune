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

fn compat(harness: &str, on: bool) -> Value {
    json!({"action":"compat","harness":harness,"on":on})
}

fn changes(plan: &Value) -> String {
    plan["changes"].to_string()
}

#[test]
fn copilot_stops_reading_claude_skills_and_gets_its_own_copy() -> Result<()> {
    let f = Fixture::new()?;
    let settings = f.lib.home.join(".copilot/settings.json");
    fs::create_dir_all(settings.parent().unwrap())?;
    fs::write(&settings, "{\n  // mine\n  \"theme\": \"dark\"\n}\n")?;
    let (_, snap) = apply(&f, rows(&f, &["Claude Code"], "enable", &json!(1)))?;
    let version = &snap["version"];
    let plan = run(&f, rows(&f, &["GitHub Copilot"], "enable", version))?;
    assert!(changes(&plan).contains("Already read · GitHub Copilot"));

    let (plan, snap) = apply(&f, compat("GitHub Copilot", true))?;
    assert!(changes(&plan).contains("GitHub Copilot stops reading .claude/skills"));
    let text = fs::read_to_string(&settings)?;
    assert!(text.contains("// mine") && text.contains("\"ignoredSkillsLocations\""));
    let switch = |snap: &Value, h: &str| {
        snap["compat"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["harness"] == h)
            .cloned()
            .unwrap()
    };
    assert_eq!(switch(&snap, "GitHub Copilot")["on"], true);
    assert!(run(&f, compat("GitHub Copilot", true)).is_err());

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

    // History restores the settings file.
    let id = plan["review"].as_str().unwrap().to_owned();
    f.lib.execute(Request::Restore { id })?;
    let (_, snap) = apply(&f, compat("GitHub Copilot", false))?;
    assert_eq!(switch(&snap, "GitHub Copilot")["on"], false);
    assert_eq!(
        fs::read_to_string(&settings)?,
        "{\n  // mine\n  \"theme\": \"dark\"\n}\n"
    );
    Ok(())
}

#[test]
fn opencode_hides_skills_deployed_only_to_other_harnesses() -> Result<()> {
    let f = Fixture::new()?;
    let config = f.lib.home.join(".config/opencode/config.json");
    let rules = || -> Value {
        let text = fs::read_to_string(&config).unwrap_or_default();
        serde_json::from_str::<Value>(&text).unwrap_or_default()["permission"]["skill"].clone()
    };
    apply(&f, rows(&f, &["Claude Code"], "enable", &json!(1)))?;
    let (plan, _) = apply(&f, compat("OpenCode", true))?;
    assert!(
        changes(&plan).contains("OpenCode hides review"),
        "{}",
        changes(&plan)
    );
    assert_eq!(rules(), json!({"review": "deny"}));

    // Deploying the skill to OpenCode too lifts its rule in the same review.
    let snap = f.lib.execute(Request::Scan)?;
    let (plan, snap) = apply(&f, rows(&f, &["OpenCode"], "enable", &snap["version"]))?;
    assert!(
        changes(&plan).contains("OpenCode reads review again"),
        "{}",
        changes(&plan)
    );
    assert_eq!(rules(), Value::Null);
    assert!(config.exists());

    // OpenCode may write its own settings beside RigRune's rules.
    let (_, snap) = apply(&f, rows(&f, &["OpenCode"], "disable", &snap["version"]))?;
    assert_eq!(rules(), json!({"review": "deny"}));
    let mut doc: Value = serde_json::from_str(&fs::read_to_string(&config)?)?;
    doc["theme"] = json!("dark");
    fs::write(&config, serde_json::to_string_pretty(&doc)?)?;
    apply(&f, rows(&f, &["Claude Code"], "disable", &snap["version"]))?;
    assert_eq!(rules(), Value::Null);

    // Turning it off keeps OpenCode's settings and drops RigRune's receipt.
    let (_, snap) = apply(&f, compat("OpenCode", false))?;
    assert_eq!(snap["compat"][3]["on"], false);
    let doc: Value = serde_json::from_str(&fs::read_to_string(&config)?)?;
    assert_eq!(doc, json!({"theme": "dark"}));
    Ok(())
}

#[test]
fn turning_off_an_untouched_deny_switch_removes_its_file() -> Result<()> {
    let f = Fixture::new()?;
    let config = f.lib.home.join(".config/kilo/config.json");
    apply(&f, compat("Kilo Code", true))?;
    assert!(config.exists());
    apply(&f, compat("Kilo Code", false))?;
    assert!(!config.exists());
    assert!(run(&f, compat("Cursor", true)).is_err());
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
