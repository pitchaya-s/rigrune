use super::*;
#[test]
fn scan_shared_readers_and_native_mcp_tables() -> Result<()> {
    let f = Fixture::new()?;
    for (path, text) in [
        (
            ".agents/skills/sort/SKILL.md",
            "---\ndescription: Sort\n---",
        ),
        (
            ".codex/config.toml",
            "[mcp_servers.local]\ncommand='example'",
        ),
        (
            ".config/kilo/kilo.jsonc",
            "{ //hello\n \"mcp\":{\"remote\":{} }}",
        ),
    ] {
        let path = f.lib.home.join(path);
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, text)?;
    }
    let inv = crate::inventory::scan(&f.lib.home, &Catalog::default());
    assert!(inv.warnings.is_empty(), "{:?}", inv.warnings);
    assert_eq!(inv.items.len(), 5);
    let skill = inv.items.iter().find(|r| r.name == "sort").unwrap();
    assert!(skill.readers.contains(&"Codex") && skill.readers.contains(&"Kiro"));
    assert_eq!(skill.description, "Sort");
    Ok(())
}

#[test]
fn native_mcp_roundtrip_preserves_comments_and_unmanaged_bytes() -> Result<()> {
    for (host, path, text, key) in [
        (
            "Codex",
            ".codex/config.toml",
            "# My prefs\nmodel = 'example'\n[mcp_servers.custom]\ncommand='local'\n",
            "mcp_servers",
        ),
        (
            "Kilo Code",
            "kilo.jsonc",
            "{\n // existing\n \"mcp\": {\"custom\": {\"enabled\":false},},\n}",
            "mcp",
        ),
        (
            "Claude Code",
            ".mcp.json",
            "{ \"mcpServers\":{ \"custom\": {} },\"other\":42 }",
            "mcpServers",
        ),
    ] {
        let f = Fixture::new()?;
        let file = f.project.join(path);
        fs::create_dir_all(file.parent().unwrap())?;
        fs::write(&file, text)?;
        let change = |enable, review| {
            f.lib.execute(Request::Switch {
                minutes: None,
                target: Target {
                    group: "Work".into(),
                    harness: host.into(),
                    project: Some(f.project.clone()),
                },
                enable,
                adopt: false,
                exclude: Default::default(),
                review,
            })
        };
        for enable in [true, false] {
            let plan = change(enable, None)?;
            assert_eq!(plan["blocked"], json!([]));
            change(enable, Some(plan["review"].as_str().unwrap().into()))?;
            let conf = crate::inventory::parse_config(&file)?;
            assert!(conf[key]["custom"].is_object());
            assert_eq!(conf[key]["docs"].is_object(), enable);
        }
        assert_eq!(fs::read_to_string(file)?, text);
    }
    Ok(())
}

#[test]
fn duplicate_and_conflicting_native_names_block_writes() -> Result<()> {
    let f = Fixture::new()?;
    for text in [
        r#"{"mcpServers":{},"mcpServers":{}}"#,
        r#"{"mcpServers":{"docs":{"command":"other"}}}"#,
    ] {
        fs::write(f.project.join(".mcp.json"), text)?;
        assert!(
            !f.switch("Work", true, None)?["blocked"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }
    Ok(())
}

#[test]
fn pause_and_resume_native_servers_with_overlapping_groups() -> Result<()> {
    for (h, path, body) in [
        (
            "Kiro",
            ".kiro/settings/mcp.json",
            r#"{"untouched":"value","mcpServers":{"alpha":{"env":{"TOKEN":"private-canary"}},"omega":{"command":"other"}}}"#,
        ),
        (
            "OpenCode",
            "opencode.jsonc",
            "{ /* comment */ \"mcp\":{\"omega\":{}, \"alpha\":{} }}",
        ),
        (
            "Grok",
            ".grok/config.toml",
            "# Keep this comment\n[mcp_servers.alpha]\nurl='https://example.com'\n[mcp_servers.omega]\ncommand='other'\n",
        ),
        (
            "Codex",
            ".codex/config.toml",
            "# Global\nmodel = 'fast'\n[mcp_servers.alpha]\ncommand='local'\n[mcp_servers.omega]\ncommand='other'\n",
        ),
    ] {
        let f = Fixture::new()?;
        let file = f.project.join(path);
        fs::create_dir_all(file.parent().unwrap())?;
        fs::write(&file, body)?;
        let mut snapshot = f.lib.execute(Request::Scan)?;
        let mut catalog: Catalog = serde_json::from_value(snapshot["catalog"].take())?;
        let id = format!("mcp:{}#alpha", file.display());
        for name in ["One", "Two"] {
            catalog.groups.insert(name.into());
            catalog
                .labels
                .entry(id.clone())
                .or_default()
                .groups
                .insert(name.into());
        }
        f.lib.execute(Request::Save {
            version: 1,
            catalog,
        })?;
        let change = |group: &str, enable: bool, adopt: bool| -> Result<Value> {
            let request = |review| Request::Switch {
                minutes: None,
                target: Target {
                    group: group.into(),
                    harness: h.into(),
                    project: Some(f.project.clone()),
                },
                enable,
                adopt,
                exclude: Default::default(),
                review,
            };
            let plan = f.lib.execute(request(None))?;
            ensure!(plan["blocked"] == json!([]), "{}", plan["blocked"]);
            f.lib
                .execute(request(Some(plan["review"].as_str().unwrap().into())))
        };
        assert!(change("One", true, false).is_err());
        change("One", true, true)?;
        change("Two", true, false)?;
        change("One", false, false)?;
        assert_eq!(fs::read_to_string(&file)?, body);
        let paused = change("Two", false, false)?;
        assert!(!paused.to_string().contains("private-canary"));
        assert!(
            !fs::read_to_string(f.lib.root.join("library-v1.json"))?.contains("private-canary")
        );
        assert!(fs::read_to_string(&file)?.contains("omega"));
        assert!(!fs::read_to_string(&file)?.contains("alpha"));
        change("One", true, false)?;
        assert_eq!(fs::read_to_string(&file)?, body);
    }
    Ok(())
}

#[test]
fn existing_and_imported_servers_compose_in_either_order() -> Result<()> {
    for (harness, file, original) in [
        (
            "Claude Code",
            ".mcp.json",
            r#"{"untouched":true,"mcpServers":{"local":{"command":"test"}}}"#,
        ),
        (
            "Codex",
            ".codex/config.toml",
            "# Kept\n[mcp_servers.local]\ncommand='test'\n",
        ),
        (
            "OpenCode",
            "opencode.jsonc",
            r#"{/* Kept */ "mcp":{"local":{"type":"local","command":["test"]}}}"#,
        ),
    ] {
        for first in ["Existing", "Imported"] {
            let f = Fixture::new()?;
            let file = f.project.join(file);
            fs::create_dir_all(file.parent().unwrap())?;
            fs::write(&file, original)?;
            let mut snap = f.lib.execute(Request::Scan)?;
            let mut catalog: Catalog = serde_json::from_value(snap["catalog"].take())?;
            for (group, id) in [
                ("Existing", format!("mcp:{}#local", file.display())),
                (
                    "Imported",
                    format!("mcp:{}/.mcp.json#docs", f.source.display()),
                ),
            ] {
                catalog.groups.insert(group.into());
                catalog
                    .labels
                    .entry(id)
                    .or_default()
                    .groups
                    .insert(group.into());
            }
            f.lib.execute(Request::Save {
                version: 1,
                catalog,
            })?;
            let toggle = |group: &str, enable| -> Result<Value> {
                let request = |review| Request::Switch {
                    minutes: None,
                    adopt: group == "Existing",
                    exclude: Default::default(),
                    enable,
                    review,
                    target: Target {
                        group: group.into(),
                        harness: harness.into(),
                        project: Some(f.project.clone()),
                    },
                };
                let plan = f.lib.execute(request(None))?;
                ensure!(plan["blocked"] == json!([]), "{}", plan["blocked"]);
                f.lib
                    .execute(request(Some(plan["review"].as_str().unwrap().into())))
            };
            toggle(first, true)?;
            let both = toggle(
                if first == "Existing" {
                    "Imported"
                } else {
                    "Existing"
                },
                true,
            )?;
            assert_eq!(
                both["inventory"]["items"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|r| r["name"] == "docs")
                    .count(),
                1
            );
            assert!(fs::read_to_string(&file)?.contains("private-canary"));
            assert!(!both.to_string().contains("private-canary"));
            toggle("Existing", false)?;
            let only_imported = fs::read_to_string(&file)?;
            assert!(only_imported.contains("private-canary"));
            assert!(!only_imported.contains("test"));
            toggle("Imported", false)?;
            assert!(!fs::read_to_string(&file)?.contains("private-canary"));
            toggle("Existing", true)?;
            assert_eq!(fs::read_to_string(file)?, original);
        }
    }
    Ok(())
}

#[test]
fn scope_readers_distinguish_assigned_servers_and_linked_skills() -> Result<()> {
    let f = Fixture::new()?;
    let dir = f.lib.home.join(".kiro/skills");
    fs::create_dir_all(&dir)?;
    symlink(f.source.join("review"), dir.join("review"))?;
    let active = f.apply("Work", true)?;
    let project = f.project.to_str().unwrap();
    let rows = active["inventory"]["items"].as_array().unwrap();
    let skill = &rows.iter().find(|i| i["name"] == "review").unwrap()["locations"];
    assert_eq!(skill["Home"], json!(["Kiro"]));
    assert_eq!(skill["Source"], json!(["Local folder"]));
    assert!(
        skill[project]
            .as_array()
            .unwrap()
            .contains(&json!("Claude Code"))
    );
    assert!(!skill[project].as_array().unwrap().contains(&json!("Kiro")));
    let server = &rows.iter().find(|i| i["name"] == "docs").unwrap()["locations"];
    assert_eq!(
        server[project],
        json!(["Claude Code", "Copilot CLI", "Grok"])
    );
    assert_eq!(server["Source"], json!(["Local folder"]));
    let inactive = f.apply("Work", false)?;
    assert!(
        inactive["inventory"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["locations"].get(project).is_none())
    );
    Ok(())
}

#[test]
fn reuse_discovered_codex_collection_in_two_harnesses() -> Result<()> {
    for (h, path) in [
        ("Codex", ".codex/config.toml"),
        ("Claude Code", ".mcp.json"),
        ("OpenCode", "opencode.json"),
    ] {
        let f = Fixture::new()?;
        let source = f.lib.home.join(".codex/config.toml");
        let skill = f.lib.home.join(".agents/skills/review");
        fs::create_dir_all(source.parent().unwrap())?;
        fs::create_dir_all(&skill)?;
        fs::write(skill.join("SKILL.md"), "Review")?;
        let bytes = "[mcp_servers.notes]\ncommand='sample'\nargs=['--stdio']\n";
        fs::write(&source, bytes)?;
        f.change_catalog(|c| {
            c.groups.insert("Tools".into());
            for id in [
                format!("mcp:{}#notes", source.display()),
                skill.display().to_string(),
            ] {
                c.labels
                    .entry(id)
                    .or_default()
                    .groups
                    .insert("Tools".into());
            }
        })?;
        let action = |enable, review| Request::Switch {
            target: Target {
                group: "Tools".into(),
                project: Some(f.project.clone()),
                harness: h.into(),
            },
            minutes: None,
            adopt: false,
            exclude: Default::default(),
            enable,
            review,
        };
        for enable in [true, false] {
            let plan = f.lib.execute(action(enable, None))?;
            assert_eq!(plan["blocked"], json!([]));
            f.lib.execute(action(
                enable,
                Some(plan["review"].as_str().unwrap().into()),
            ))?;
            assert_eq!(f.project.join(path).exists(), enable);
            if enable {
                assert!(fs::read_to_string(f.project.join(path))?.contains("--stdio"));
            }
            assert_eq!(fs::read_to_string(&source)?, bytes);
        }
    }
    Ok(())
}

#[test]
fn conversion_never_silently_drops_credentials_or_native_options() -> Result<()> {
    let f = Fixture::new()?;
    let file = f.lib.home.join(".config/opencode/opencode.json");
    fs::create_dir_all(file.parent().unwrap())?;
    for (body, ok) in [
        (json!({"type":"local","command":["docs","--stdio"]}), true),
        (
            json!({"type":"remote","url":"https://example.org/mcp"}),
            true,
        ),
        (
            json!({"type":"local","command":["docs"],"environment":{"KEY":"protected"}}),
            false,
        ),
        (
            json!({"command":"docs","args":["--token","protected"]}),
            false,
        ),
        (json!({"command":"docs","enabled":false}), false),
        (json!({"command":"docs","timeout":500}), false),
    ] {
        fs::write(&file, json!({"mcp":{"tools":body}}).to_string())?;
        let response = f.lib.execute(Request::Export {
            ids: BTreeSet::from([format!("mcp:{}#tools", file.display())]),
        });
        assert_eq!(response.is_ok(), ok);
        assert!(!format!("{response:?}").contains("protected"));
    }
    Ok(())
}

#[test]
fn project_mcp_shows_shared_visibility_but_uninstalled_sources_do_not() -> Result<()> {
    let f = Fixture::new()?;
    let plan = f.switch("Work", true, None)?;
    assert!(
        plan["changes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s.as_str().unwrap().contains("Copilot CLI"))
    );
    fs::write(
        f.project.join(".mcp.json"),
        r#"{"mcpServers":{"project":{"command":"example"}}}"#,
    )?;
    let scan = f.lib.execute(Request::Scan)?;
    let items = scan["inventory"]["items"].as_array().unwrap();
    let readers = |name: &str| {
        items
            .iter()
            .find(|i| i["kind"] == "MCP" && i["name"] == name)
            .unwrap()["readers"]
            .clone()
    };
    assert_eq!(
        readers("project"),
        json!(["Claude Code", "Copilot CLI", "Grok"])
    );
    assert_eq!(readers("docs"), json!(["Local folder"]));
    Ok(())
}

#[test]
fn credential_flags_in_source_folders_are_blocked_before_sharing() -> Result<()> {
    let f = Fixture::new()?;
    fs::write(
        f.source.join(".mcp.json"),
        r#"{"mcpServers":{"docs":{"command":"example","args":["--token","private"]}}}"#,
    )?;
    assert!(
        f.lib
            .execute(Request::Pack {
                group: "Work".into()
            })
            .is_err()
    );
    Ok(())
}
