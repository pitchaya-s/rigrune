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
    assert!(
        text.contains("Hide · 1 skill from OpenCode") && text.contains(": review"),
        "{text}"
    );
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
        changes(&plan).contains("Show · 1 skill in OpenCode again: review"),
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
    let hosts = ["Codex", "GitHub Copilot"];
    apply(&f, rows(&f, &hosts, "enable", &json!(1)))?;
    // Earlier versions deployed both harnesses' skills to .agents/skills.
    let old = f.project.join(".agents/skills/review");
    let new = [".codex/skills/review", ".github/skills/review"].map(|p| f.project.join(p));
    fs::create_dir_all(old.parent().unwrap())?;
    let state = f.lib.root.join("library-v1.json");
    let mut doc: Value = serde_json::from_str(&fs::read_to_string(&state)?)?;
    let key = |path: &std::path::Path| path.display().to_string();
    for assignment in doc["assignments"].as_array_mut().unwrap() {
        let claims = assignment["claims"].as_object_mut().unwrap();
        let ids = new.iter().find_map(|path| claims.remove(&key(path)));
        claims.insert(key(&old), ids.unwrap());
    }
    let owned = doc["owned"].as_object_mut().unwrap();
    for path in &new {
        let entry = owned.remove(&key(path)).unwrap();
        owned.insert(key(&old), entry);
    }
    fs::write(&state, doc.to_string())?;
    fs::rename(&new[0], &old)?;
    fs::remove_file(&new[1])?;

    let snap = f.lib.execute(Request::Scan)?;
    for assignment in snap["assignments"].as_array().unwrap() {
        assert_eq!(
            assignment["moved"].as_array().map(Vec::len),
            Some(1),
            "{assignment}"
        );
    }
    // Neither takes the other's leaving copy for its own.
    let (_, snap) = apply(&f, rows(&f, &hosts[..1], "refresh", &snap["version"]))?;
    apply(&f, rows(&f, &hosts[1..], "refresh", &snap["version"]))?;
    assert!(new.iter().all(|path| path.is_symlink()) && !old.exists());
    let snap = f.lib.execute(Request::Scan)?;
    for assignment in snap["assignments"].as_array().unwrap() {
        assert!(assignment.get("moved").is_none());
    }
    Ok(())
}

#[test]
fn isolation_keeps_skills_a_harness_already_had() -> Result<()> {
    let f = Fixture::new()?;
    let home = &f.lib.home;
    for dir in [".config/opencode/skills", ".config/kilo", ".agents/skills"] {
        fs::create_dir_all(home.join(dir))?;
    }
    let write = |dir: &str| -> Result<()> {
        fs::create_dir_all(home.join(dir))?;
        fs::write(home.join(dir).join("SKILL.md"), "Mine")?;
        Ok(())
    };
    // OpenCode's own "review" goes by the same name as the one deployed.
    write(".config/opencode/skills/review")?;
    let (plan, _) = apply(&f, rows(&f, &["Claude Code"], "enable", &json!(1)))?;
    let text = changes(&plan);
    assert!(!text.contains("from OpenCode"), "{text}");
    assert!(text.contains("Hide · 1 skill from Kilo Code"), "{text}");

    // Kilo Code reads this folder, so the next deployment lifts its rule.
    write(".agents/skills/review")?;
    let snap = f.lib.execute(Request::Scan)?;
    let (plan, _) = apply(&f, rows(&f, &["Cursor"], "enable", &snap["version"]))?;
    let text = changes(&plan);
    assert!(
        text.contains("Show · 1 skill in Kilo Code again: review"),
        "{text}"
    );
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
fn opencode_rules_and_servers_go_into_different_files() -> Result<()> {
    // Both in one review, and the server first.
    for together in [true, false] {
        let f = Fixture::new()?;
        let dir = f.lib.home.join(".config/opencode");
        let (rules, servers) = (dir.join("opencode.json"), dir.join("opencode.jsonc"));
        let original = "{\n  // mine\n  \"model\": \"a/b\"\n}\n";
        fs::create_dir_all(&dir)?;
        fs::write(&servers, original)?;
        let source = f.source.join(".mcp.json");
        fs::write(&source, r#"{"mcpServers":{"docs":{"command":"docs"}}}"#)?;
        f.change_catalog(|c| {
            c.groups.insert("Servers".into());
            let mut labels = Labels::default();
            labels.groups.insert("Servers".into());
            c.labels
                .insert(format!("mcp:{}#docs", source.display()), labels);
        })?;
        let deploy = |action: &str, both: &[usize]| -> Result<()> {
            let snap = f.lib.execute(Request::Scan)?;
            let mut request = rows(&f, &["OpenCode", "Claude Code"], action, &snap["version"]);
            request["rows"][0]["target"] =
                json!({"group": "Servers", "harness": "OpenCode", "project": null});
            let picked = both.iter().map(|i| request["rows"][*i].clone());
            request["rows"] = picked.collect();
            apply(&f, request).map(drop)
        };
        if together {
            deploy("enable", &[0, 1])?;
        } else {
            deploy("enable", &[0])?;
            deploy("enable", &[1])?;
        }
        let doc: Value = serde_json::from_str(&fs::read_to_string(&rules)?)?;
        assert_eq!(doc, json!({"permission": {"skill": {"review": "deny"}}}));
        assert!(fs::read_to_string(&servers)?.contains("\"docs\""));
        let snap = f.lib.execute(Request::Scan)?;
        assert_eq!(switch(&snap, "OpenCode")["applied"], true);

        // A server that comes later stays out of the rules' file.
        deploy("disable", &[0])?;
        deploy("enable", &[0])?;
        assert!(fs::read_to_string(&servers)?.contains("\"docs\""));
        deploy("disable", &[0, 1])?;
        assert!(!rules.exists());
        assert_eq!(fs::read_to_string(&servers)?, original);
    }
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

#[test]
fn grok_isolates_hook_only_deployments_and_reports_actual_readers() -> Result<()> {
    let f = Fixture::new()?;
    let config = f.lib.home.join(".grok/config.toml");
    fs::create_dir_all(config.parent().unwrap())?;
    fs::write(
        &config,
        "# keep\n[compat.claude]\nskills = false\n[compat.cursor]\nskills = false\n",
    )?;
    let hook = f.source.join("hooks/guard.json");
    fs::create_dir_all(hook.parent().unwrap())?;
    fs::write(
        &hook,
        r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"echo ok"}]}]}}"#,
    )?;
    let id = format!("hook:{}#guard", hook.display());
    f.change_catalog(|c| {
        c.groups.insert("Hooks".into());
        let mut labels = Labels::default();
        labels.groups.insert("Hooks".into());
        c.labels.insert(id.clone(), labels);
    })?;
    let snap = f.lib.execute(Request::Scan)?;
    let mut request = rows(&f, &["Claude Code"], "enable", &snap["version"]);
    request["rows"][0]["target"]["group"] = json!("Hooks");
    let (plan, snap) = apply(&f, request)?;
    assert!(changes(&plan).contains(".grok/config.toml"));
    assert!(!changes(&plan).contains("Grok stops reading"));
    assert!(!changes(&plan).contains("Possible readers of .claude/settings.json hooks"));
    assert!(changes(&plan).contains("Cursor and GitHub Copilot CLI"));
    let body = fs::read_to_string(&config)?;
    assert!(body.contains("# keep"));
    let doc: toml::Table = toml::from_str(&body)?;
    for tool in ["claude", "cursor"] {
        for key in ["skills", "rules", "hooks", "agents", "mcps", "sessions"] {
            assert_eq!(doc["compat"][tool][key].as_bool(), Some(false));
        }
    }
    let check = |snapshot: &Value, grok: bool| {
        let item = snapshot["inventory"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["id"] == id)
            .unwrap();
        for list in [
            &item["readers"],
            &item["locations"][f.project.to_str().unwrap()],
        ] {
            let names = list.as_array().unwrap();
            assert_eq!(names.contains(&json!("Grok")), grok);
            for h in ["Claude Code", "Cursor", "GitHub Copilot"] {
                assert!(names.contains(&json!(h)));
            }
        }
    };
    check(&snap, false);
    check(&toggle(&f, "Grok", false)?, true);
    check(&toggle(&f, "Grok", true)?, false);
    Ok(())
}

#[test]
fn grok_partial_settings_filter_resources_independently() -> Result<()> {
    let f = Fixture::new()?;
    for (file, text) in [
        (".claude/agents/test.md", "agent"),
        (".claude/commands/test.md", "command"),
        (".claude/rules/test.md", "rule"),
        ("CLAUDE.md", "instructions"),
        (".cursor/rules/active.md", "rule"),
        (".mcp.json", r#"{"mcpServers":{"abc":{"command":"run"}}}"#),
        (
            ".claude/settings.json",
            r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"echo ok"}]}]}}"#,
        ),
    ] {
        let path = f.project.join(file);
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, text)?;
    }
    let config = f.lib.home.join(".grok/config.toml");
    fs::create_dir_all(config.parent().unwrap())?;
    fs::write(
        config,
        "[compat.claude]\nskills = false\nagents = false\nmcps = false\nhooks = false\n[compat.cursor]\nrules = false\n",
    )?;
    let home_mcp = f.lib.home.join(".claude.json");
    fs::write(&home_mcp, r#"{"mcpServers":{"user":{"command":"run"}}}"#)?;
    let snap = f.lib.execute(Request::Scan)?;
    let user = snap["inventory"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["path"] == json!(home_mcp) && i["kind"] == "MCP")
        .unwrap();
    assert_eq!(user["readers"], json!(["Claude Code"]));
    for (kind, file, expected) in [
        ("Agent", ".claude/agents/test.md", true),
        ("Command", ".claude/commands/test.md", false),
        ("Rule", ".claude/rules/test.md", true),
        ("Rule", ".cursor/rules/active.md", false),
        ("Instructions", "CLAUDE.md", false),
        ("Hook", ".claude/settings.json", false),
        ("MCP", ".mcp.json", true),
    ] {
        let item = snap["inventory"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["path"] == json!(f.project.join(file)) && i["kind"] == kind)
            .unwrap();
        assert_eq!(
            item["readers"].as_array().unwrap().contains(&json!("Grok")),
            expected,
            "{item}"
        );
    }
    Ok(())
}

#[test]
fn grok_switch_applies_before_the_first_deployment() -> Result<()> {
    let f = Fixture::new()?;
    toggle(&f, "Grok", false)?;
    let snap = toggle(&f, "Grok", true)?;
    assert_eq!(switch(&snap, "Grok")["applied"], true);
    assert_eq!(snap["skillSources"]["Grok"]["home"], json!([]));
    let snap = toggle(&f, "Grok", false)?;
    assert!(
        snap["skillSources"]["Grok"]["home"]
            .as_array()
            .unwrap()
            .contains(&json!("Claude Code"))
    );
    Ok(())
}

#[test]
fn grok_batch_keeps_its_own_skills_and_server_patch() -> Result<()> {
    let f = Fixture::new()?;
    let config = f.lib.home.join(".grok/config.toml");
    assert!(!config.parent().unwrap().exists());
    let mut request = rows(&f, &["Grok", "Claude Code"], "enable", &json!(1));
    request["rows"][0]["target"]["group"] = json!("Work/Review");
    request["rows"][0]["target"]["project"] = Value::Null;
    let (_, snap) = apply(&f, request.clone())?;
    let text = fs::read_to_string(&config)?;
    assert!(
        text.contains("hooks = false") && text.contains("mcp_servers"),
        "{text}"
    );
    assert!(f.lib.home.join(".grok/skills/review").is_symlink());
    request["rows"].as_array_mut().unwrap().pop();
    request["rows"][0]["action"] = json!("disable");
    request["version"] = snap["version"].clone();
    apply(&f, request)?;
    let text = fs::read_to_string(config)?;
    assert!(
        text.contains("hooks = false") && !text.contains("mcp_servers"),
        "{text}"
    );
    Ok(())
}

#[test]
fn skill_denies_leave_instructions_and_environment_untouched() -> Result<()> {
    let f = Fixture::new()?;
    let instructions = f.project.join("CLAUDE.md");
    fs::write(&instructions, "Review code")?;
    for dir in [".config/opencode", ".config/kilo"] {
        fs::create_dir_all(f.lib.home.join(dir))?;
    }
    let manual = f.project.join(".claude/skills/manual");
    fs::create_dir_all(&manual)?;
    fs::write(manual.join("SKILL.md"), "Manual skill")?;
    let (_, snap) = apply(&f, rows(&f, &["Claude Code"], "enable", &json!(1)))?;
    let visible = |s: &Value, h: &str| {
        let item = s["inventory"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["path"] == json!(instructions))
            .unwrap();
        item["readers"].as_array().unwrap().contains(&json!(h))
    };
    let environment = f.lib.home.join(".config/environment.d");
    assert!(!environment.exists());
    for h in ["OpenCode", "Kilo Code"] {
        assert_eq!(switch(&snap, h)["applied"], true);
        assert!(visible(&snap, h));
        let items = snap["inventory"]["items"].as_array().unwrap();
        let own = items
            .iter()
            .find(|item| item["path"] == json!(manual))
            .unwrap();
        assert!(own["readers"].as_array().unwrap().contains(&json!(h)));
        assert!(!readers(&snap).contains(&json!(h)));
        let off = toggle(&f, h, false)?;
        assert!(visible(&off, h) && readers(&off).contains(&json!(h)));
        let on = toggle(&f, h, true)?;
        assert!(visible(&on, h) && !readers(&on).contains(&json!(h)));
        assert!(!environment.exists());
    }
    Ok(())
}

#[test]
fn toggling_native_grok_servers_keeps_current_isolation() -> Result<()> {
    let f = Fixture::new()?;
    let path = f.lib.home.join(".grok/config.toml");
    fs::create_dir_all(path.parent().unwrap())?;
    fs::write(&path, "[mcp_servers.local]\ncommand = 'local'\n")?;
    f.change_catalog(|c| {
        c.groups.insert("Existing".into());
        c.labels
            .entry(format!("mcp:{}#local", path.display()))
            .or_default()
            .groups
            .insert("Existing".into());
    })?;
    let snap = f.lib.execute(Request::Scan)?;
    let mut request = rows(&f, &["Grok", "Claude Code"], "enable", &snap["version"]);
    request["rows"][0]["target"]["group"] = json!("Existing");
    request["rows"][0]["target"]["project"] = Value::Null;
    request["rows"][0]["adopt"] = json!(true);
    let (_, snap) = apply(&f, request.clone())?;
    assert!(fs::read_to_string(&path)?.contains("hooks = false"));
    request["rows"].as_array_mut().unwrap().pop();
    request["rows"][0]["action"] = json!("disable");
    request["rows"][0]["adopt"] = json!(false);
    request["version"] = snap["version"].clone();
    apply(&f, request.clone())?;
    let text = fs::read_to_string(&path)?;
    assert!(
        text.contains("hooks = false") && !text.contains("command"),
        "{text}"
    );
    let snap = toggle(&f, "Grok", false)?;
    request["rows"][0]["action"] = json!("enable");
    request["version"] = snap["version"].clone();
    apply(&f, request)?;
    let text = fs::read_to_string(&path)?;
    assert!(
        !text.contains("hooks = false") && text.contains("command"),
        "{text}"
    );
    Ok(())
}

#[test]
fn skill_readers_apply_project_rules_to_the_declared_name_per_location() -> Result<()> {
    let f = Fixture::new()?;
    fs::write(
        f.source.join("review/SKILL.md"),
        "---\nname: review-code\n---\nReview",
    )?;
    let other = f.project.join("second");
    fs::create_dir_all(&other)?;
    f.change_catalog(|c| {
        c.projects.insert(other.clone());
    })?;
    for dir in [".config/opencode", ".config/kilo"] {
        fs::create_dir_all(f.lib.home.join(dir))?;
    }
    let snap = f.lib.execute(Request::Scan)?;
    let mut request = rows(&f, &["Claude Code"], "enable", &snap["version"]);
    let (_, first) = apply(&f, request.clone())?;
    for h in ["OpenCode", "Kilo Code"] {
        assert_eq!(switch(&first, h)["denied"], json!(["review-code"]));
        assert!(!readers(&first).contains(&json!(h)));
    }
    request["version"] = first["version"].clone();
    request["rows"][0]["target"]["project"] = json!(other);
    apply(&f, request)?;
    fs::write(
        other.join("opencode.json"),
        r#"{"permission":{"skill":{"review-code":"allow"}}}"#,
    )?;
    let snap = f.lib.execute(Request::Scan)?;
    let item = snap["inventory"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["name"] == "review")
        .unwrap();
    assert!(readers(&snap).contains(&json!("OpenCode")));
    assert!(!readers(&snap).contains(&json!("Kilo Code")));
    for (project, expected) in [(&f.project, false), (&other, true)] {
        assert_eq!(
            item["locations"][project.to_str().unwrap()]
                .as_array()
                .unwrap()
                .contains(&json!("OpenCode")),
            expected
        );
    }
    Ok(())
}
