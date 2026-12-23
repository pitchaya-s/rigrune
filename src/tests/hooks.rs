use super::*;

const SETTINGS: &str = r#"{
  "model": "opus",
  "hooks": {
    "PreToolUse": [
      {"matcher": "Bash", "hooks": [{"type": "command", "command": "~/bin/guard.sh", "timeout": 5}]}
    ],
    "Stop": [{"hooks": [{"type": "command", "command": "~/bin/guard.sh"}]}]
  }
}
"#;

// Put hooks into a "Hooks" collection.
fn collect(f: &Fixture, ids: &[String]) -> Result<()> {
    f.change_catalog(|c| {
        c.groups.insert("Hooks".into());
        for id in ids {
            let mut labels = Labels::default();
            labels.groups.insert("Hooks".into());
            c.labels.insert(id.clone(), labels);
        }
    })
}

fn switch(
    f: &Fixture,
    group: &str,
    harness: &str,
    enable: bool,
    review: Option<String>,
) -> Result<Value> {
    f.lib.execute(Request::Switch {
        target: Target {
            group: group.into(),
            harness: harness.into(),
            project: Some(f.project.clone()),
        },
        enable,
        review,
        adopt: false,
        existing: Default::default(),
        minutes: None,
        exclude: Default::default(),
    })
}

fn apply(f: &Fixture, group: &str, harness: &str, enable: bool) -> Result<Value> {
    let plan = switch(f, group, harness, enable, None)?;
    assert_eq!(plan["blocked"], json!([]), "{harness}");
    switch(
        f,
        group,
        harness,
        enable,
        Some(plan["review"].as_str().unwrap().into()),
    )?;
    Ok(plan)
}

fn changes(plan: &Value) -> Vec<String> {
    serde_json::from_value(plan["changes"].clone()).unwrap()
}

fn write(path: &Path, text: &str) -> Result<()> {
    fs::create_dir_all(path.parent().unwrap())?;
    fs::write(path, text)?;
    Ok(())
}

fn json_file(path: &Path) -> Value {
    jsonc_parser::parse_to_serde_value(&fs::read_to_string(path).unwrap(), &Default::default())
        .unwrap()
        .unwrap()
}

fn home_hook(f: &Fixture) -> Result<(PathBuf, String)> {
    let source = f.lib.home.join(".claude/settings.json");
    write(&source, SETTINGS)?;
    let id = format!("hook:{}#guard", source.display());
    collect(f, std::slice::from_ref(&id))?;
    Ok((source, id))
}

#[test]
fn a_claude_code_hook_reaches_each_harness_in_its_format() -> Result<()> {
    let f = Fixture::new()?;
    let (source, _) = home_hook(&f)?;
    // Gemini CLI keeps hooks in a settings file that already exists.
    let gemini = f.project.join(".gemini/settings.json");
    write(&gemini, "{\n  \"security\": {}\n}\n")?;
    for (harness, rel, event) in [
        ("Codex", ".codex/hooks.json", "PreToolUse"),
        ("Gemini CLI", ".gemini/settings.json", "BeforeTool"),
        ("Antigravity", ".agents/hooks.json", "PreToolUse"),
        ("GitHub Copilot", ".github/hooks/guard.json", "PreToolUse"),
        ("Kiro", ".kiro/hooks/guard.json", "PreToolUse"),
    ] {
        let path = f.project.join(rel);
        let before = path.exists().then(|| fs::read_to_string(&path).unwrap());
        let plan = apply(&f, "Hooks", harness, true)?;
        assert!(
            changes(&plan)
                .iter()
                .any(|c| c.starts_with("Hook · guard from")),
            "{plan}"
        );
        let text = fs::read_to_string(&path)?;
        assert!(
            text.contains("guard.sh") && text.contains(event),
            "{harness}: {text}"
        );
        let adapted = text.contains(" hook run --from ");
        assert_eq!(
            adapted,
            matches!(harness, "Gemini CLI" | "Antigravity" | "Kiro"),
            "{harness}"
        );
        // A plain scan finds the hook as that harness's own.
        let mut catalog = Catalog::default();
        catalog.projects.insert(f.project.clone());
        let raw = crate::inventory::scan(&f.lib.home, &catalog);
        let found = raw
            .items
            .iter()
            .find(|item| item.path == path && item.kind == "Hook")
            .unwrap_or_else(|| panic!("{harness} did not rediscover {rel}"));
        assert_eq!(found.readers[0], harness);
        assert_eq!(found.hook.as_ref().unwrap().commands(), ["~/bin/guard.sh"]);
        // The library credits the original instead of listing a second hook.
        let scan = f.lib.execute(Request::Scan)?;
        let items = scan["inventory"]["items"].as_array().unwrap();
        assert!(
            !items
                .iter()
                .any(|item| item["path"] == json!(path) && item["kind"] == "Hook"),
            "{harness}"
        );
        let original = items
            .iter()
            .find(|i| i["path"] == json!(source) && i["kind"] == "Hook")
            .unwrap();
        assert_eq!(
            original["locations"][f.project.to_str().unwrap()],
            json!([harness])
        );
        apply(&f, "Hooks", harness, false)?;
        match before {
            Some(text) => assert_eq!(fs::read_to_string(&path)?, text, "{harness}"),
            None => assert!(!path.exists(), "{harness}"),
        }
    }
    // These run Claude Code's home hooks already, and a second copy would run twice.
    for harness in ["Claude Code", "Cursor", "Grok"] {
        let plan = switch(&f, "Hooks", harness, true, None)?;
        assert!(
            changes(&plan).contains(&format!(
                "Already read · {harness} runs guard from {}",
                source.display()
            )),
            "{plan}"
        );
    }
    let plan = switch(&f, "Hooks", "OpenCode", true, None)?;
    assert!(
        changes(&plan).iter().any(
            |s| s.contains("Left out · guard · OpenCode runs hooks only as JavaScript plugins")
        )
    );
    assert!(
        plan["blocked"][0]
            .as_str()
            .unwrap()
            .contains("Nothing to install")
    );
    Ok(())
}

#[test]
fn hook_entries_survive_harness_edits_and_follow_their_source() -> Result<()> {
    let f = Fixture::new()?;
    let (source, _) = home_hook(&f)?;
    let path = f.project.join(".codex/hooks.json");
    write(
        &path,
        "{\"hooks\": {\"Stop\": [{\"hooks\": [{\"type\": \"command\", \"command\": \"mine.sh\"}]}]}}",
    )?;
    apply(&f, "Hooks", "Codex", true)?;
    let written = json_file(&path);
    assert_eq!(written["hooks"]["Stop"].as_array().unwrap().len(), 2);
    assert_eq!(written["hooks"]["PreToolUse"][0]["matcher"], "Bash");
    // Codex rewrites its file. RigRune still owns its entries.
    let mut edited = written.clone();
    edited["hooks"]["SessionStart"] = json!([{"hooks":[{"type":"command","command":"theirs.sh"}]}]);
    fs::write(&path, serde_json::to_string(&edited)?)?;
    // The hook's entry shows only the handlers that run its command.
    let entry = f.lib.execute(Request::Inspect {
        id: format!("hook:{}#mine", path.display()),
        private: false,
        entry: true,
    })?;
    let fragment = entry["text"].as_str().unwrap();
    assert!(
        fragment.contains("mine.sh") && !fragment.contains("theirs.sh"),
        "{fragment}"
    );
    assert_eq!(entry["editable"], false);
    // RigRune's editor can change the rest of the file too.
    let text = fs::read_to_string(&path)?;
    let edit = |review: Option<String>| {
        f.lib.execute(Request::Edit {
            id: format!("hook:{}#mine", path.display()),
            expected: crate::deploy::hash(&text),
            text: text.replacen("{", "{\"model\": \"gpt\", ", 1),
            review,
            entry: false,
        })
    };
    let plan = edit(None)?;
    edit(Some(plan["review"].as_str().unwrap().into()))?;
    assert_eq!(json_file(&path)["model"], "gpt");
    // The source changes, so a refresh rewrites the entries.
    fs::write(
        &source,
        SETTINGS.replace("\"timeout\": 5", "\"timeout\": 9"),
    )?;
    let refresh = |review| {
        f.lib.execute(Request::Refresh {
            target: Target {
                group: "Hooks".into(),
                harness: "Codex".into(),
                project: Some(f.project.clone()),
            },
            exclude: None,
            review,
            adopt: false,
            existing: Default::default(),
        })
    };
    let plan = refresh(None)?;
    assert!(
        changes(&plan).contains(&format!("Edit hooks · {}", path.display())),
        "{plan}"
    );
    refresh(Some(plan["review"].as_str().unwrap().into()))?;
    let updated = json_file(&path);
    assert_eq!(updated["hooks"]["PreToolUse"][0]["hooks"][0]["timeout"], 9);
    apply(&f, "Hooks", "Codex", false)?;
    let rest = json_file(&path);
    assert_eq!(
        rest,
        json!({"model":"gpt","hooks":{
            "Stop":[{"hooks":[{"type":"command","command":"mine.sh"}]}],
            "SessionStart":[{"hooks":[{"type":"command","command":"theirs.sh"}]}]
        }})
    );
    Ok(())
}

#[test]
fn hooks_and_mcp_servers_share_gemini_settings() -> Result<()> {
    let f = Fixture::new()?;
    home_hook(&f)?;
    let path = f.project.join(".gemini/settings.json");
    apply(&f, "Work/Review", "Gemini CLI", true)?;
    apply(&f, "Hooks", "Gemini CLI", true)?;
    let both = json_file(&path);
    assert!(both["mcpServers"]["docs"].is_object());
    assert_eq!(
        both["hooks"]["BeforeTool"][0]["matcher"],
        "run_shell_command"
    );
    assert_eq!(both["hooks"]["AfterAgent"][0]["hooks"][0]["name"], "guard");
    apply(&f, "Work/Review", "Gemini CLI", false)?;
    let hooks = json_file(&path);
    assert!(hooks.get("mcpServers").is_none() && hooks["hooks"].is_object());
    apply(&f, "Work/Review", "Gemini CLI", true)?;
    apply(&f, "Hooks", "Gemini CLI", false)?;
    let servers = json_file(&path);
    assert!(servers.get("hooks").is_none() && servers["mcpServers"].is_object());
    apply(&f, "Work/Review", "Gemini CLI", false)?;
    assert!(!path.exists());
    Ok(())
}

#[test]
fn library_hooks_find_their_scripts() -> Result<()> {
    let f = Fixture::new()?;
    let file = f.source.join("hooks/format.json");
    write(
        &file,
        r#"{"description":"Format edits","hooks":{"PostToolUse":[{"matcher":"Edit|Write","hooks":[{"type":"command","command":"bash ${CLAUDE_PLUGIN_ROOT}/hooks/format/run.sh"}]}]}}"#,
    )?;
    write(&f.source.join("hooks/format/run.sh"), "#!/bin/sh\nexit 0\n")?;
    let id = format!("hook:{}#format", file.display());
    collect(&f, std::slice::from_ref(&id))?;
    let scan = f.lib.execute(Request::Scan)?;
    let item = scan["inventory"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == json!(id))
        .cloned()
        .unwrap();
    assert_eq!(
        item["description"],
        "Runs on PostToolUse on Edit, Write. Command: bash ${CLAUDE_PLUGIN_ROOT}/hooks/format/run.sh"
    );
    apply(&f, "Hooks", "Claude Code", true)?;
    let settings = json_file(&f.project.join(".claude/settings.json"));
    assert_eq!(
        settings["hooks"]["PostToolUse"][0]["hooks"][0]["command"],
        format!("bash {}/hooks/format/run.sh", f.source.display())
    );
    // Grok reads JSON in its own dialect, so the command runs through RigRune.
    apply(&f, "Hooks", "Grok", true)?;
    let grok = fs::read_to_string(f.project.join(".grok/hooks/format.json"))?;
    assert!(grok.contains("--from grok --to claude"), "{grok}");
    // The collection carries the script with the hook.
    let pack = crate::package::Package::export(
        &BTreeSet::from([id]),
        &crate::inventory::scan_source(&f.source)?,
        &Catalog::default(),
    )?;
    assert_eq!(pack.hook_files["format/run.sh"], "#!/bin/sh\nexit 0\n");
    assert!(pack.hooks["format.json"].contains("CLAUDE_PLUGIN_ROOT"));
    Ok(())
}

#[test]
fn grok_gets_a_native_copy_when_it_skips_claude_hooks() -> Result<()> {
    let f = Fixture::new()?;
    home_hook(&f)?;
    write(
        &f.lib.home.join(".grok/config.toml"),
        "[compat.claude]\nhooks = false\n",
    )?;
    let plan = apply(&f, "Hooks", "Grok", true)?;
    assert!(!changes(&plan).iter().any(|c| c.contains("Already read")));
    assert!(f.project.join(".grok/hooks/guard.json").is_file());
    Ok(())
}

#[test]
fn delete_native_hook_beside_deployed_mcp_and_undo() -> Result<()> {
    let f = Fixture::new()?;
    let path = f.project.join(".gemini/settings.json");
    write(
        &path,
        r#"{
      "hooks":{"BeforeTool":[{"hooks":[{"type":"command","name":"audit-log","command":"audit"}]}]},
      "theme":"dark"
    }"#,
    )?;
    apply(&f, "Work", "Gemini CLI", true)?;
    let original = fs::read_to_string(&path)?;
    let delete = || -> Result<String> {
        let snap = f.lib.execute(Request::Scan)?;
        let request = |review| Request::DeleteResources {
            version: snap["version"].as_u64().unwrap(),
            ids: BTreeSet::from([format!("hook:{}#audit-log", path.display())]),
            review,
        };
        let id = f.lib.execute(request(None))?["review"]
            .as_str()
            .unwrap()
            .to_owned();
        let result = f.lib.execute(request(Some(id.clone())))?;
        assert_eq!(result["inventory"]["warnings"], json!([]));
        assert!(!fs::read_to_string(&path)?.contains("audit-log"));
        assert!(json_file(&path)["mcpServers"]["docs"].is_object());
        Ok(id)
    };
    let id = delete()?;
    f.lib.execute(Request::Restore { id })?;
    assert_eq!(fs::read_to_string(&path)?, original);
    delete()?;
    apply(&f, "Work", "Gemini CLI", false)?;
    assert_eq!(json_file(&path)["theme"], "dark");
    assert!(json_file(&path).get("mcpServers").is_none());
    assert!(!fs::read_to_string(&path)?.contains("audit-log"));
    Ok(())
}

#[test]
fn opencode_skips_unsupported_hooks_and_deploys_other_members() -> Result<()> {
    let f = Fixture::new()?;
    let (source, id) = home_hook(&f)?;
    f.change_catalog(|c| {
        c.labels.get_mut(&id).unwrap().groups.insert("Work".into());
    })?;
    let target = Target {
        group: "Work".into(),
        harness: "OpenCode".into(),
        project: None,
    };
    let review = |review| {
        f.lib.execute(Request::Switch {
            target: target.clone(),
            enable: true,
            adopt: false,
            existing: Default::default(),
            minutes: None,
            review,
            exclude: Default::default(),
        })
    };
    let plan = review(None)?;
    assert_eq!(plan["blocked"], json!([]), "{plan}");
    assert!(
        changes(&plan)
            .iter()
            .any(|c| c.contains("Left out · guard · OpenCode"))
    );
    let snap = review(Some(plan["review"].as_str().unwrap().into()))?;
    assert_eq!(snap["assignments"][0]["excluded"], json!([id]));
    let config = f.lib.home.join(".config/opencode/opencode.json");
    assert!(json_file(&config)["mcp"]["docs"].is_object());
    assert!(
        f.lib
            .home
            .join(".config/opencode/skills/review/SKILL.md")
            .is_file()
    );
    assert!(!fs::read_to_string(&config)?.contains("guard"));
    assert_eq!(fs::read_to_string(source)?, SETTINGS);
    let refresh = f.lib.execute(Request::Refresh {
        target,
        adopt: false,
        existing: Default::default(),
        exclude: None,
        review: None,
    })?;
    assert_eq!(refresh["blocked"], json!([]));
    assert!(!refresh["changes"].to_string().contains("guard"));
    Ok(())
}

#[test]
fn hook_only_opencode_row_does_not_block_other_destinations() -> Result<()> {
    let f = Fixture::new()?;
    home_hook(&f)?;
    let snap = f.lib.execute(Request::Scan)?;
    let rows = ["OpenCode", "Gemini CLI"].map(
        |h| json!({"action":"enable","target":{"group":"Hooks","harness":h,"project":f.project}}),
    );
    let mut request = json!({"action":"batch","version":snap["version"],"rows":rows});
    let plan = f.lib.execute(serde_json::from_value(request.clone())?)?;
    assert_eq!(plan["blocked"], json!([]), "{plan}");
    request["review"] = plan["review"].clone();
    let result = f.lib.execute(serde_json::from_value(request)?)?;
    assert_eq!(result["assignments"].as_array().unwrap().len(), 1);
    assert_eq!(result["assignments"][0]["target"]["harness"], "Gemini CLI");
    assert!(f.project.join(".gemini/settings.json").exists());
    assert!(!f.project.join("opencode.json").exists());
    Ok(())
}

#[test]
fn opencode_mixed_collection_keeps_deployment_isolation() -> Result<()> {
    let f = Fixture::new()?;
    let (_, hook) = home_hook(&f)?;
    let folder = f.lib.home.join(".config/opencode");
    fs::create_dir_all(&folder)?;
    let rules = folder.join("opencode.jsonc");
    fs::write(
        &rules,
        r#"{"mcp":{"mine":{"type":"local","command":["mine"]}}}"#,
    )?;
    apply(&f, "Shared", "Claude Code", true)?;
    assert_eq!(json_file(&rules)["permission"]["skill"]["review"], "deny");
    let server = format!("mcp:{}#docs", f.source.join(".mcp.json").display());
    collect(&f, &[hook, server])?;
    let request = |enable, review| {
        f.lib.execute(Request::Switch {
            target: Target {
                group: "Hooks".into(),
                harness: "OpenCode".into(),
                project: None,
            },
            enable,
            review,
            adopt: false,
            existing: Default::default(),
            exclude: Default::default(),
            minutes: None,
        })
    };
    for enable in [true, false] {
        let plan = request(enable, None)?;
        assert_eq!(plan["blocked"], json!([]), "{plan}");
        request(enable, Some(plan["review"].as_str().unwrap().to_owned()))?;
        assert_eq!(json_file(&rules)["permission"]["skill"]["review"], "deny");
        assert_eq!(folder.join("opencode.json").exists(), enable);
    }
    Ok(())
}
