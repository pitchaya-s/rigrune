use super::*;
#[test]
fn linked_installations_reuse_known_skills_and_require_trust_for_new_roots() -> Result<()> {
    let f = Fixture::new()?;
    let links = f.lib.home.join(".claude/skills");
    fs::create_dir_all(&links)?;
    let alias = links.join("review-alias");
    symlink(f.source.join("review"), &alias)?;
    let outside = f.lib.home.join("outside");
    fs::create_dir(&outside)?;
    fs::write(
        outside.join("SKILL.md"),
        "---\ndescription: unseen-private-text\n---",
    )?;
    symlink(&outside, links.join("unknown"))?;
    let scan = f.lib.execute(Request::Scan)?;
    let skills = scan["inventory"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["kind"] == "Skill")
        .collect::<Vec<_>>();
    assert_eq!(skills.len(), 1);
    assert_eq!(skills[0]["links"], json!([alias]));
    assert!(
        skills[0]["readers"]
            .as_array()
            .unwrap()
            .contains(&json!("Claude Code"))
    );
    assert_eq!(scan["inventory"]["warnings"].as_array().unwrap().len(), 1);
    assert!(!scan.to_string().contains("unseen-private-text"));
    Ok(())
}

#[test]
fn linked_agents_name_the_folder_to_add_and_resolve_once_it_is_added() -> Result<()> {
    let f = Fixture::new()?;
    let home = &f.lib.home;
    let write = |path: &str| -> Result<PathBuf> {
        let path = home.join(path);
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(&path, "---\ndescription: unseen-private-text\n---\n")?;
        Ok(path)
    };
    let agent = write("dotfiles/claude/agents/helper.md")?;
    let stray = write("agents/stray.md")?;
    let link = home.join(".claude/agents/helper.md");
    fs::create_dir_all(link.parent().unwrap())?;
    symlink(&agent, &link)?;
    symlink(&stray, home.join(".claude/agents/stray.md"))?;
    let warnings = |scan: &Value| {
        let list = scan["inventory"]["warnings"].as_array().unwrap().clone();
        list.iter()
            .map(|w| w.as_str().unwrap().split_once(" · ").unwrap().1.to_owned())
            .collect::<Vec<_>>()
    };

    // Reading a linked file, or offering all of home, needs someone's consent.
    let mut scan = f.lib.execute(Request::Scan)?;
    let folder = home.join("dotfiles/claude");
    let found = warnings(&scan);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].ends_with(&format!("index {} if you trust it.", folder.display())));
    assert_eq!(found[1], crate::inventory::LINKED);
    assert!(!scan.to_string().contains("unseen-private-text"));

    let mut catalog: Catalog = serde_json::from_value(scan["catalog"].take())?;
    catalog.sources.insert(folder);
    let scan = f.lib.execute(Request::Save {
        version: scan["version"].as_u64().unwrap(),
        catalog,
    })?;
    assert_eq!(warnings(&scan), [crate::inventory::LINKED]);
    let items = scan["inventory"]["items"].as_array().unwrap();
    let item = items.iter().find(|i| i["name"] == "helper.md").unwrap();
    assert_eq!(item["links"], json!([link]));
    assert_eq!(item["locations"]["Home"][0], "Claude Code");
    Ok(())
}

#[test]
fn custom_home_paths_are_shared_by_discovery_and_deployment_only_at_home() -> Result<()> {
    let f = Fixture::new()?;
    let root = f.lib.home.join("custom");
    fs::create_dir_all(root.join("skills/existing"))?;
    fs::write(root.join("skills/existing/SKILL.md"), "existing")?;
    fs::write(root.join("settings.json"), r#"{"model":"example"}"#)?;
    f.change_catalog(|c| {
        c.roots.insert(".claude".into(), root.clone());
    })?;
    let scan = f.lib.execute(Request::Scan)?;
    let list = scan["inventory"]["items"].as_array().unwrap();
    assert!(list.iter().any(|r| r["name"] == "existing"));
    let settings = list.iter().find(|r| r["name"] == "settings.json").unwrap();
    let doc = f.lib.execute(Request::Inspect {
        id: settings["id"].as_str().unwrap().into(),
        private: false,
        entry: false,
    })?;
    assert_eq!(doc["fields"][0]["value"], "example");
    let enable = |review| {
        f.lib.execute(Request::Switch {
            target: Target {
                harness: "Claude Code".into(),
                project: None,
                group: "Shared".into(),
            },
            enable: true,
            review,
            adopt: false,
            existing: Default::default(),
            minutes: None,
            exclude: Default::default(),
        })
    };
    enable(Some(enable(None)?["review"].as_str().unwrap().into()))?;
    assert!(root.join("skills/review").is_symlink());
    assert!(!f.lib.home.join(".claude").exists());
    assert!(f.change_catalog(|c| c.roots.clear()).is_err());
    f.apply("Shared", true)?;
    assert!(f.project.join(".claude/skills/review").is_symlink());
    Ok(())
}
/// As with `CLAUDE_CONFIG_DIR`, which the other harnesses ignore.
#[test]
fn only_its_own_harness_finds_a_folder_that_moved() -> Result<()> {
    let f = Fixture::new()?;
    let (old, new) = (f.lib.home.join(".claude"), f.lib.home.join("custom"));
    fs::create_dir_all(&old)?;
    fs::write(old.join("settings.json"), "{}")?;
    fs::create_dir_all(new.join("skills/tidy"))?;
    fs::write(new.join("skills/tidy/SKILL.md"), "Tidy")?;
    for (path, name) in [(&f.lib.home, "old-docs"), (&new, "new-docs")] {
        let servers = json!({"mcpServers":{name:{"command":"docs"}}});
        fs::write(path.join(".claude.json"), servers.to_string())?;
    }
    f.change_catalog(|c| {
        c.roots.insert(".claude".into(), new.clone());
    })?;
    let readers = |name: &str| -> Result<Value> {
        let scan = f.lib.execute(Request::Scan)?;
        let items = scan["inventory"]["items"].as_array().unwrap();
        let item = items.iter().find(|i| i["name"] == name);
        Ok(item.map_or(Value::Null, |i| i["readers"].clone()))
    };
    assert_eq!(readers("tidy")?, json!(["Claude Code"]));
    assert_eq!(readers("new-docs")?, json!(["Claude Code"]));
    assert_eq!(readers("old-docs")?, Value::Null);

    // A rule in the old folder would block nothing.
    let mut request = json!({"action":"permissions","operation":"set","changes":[
        {"command":"git push","harness":"Claude Code","decision":"block"}]});
    let plan = f.lib.execute(serde_json::from_value(request.clone())?)?;
    request["review"] = plan["review"].clone();
    f.lib.execute(serde_json::from_value(request)?)?;
    assert!(fs::read_to_string(new.join("settings.json"))?.contains("git push"));
    assert_eq!(fs::read_to_string(old.join("settings.json"))?, "{}");

    // Every harness follows a link.
    fs::remove_dir_all(&old)?;
    symlink(&new, &old)?;
    let all = readers("tidy")?;
    assert!(all.as_array().unwrap().contains(&json!("Cursor")), "{all}");
    assert_eq!(readers("new-docs")?, Value::Null);
    assert_eq!(readers("old-docs")?[0], "Claude Code");
    Ok(())
}
#[test]
fn reject_linked_or_missing_home_mapping() -> Result<()> {
    let f = Fixture::new()?;
    let alias = f.lib.home.join("alias");
    symlink(&f.source, &alias)?;
    for root in [alias, f.lib.home.join("gone")] {
        assert!(
            f.change_catalog(|c| {
                c.roots.insert(".codex".into(), root);
            })
            .is_err()
        );
    }
    Ok(())
}

#[test]
fn private_account_files_open_read_only_on_request() -> Result<()> {
    let f = Fixture::new()?;
    fs::write(
        f.lib.home.join(".claude.json"),
        r#"{"mcpServers":{"account-docs":{"command":"docs"}},"userID":"x"}"#,
    )?;
    let scan = f.lib.execute(Request::Scan)?;
    let item = scan["inventory"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["name"] == "account-docs")
        .cloned()
        .unwrap();
    let id = item["id"].as_str().unwrap().to_owned();
    let inspect = |private| {
        f.lib.execute(Request::Inspect {
            id: id.clone(),
            private,
            entry: false,
        })
    };
    let hidden = inspect(false).unwrap_err().to_string();
    assert!(hidden.contains("Show private files"), "{hidden}");
    let doc = inspect(true)?;
    assert_eq!(doc["private"], true);
    assert_eq!(doc["editable"], false);
    assert!(doc["text"].as_str().unwrap().contains("userID"));
    let edit = f.lib.execute(Request::Edit {
        id: id.clone(),
        expected: doc["revision"].as_str().unwrap().into(),
        text: "{}".into(),
        review: None,
        entry: false,
    });
    assert!(edit.is_err());

    // The server's own entry needs no setting and leaves account state out.
    let entry = f.lib.execute(Request::Inspect {
        id: id.clone(),
        private: false,
        entry: true,
    })?;
    let fragment = entry["text"].as_str().unwrap();
    assert!(!fragment.contains("userID"), "{fragment}");
    assert_eq!(entry["editable"], true);
    let edit = |review| {
        f.lib.execute(Request::Edit {
            id: id.clone(),
            expected: entry["revision"].as_str().unwrap().into(),
            text: fragment.replace("\"docs\"", "\"docs2\""),
            review,
            entry: true,
        })
    };
    let plan = edit(None)?;
    assert!(!plan.to_string().contains("userID"), "{plan}");
    edit(Some(plan["review"].as_str().unwrap().into()))?;
    let saved = fs::read_to_string(f.lib.home.join(".claude.json"))?;
    assert!(
        saved.contains("\"docs2\"") && saved.contains("\"userID\":\"x\""),
        "{saved}"
    );
    Ok(())
}

#[test]
fn copies_are_found_under_any_name_but_shared_servers_are_not_copies() -> Result<()> {
    let f = Fixture::new()?;
    let write = |path: PathBuf, text: &str| -> Result<String> {
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(&path, text)?;
        let folder = path.file_name().unwrap() == "SKILL.md";
        let path = if folder {
            path.parent().unwrap()
        } else {
            &path
        };
        Ok(path.to_str().unwrap().to_owned())
    };
    let home = &f.lib.home;
    let text = fs::read_to_string(f.source.join("review/SKILL.md"))?;
    let original = f.source.join("review").to_str().unwrap().to_owned();
    let copy = write(home.join(".claude/skills/check-patch/SKILL.md"), &text)?;
    // The same description with another file isn't a copy.
    let longer = write(home.join(".codex/skills/longer/SKILL.md"), &text)?;
    write(home.join(".codex/skills/longer/notes.md"), "more")?;
    // The same name with other contents is another version.
    let other = write(home.join(".codex/skills/Review/SKILL.md"), "Other")?;
    let server = r#"{"mcpServers":{"mine":{"command":"example","args":["private-canary"]}}}"#;
    let file = write(home.join(".cursor/mcp.json"), server)?;
    let entry = format!("mcp:{file}#mine");
    let docs = format!("mcp:{}#docs", f.source.join(".mcp.json").display());

    // Every harness needs its own entry for a remote server.
    let remote = "[mcp_servers.web]\nurl = \"https://example.org/mcp\"\n";
    write(home.join(".codex/config.toml"), remote)?;
    write(home.join(".grok/config.toml"), remote)?;

    // Hooks from two repositories can start different scripts with one command.
    let mut hooks = vec![];
    let command = "bash ${CLAUDE_PLUGIN_ROOT}/hooks/gate/run.sh";
    let hook =
        json!({"hooks":{"Stop":[{"hooks":[{"type":"command","command":command}]}]}}).to_string();
    let mut scan = f.lib.execute(Request::Scan)?;
    let mut catalog: Catalog = serde_json::from_value(scan["catalog"].take())?;
    for (folder, script) in [("one", "true"), ("two", "true"), ("three", "false")] {
        let root = home.join(folder);
        write(root.join("hooks/gate/run.sh"), script)?;
        let file = write(root.join("hooks/gate.json"), &hook)?;
        hooks.push(format!("hook:{file}#gate"));
        catalog.sources.insert(root);
    }
    f.lib.execute(Request::Save {
        version: scan["version"].as_u64().unwrap(),
        catalog,
    })?;
    hooks.pop();

    let copies = || -> Result<BTreeSet<BTreeSet<String>>> {
        let scan = f.lib.execute(Request::Scan)?;
        assert_ne!(scan["variants"][&original], scan["variants"][&other]);
        Ok(serde_json::from_value(scan["copies"].clone())?)
    };
    let skills = BTreeSet::from([original.clone(), copy.clone()]);
    let servers = BTreeSet::from([docs.clone(), entry.clone()]);
    let hooks = hooks.into_iter().collect::<BTreeSet<_>>();
    let found = [skills.clone(), servers, hooks.clone()].into();
    assert_eq!(copies()?, found, "not {longer}");

    let share = |review| {
        f.lib.execute(Request::McpConsolidate {
            id: docs.clone(),
            others: [entry.clone()].into(),
            unlink: Default::default(),
            mode: crate::mcp::shared::Mode::Global,
            idle: 60,
            review,
        })
    };
    share(Some(share(None)?["review"].as_str().unwrap().into()))?;
    assert_eq!(copies()?, [skills, hooks].into());
    Ok(())
}
