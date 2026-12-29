use super::*;
use std::os::unix::fs::PermissionsExt;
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
                existing: Default::default(),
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
            "OpenCode",
            "opencode.json",
            r#"{"mcp":{"timeout":{"catalog":10000},"servers":{"omega":{"type":"local","command":["other"]},"alpha":{"type":"local","command":["local"]}}}}"#,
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
                existing: Default::default(),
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
        // It still shows what was turned off, and nothing else in the file.
        let entry = f.lib.execute(Request::Inspect {
            id: id.clone(),
            private: false,
            entry: true,
        })?;
        assert_eq!(
            (&entry["off"], &entry["editable"]),
            (&json!(true), &json!(false))
        );
        let text = entry["text"].as_str().unwrap();
        assert!(text.contains("alpha") && !text.contains("omega"), "{text}");
        change("One", true, false)?;
        assert_eq!(fs::read_to_string(&file)?, body);
        // Deleting an entry takes it out of the backup too. Undo returns it.
        change("One", false, false)?;
        let delete = |name: &str| -> Result<String> {
            let version = f.lib.execute(Request::Scan)?["version"].as_u64().unwrap();
            let request = |review| Request::DeleteResources {
                version,
                ids: [format!("mcp:{}#{name}", file.display())].into(),
                review,
            };
            let review = f.lib.execute(request(None))?["review"].clone();
            let review = review.as_str().unwrap().to_owned();
            f.lib.execute(request(Some(review.clone())))?;
            Ok(review)
        };
        let off = fs::read_to_string(&file)?;
        let deleted = delete("alpha")?;
        assert_eq!(fs::read_to_string(&file)?, off);
        let gone = f.lib.execute(Request::Scan)?["inventory"]["items"].to_string();
        assert!(!gone.contains(&id), "{gone}");
        f.lib.execute(Request::Restore { id: deleted })?;
        delete("omega")?;
        assert!(!fs::read_to_string(&file)?.contains("omega"));
        change("One", true, false)?;
        let text = fs::read_to_string(&file)?;
        assert!(text.contains("alpha") && !text.contains("omega"), "{text}");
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
                    existing: Default::default(),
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
        json!(["Claude Code", "GitHub Copilot", "Grok"])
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
            existing: Default::default(),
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
        (json!({"command":"docs","disabledTools":["delete"]}), false),
        (json!({"command":"docs","timeout":500}), true),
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
            .any(|s| s.as_str().unwrap().contains("GitHub Copilot"))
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
        json!(["Claude Code", "GitHub Copilot", "Grok"])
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

use crate::mcp::shared::Mode;

impl Fixture {
    fn mode(&self, id: &str, mode: Mode, review: Option<String>) -> Result<Value> {
        self.lib.execute(Request::McpMode {
            id: id.into(),
            mode,
            idle: 30,
            review,
        })
    }
    fn set_mode(&self, id: &str, mode: Mode) -> Result<String> {
        let plan = self.mode(id, mode, None)?;
        assert_eq!(plan["blocked"], json!([]));
        let token = plan["review"].as_str().unwrap().to_owned();
        self.mode(id, mode, Some(token.clone()))?;
        Ok(token)
    }
}

#[test]
fn shared_mode_is_reviewed_and_reversible_across_native_and_imported_files() -> Result<()> {
    for (h, path, body) in [
        (
            "Codex",
            ".codex/config.toml",
            "# original\n[mcp_servers.test]\ncommand='example'\n",
        ),
        (
            "OpenCode",
            "opencode.jsonc",
            r#"{/*original*/"mcp":{"test":{"type":"local","command":["example"]}}}"#,
        ),
        (
            "Claude Code",
            ".mcp.json",
            r#"{"mcpServers":{"test":{"command":"example"}},"unrelated":1}"#,
        ),
    ] {
        let f = Fixture::new()?;
        let file = f.project.join(path);
        fs::create_dir_all(file.parent().unwrap())?;
        fs::write(&file, body)?;
        let id = format!("mcp:{}#test", file.display());
        f.change_catalog(|c| {
            c.groups.insert("Servers".into());
            c.labels
                .entry(id.clone())
                .or_default()
                .groups
                .insert("Servers".into());
        })?;
        let change = |h: &str, enable, review| {
            f.lib.execute(Request::Switch {
                target: Target {
                    group: "Servers".into(),
                    harness: h.into(),
                    project: Some(f.project.clone()),
                },
                minutes: None,
                enable,
                adopt: true,
                existing: Default::default(),
                exclude: Default::default(),
                review,
            })
        };
        let apply = |h, enable| -> Result<()> {
            let plan = change(h, enable, None)?;
            assert_eq!(plan["blocked"], json!([]));
            change(h, enable, Some(plan["review"].as_str().unwrap().into()))?;
            Ok(())
        };
        apply(h, true)?;
        apply("Cursor", true)?;
        let copy = f.project.join(".cursor/mcp.json");
        let before = fs::read_to_string(&copy)?;
        assert_eq!(fs::read_to_string(&file)?, body);
        let token = f.set_mode(&id, Mode::Project)?;
        for path in [&file, &copy] {
            assert!(fs::read_to_string(path)?.contains("connect"));
        }
        let list = f.lib.execute(Request::McpList)?;
        assert!(
            list.as_array()
                .unwrap()
                .iter()
                .any(|r| r["id"] == id && r["mode"] == "project" && r["program"] == "example")
        );
        f.lib.execute(Request::Restore { id: token })?;
        assert_eq!(fs::read_to_string(&file)?, body);
        assert_eq!(fs::read_to_string(&copy)?, before);
        assert!(
            !f.lib
                .execute(Request::McpList)?
                .to_string()
                .contains("\"mode\":\"project\"")
        );
        f.set_mode(&id, Mode::Global)?;
        apply(h, false)?;
        assert!(!fs::read_to_string(&file)?.contains("connect"));
        // Its config is the shared one, not the file it isn't in any more.
        let inspect = || {
            f.lib.execute(Request::Inspect {
                id: id.clone(),
                private: false,
                entry: true,
            })
        };
        let shown = inspect()?;
        let config: Value = serde_json::from_str(shown["text"].as_str().unwrap())?;
        assert_eq!(config, json!({"command":"example"}));
        assert_eq!(
            f.lib.execute(Request::Scan)?["inventory"]["shared"][&id],
            id
        );
        let edit = |review| Request::Edit {
            id: id.clone(),
            expected: shown["revision"].as_str().unwrap().into(),
            text: r#"{"command":"example","args":["new"]}"#.into(),
            review,
            entry: false,
        };
        let plan = f.lib.execute(edit(None))?;
        let review = plan["review"].as_str().unwrap().into();
        f.lib.execute(edit(Some(review)))?;
        assert!(inspect()?["text"].as_str().unwrap().contains("new"));
        assert!(fs::read_to_string(&copy)?.contains("connect"));
        f.lib.execute(Request::Restore {
            id: plan["review"].as_str().unwrap().into(),
        })?;
        apply(h, true)?;
        assert!(fs::read_to_string(&file)?.contains("connect"));
        f.set_mode(&id, Mode::Dedicated)?;
        assert_eq!(fs::read_to_string(&file)?, body);
        assert_eq!(fs::read_to_string(&copy)?, before);
    }
    Ok(())
}

#[test]
fn sharing_keeps_secrets_private_and_pins_the_reviewed_command() -> Result<()> {
    let f = Fixture::new()?;
    let source = f.source.join(".mcp.json");
    let id = format!("mcp:{}#docs", source.display());
    let write = |definition: Value| {
        fs::write(
            &source,
            json!({"mcpServers":{"docs":definition}}).to_string(),
        )
    };
    let plan = f.mode(&id, Mode::Global, None)?;
    assert!(!plan.to_string().contains("private-canary"));
    write(json!({"command":"different"}))?;
    assert!(
        f.mode(
            &id,
            Mode::Global,
            Some(plan["review"].as_str().unwrap().into())
        )
        .is_err()
    );
    // Remote servers already run once. RigRune can't share itself.
    for definition in [
        json!({"url":"https://example.org"}),
        json!({"command":"/usr/bin/rigrune"}),
    ] {
        write(definition)?;
        assert!(f.mode(&id, Mode::Global, None).is_err());
    }
    // Paths, secrets and harness settings are fine. Values stay private.
    write(
        json!({"command":"/opt/approved","args":["--api-key","canary"],
        "env":{"TOKEN":"canary"},"timeout":5}),
    )?;
    let plan = f.mode(&id, Mode::Global, None)?;
    assert_eq!(plan["blocked"], json!([]));
    assert!(!plan.to_string().contains("canary"), "{plan}");
    f.set_mode(&id, Mode::Global)?;
    f.apply("Work", true)?;
    assert!(
        !f.lib
            .execute(Request::McpList)?
            .to_string()
            .contains("canary")
    );
    let state = fs::read_to_string(f.lib.root.join("library-v1.json"))?;
    assert!(!state.contains("canary"));
    let config = f.lib.execute(Request::McpConfig { id: id.clone() })?;
    let file = std::path::PathBuf::from(config["path"].as_str().unwrap());
    assert!(fs::read_to_string(&file)?.contains("canary"));
    assert_eq!(fs::metadata(&file)?.permissions().mode() & 0o777, 0o600);
    // A source edit after review never reaches the shared server.
    write(json!({"command":"unapproved"}))?;
    assert_eq!(f.refresh("Work", None, None)?["blocked"], json!([]));
    let rows = f.lib.execute(Request::McpList)?;
    assert_eq!(rows[0]["changed"], true);
    assert_eq!(rows[0]["program"], "/opt/approved");
    f.set_mode(&id, Mode::Dedicated)?;
    let deployed = crate::inventory::parse_config(&f.project.join(".mcp.json"))?;
    assert_eq!(deployed["mcpServers"]["docs"]["command"], "/opt/approved");
    Ok(())
}

#[test]
fn offline_source_can_be_separated_after_consolidation_and_undo() -> Result<()> {
    let f = Fixture::new()?;
    let source = f.source.join(".mcp.json");
    let original = fs::read_to_string(&source)?;
    let primary = format!("mcp:{}#docs", source.display());
    let native = f.project.join("opencode.jsonc");
    let native_text =
        r#"{/*keep*/"mcp":{"lookup":{"type":"local","command":["example","private-canary"]}}}"#;
    fs::write(&native, native_text)?;
    f.apply("Work", true)?;
    let deployed = f.project.join(".mcp.json");
    let before = fs::read_to_string(&deployed)?;
    let consolidate = |review| {
        f.lib.execute(Request::McpConsolidate {
            unlink: Default::default(),
            id: primary.clone(),
            others: [format!("mcp:{}#lookup", native.display())].into(),
            mode: Mode::Project,
            idle: 300,
            review,
        })
    };
    for undo in [true, false] {
        let plan = consolidate(None)?;
        assert_eq!(plan["blocked"], json!([]));
        assert!(!plan.to_string().contains("private-canary"));
        let token = plan["review"].as_str().unwrap().to_owned();
        consolidate(Some(token.clone()))?;
        assert_eq!(fs::read_to_string(&source)?, original);
        for path in [&native, &deployed] {
            assert!(fs::read_to_string(path)?.contains("connect"));
        }
        if undo {
            f.lib.execute(Request::Restore { id: token })?;
        } else {
            fs::remove_file(&source)?;
            let rows = f.lib.execute(Request::McpList)?;
            assert_eq!(rows[0]["id"], primary);
            assert_eq!(rows[0]["scope"], "Missing");
            f.set_mode(&primary, Mode::Dedicated)?;
            assert!(!source.exists());
        }
        assert_eq!(fs::read_to_string(&native)?, native_text);
        assert_eq!(fs::read_to_string(&deployed)?, before);
    }
    Ok(())
}

#[test]
fn matching_entries_share_one_editable_config_and_keep_harness_settings() -> Result<()> {
    let f = Fixture::new()?;
    let home = &f.lib.home;
    let opencode = home.join(".config/opencode/opencode.json");
    let codex = home.join(".codex/config.toml");
    fs::create_dir_all(opencode.parent().unwrap())?;
    fs::create_dir_all(codex.parent().unwrap())?;
    let oc_text = r#"{"mcp":{"ntu":{"type":"local","command":["/opt/ntu","mcp"],"enabled":true,"timeout":240000,"environment":{"A":"alpha-canary"}}}}"#;
    let cx_text = "# mine\n[mcp_servers.ntu]\ncommand = \"/opt/ntu\"\nargs = [\"mcp\"]\nstartup_timeout_sec = 30\n\n[mcp_servers.ntu.env]\nA = \"other-canary\"\nB = \"beta-canary\"\n";
    fs::write(&opencode, oc_text)?;
    fs::write(&codex, cx_text)?;
    let id = format!("mcp:{}#ntu", opencode.display());
    let other = format!("mcp:{}#ntu", codex.display());
    let rows = f.lib.execute(Request::McpList)?;
    let row = rows
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == id)
        .unwrap();
    assert_eq!(row["matches"], json!([other]), "{row}");
    assert!(!rows.to_string().contains("canary"));
    let consolidate = |review| {
        f.lib.execute(Request::McpConsolidate {
            unlink: Default::default(),
            id: id.clone(),
            others: [other.clone()].into(),
            mode: Mode::Global,
            idle: 300,
            review,
        })
    };
    let plan = consolidate(None)?;
    assert_eq!(plan["blocked"], json!([]), "{plan}");
    let text = plan.to_string();
    assert!(!text.contains("canary"), "{text}");
    assert!(
        text.contains("Add `B`") && text.contains("`A` differs"),
        "{text}"
    );
    consolidate(Some(plan["review"].as_str().unwrap().into()))?;

    // Each harness keeps its own settings next to the shared connection.
    let oc = crate::inventory::parse_config(&opencode)?;
    let entry = &oc["mcp"]["ntu"];
    assert_eq!(entry["command"][1], "mcp");
    assert_eq!(entry["command"][2], "connect");
    assert_eq!(entry["timeout"], 240000);
    assert_eq!(entry["enabled"], true);
    assert!(entry.get("environment").is_none());
    let cx = crate::inventory::parse_config(&codex)?;
    assert_eq!(cx["mcp_servers"]["ntu"]["startup_timeout_sec"], 30);
    assert!(cx["mcp_servers"]["ntu"].get("env").is_none());

    // One config holds the chosen entry's values plus what only others set.
    let doc = f.lib.execute(Request::McpConfig { id: id.clone() })?;
    let config: Value = serde_json::from_str(doc["text"].as_str().unwrap())?;
    assert_eq!(
        config,
        json!({"command":"/opt/ntu","args":["mcp"],"env":{"A":"alpha-canary","B":"beta-canary"}})
    );
    let edit = |text: String, review| {
        f.lib.execute(Request::McpEditConfig {
            id: id.clone(),
            expected: doc["revision"].as_str().unwrap().into(),
            text,
            review,
        })
    };
    assert!(edit(r#"{"command":"x","timeout":1}"#.into(), None).is_err());
    let before = fs::read_to_string(&opencode)?;
    let edited = doc["text"]
        .as_str()
        .unwrap()
        .replace("beta-canary", "gamma-canary");
    let plan = edit(edited.clone(), None)?;
    assert!(!plan.to_string().contains("canary"));
    edit(edited, Some(plan["review"].as_str().unwrap().into()))?;
    let after = f.lib.execute(Request::McpConfig { id: id.clone() })?;
    assert!(after["text"].as_str().unwrap().contains("gamma-canary"));
    // A new config gets a new connection key, so running workers retire.
    assert_ne!(fs::read_to_string(&opencode)?, before);
    let state = fs::read_to_string(f.lib.root.join("library-v1.json"))?;
    assert!(!state.contains("canary"));
    let stored: Vec<_> = fs::read_dir(f.lib.root.join("mcp/servers"))?.collect();
    // History can still restore the previous config.
    assert_eq!(stored.len(), 2);

    f.set_mode(&id, Mode::Dedicated)?;
    assert_eq!(fs::read_to_string(&opencode)?, oc_text);
    assert_eq!(fs::read_to_string(&codex)?, cx_text);
    Ok(())
}

#[test]
fn sharing_connects_entries_of_every_harness_without_a_deployment() -> Result<()> {
    let f = Fixture::new()?;
    let (home, project) = (&f.lib.home, &f.project);
    let json = |table: &str, server: Value| json!({"keep":1,(table):{"my docs":server}});
    let plain = json!({"command":"example","args":["mcp"],"timeout":5});
    let local = json!({"type":"local","command":["example","mcp"]});
    let toml = "# mine\n[mcp_servers.\"my docs\"]\ncommand = \"example\"\nargs = [\"mcp\"]\n";
    let files = [
        (
            home.join(".claude.json"),
            json("mcpServers", plain.clone()).to_string(),
        ),
        (home.join(".codex/config.toml"), toml.to_owned()),
        (home.join(".grok/config.toml"), toml.to_owned()),
        (
            home.join(".cursor/mcp.json"),
            json("mcpServers", plain.clone()).to_string(),
        ),
        (
            home.join(".gemini/settings.json"),
            json("mcpServers", plain.clone()).to_string(),
        ),
        (
            home.join(".gemini/config/mcp_config.json"),
            json("mcpServers", plain.clone()).to_string(),
        ),
        (
            home.join(".kiro/settings/mcp.json"),
            json("mcpServers", plain.clone()).to_string(),
        ),
        (
            home.join(".copilot/mcp-config.json"),
            json("mcpServers", plain.clone()).to_string(),
        ),
        (
            home.join(".config/opencode/opencode.json"),
            json("mcp", local.clone()).to_string(),
        ),
        (
            home.join(".config/kilo/kilo.jsonc"),
            json("mcp", local).to_string(),
        ),
        (
            project.join(".vscode/mcp.json"),
            json("servers", plain).to_string(),
        ),
    ];
    for (file, text) in &files {
        fs::create_dir_all(file.parent().unwrap())?;
        fs::write(file, text)?;
    }
    let id = |file: &std::path::Path| format!("mcp:{}#my docs", file.display());
    let row = |id: &str| -> Result<Value> {
        let rows = f.lib.execute(Request::McpList)?;
        let mut rows = rows.as_array().unwrap().iter();
        Ok(rows.find(|r| r["id"] == *id).unwrap().clone())
    };
    let connected = |file: &std::path::Path| -> Result<bool> {
        Ok(fs::read_to_string(file)?.contains("connect"))
    };
    for (file, text) in &files {
        let id = id(file);
        assert_eq!(
            row(&id)?["matches"].as_array().unwrap().len(),
            files.len() - 1
        );
        f.set_mode(&id, Mode::Project)?;
        assert!(connected(file)?, "{}", file.display());
        assert_eq!(row(&id)?["apart"], json!([]));
        f.set_mode(&id, Mode::Dedicated)?;
        assert_eq!(fs::read_to_string(file)?, *text);
    }

    // Claude Code rewrites its file all the time.
    let (claude, codex) = (&files[0].0, &files[1].0);
    f.set_mode(&id(claude), Mode::Global)?;
    let mut doc = crate::inventory::parse_config(claude)?;
    doc["startups"] = json!(2);
    fs::write(claude, doc.to_string())?;

    // An entry that older versions shared still starts its own server.
    f.set_mode(&id(codex), Mode::Project)?;
    let library = f.lib.root.join("library-v1.json");
    let mut state: Value = serde_json::from_str(&fs::read_to_string(&library)?)?;
    let shared = &mut state["sharing"][id(codex)];
    shared.as_object_mut().unwrap().remove("members");
    state["owned"]
        .as_object_mut()
        .unwrap()
        .remove(codex.to_str().unwrap());
    fs::write(&library, state.to_string())?;
    fs::write(codex, toml)?;
    assert_eq!(row(&id(codex))?["apart"], json!([id(codex)]));
    f.set_mode(&id(codex), Mode::Project)?;
    assert!(connected(codex)?);

    // Two shared servers become one, with everything connected to them.
    let request = |review| Request::McpConsolidate {
        id: id(codex),
        others: [id(claude), id(&files[3].0)].into(),
        unlink: Default::default(),
        mode: Mode::Global,
        idle: 60,
        review,
    };
    let plan = f.lib.execute(request(None))?;
    assert_eq!(plan["blocked"], json!([]), "{plan}");
    f.lib
        .execute(request(Some(plan["review"].as_str().unwrap().into())))?;
    assert_eq!(row(&id(codex))?["members"].as_object().unwrap().len(), 3);
    let key = |file: &std::path::Path| -> Result<Value> {
        let doc = crate::inventory::parse_config(file)?;
        let table = doc.get("mcpServers").unwrap_or(&doc["mcp_servers"]);
        Ok(table["my docs"]["args"][2].clone())
    };
    assert_eq!(key(claude)?, key(codex)?);
    assert_eq!(key(claude)?, key(&files[3].0)?);
    f.set_mode(&id(codex), Mode::Dedicated)?;
    let doc = crate::inventory::parse_config(claude)?;
    assert_eq!(doc["mcpServers"]["my docs"]["command"], "example");
    assert_eq!(doc["startups"], 2);
    for (file, text) in &files[1..] {
        assert_eq!(fs::read_to_string(file)?, *text);
    }
    Ok(())
}

#[test]
fn library_servers_share_with_the_same_server_in_a_harness_and_deploy_beside_it() -> Result<()> {
    let f = Fixture::new()?;
    let source = format!("mcp:{}#docs", f.source.join(".mcp.json").display());
    let file = f.project.join(".mcp.json");
    let text = json!({"mcpServers":{"docs":{"command":"example","args":["private-canary"]}}});
    fs::write(&file, text.to_string())?;
    let entry = format!("mcp:{}#docs", file.display());
    let connected = || Ok::<_, anyhow::Error>(fs::read_to_string(&file)?.contains("connect"));

    // Alone, the library's copy has nothing to connect. Deploying it later
    // replaces the same server.
    let token = f.set_mode(&source, Mode::Global)?;
    assert!(!connected()?);
    let plan = f.switch("Work", true, None)?;
    assert_eq!(plan["blocked"], json!([]), "{plan}");
    assert!(plan["changes"].to_string().contains("Replace · docs"));
    f.lib.execute(Request::Restore { id: token })?;

    let share = |review| {
        f.lib.execute(Request::McpConsolidate {
            id: source.clone(),
            others: [entry.clone()].into(),
            unlink: Default::default(),
            mode: Mode::Global,
            idle: 60,
            review,
        })
    };
    let plan = share(None)?;
    assert!(
        plan["changes"].to_string().contains("don't commit it"),
        "{plan}"
    );
    share(Some(plan["review"].as_str().unwrap().into()))?;
    assert!(connected()?);
    let shared = fs::read_to_string(&file)?;
    let plan = f.switch("Work", true, None)?;
    assert_eq!(plan["blocked"], json!([]), "{plan}");
    assert!(
        plan["changes"]
            .to_string()
            .contains("uses the shared server")
    );
    f.apply("Work", true)?;
    assert_eq!(fs::read_to_string(&file)?, shared);
    f.apply("Work", false)?;
    assert_eq!(fs::read_to_string(&file)?, shared);
    f.set_mode(&source, Mode::Dedicated)?;
    assert_eq!(fs::read_to_string(&file)?, text.to_string());
    Ok(())
}

#[test]
fn unlink_one_mcp_entry_preserves_siblings_and_primary_deployments() -> Result<()> {
    let f = Fixture::new()?;
    f.apply("Work", true)?;
    let primary = format!("mcp:{}#docs", f.source.join(".mcp.json").display());
    let file = f.lib.home.join(".cursor/mcp.json");
    fs::create_dir_all(file.parent().unwrap())?;
    let original = json!({"command":"example","args":["private-canary"]});
    let text = json!({"mcpServers":{"first":original,"second":original}}).to_string();
    fs::write(&file, &text)?;
    let first = format!("mcp:{}#first", file.display());
    let second = format!("mcp:{}#second", file.display());
    let change = |others, unlink, review| {
        f.lib.execute(Request::McpConsolidate {
            id: primary.clone(),
            others,
            unlink,
            mode: Mode::Project,
            idle: 120,
            review,
        })
    };
    let add = || [first.clone(), second.clone()].into();
    let plan = change(add(), Default::default(), None)?;
    assert_eq!(plan["blocked"], json!([]), "{plan}");
    change(
        add(),
        Default::default(),
        Some(plan["review"].as_str().unwrap().into()),
    )?;
    let deployed = f.project.join(".mcp.json");
    let wrapped = fs::read_to_string(&deployed)?;
    let remove = |id: &String, review| change(Default::default(), [id.clone()].into(), review);
    assert!(remove(&primary, None).is_err());
    let plan = remove(&first, None)?;
    assert!(!plan.to_string().contains("private-canary"));
    let token = plan["review"].as_str().unwrap().to_string();
    assert!(remove(&second, Some(token.clone())).is_err());
    remove(&first, Some(token.clone()))?;
    let current = crate::inventory::parse_config(&file)?;
    assert_eq!(current["mcpServers"]["first"], original);
    assert!(
        current["mcpServers"]["second"]
            .to_string()
            .contains("connect")
    );
    assert!(remove(&first, None).is_err());
    assert_eq!(fs::read_to_string(&deployed)?, wrapped);
    f.lib.execute(Request::Restore { id: token })?;
    for id in [&first, &second] {
        let plan = remove(id, None)?;
        remove(id, Some(plan["review"].as_str().unwrap().into()))?;
    }
    assert_eq!(fs::read_to_string(&file)?, text);
    assert_eq!(fs::read_to_string(&deployed)?, wrapped);
    let rows = f.lib.execute(Request::McpList)?;
    let row = rows
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == primary)
        .unwrap();
    assert_eq!(row["mode"], "project");
    assert_eq!(row["idle"], 120);
    assert_eq!(row["members"], json!({}));
    Ok(())
}

#[test]
fn claude_home_owns_only_deployed_servers_across_profile_changes() -> Result<()> {
    let f = Fixture::new()?;
    let path = f.lib.home.join(".claude.json");
    let initial = r#"{"oauthAccount":{"name":"profile-canary"},"mcpServers":{"local":{"command":"existing"}},"projects":{"demo":{"mcpServers":{"docs":{"command":"private"}}}}}"#;
    fs::write(&path, initial)?;
    let switch = |enable, review| {
        f.lib.execute(Request::Switch {
            target: Target {
                group: "Work".into(),
                harness: "Claude Code".into(),
                project: None,
            },
            enable,
            review,
            minutes: None,
            adopt: false,
            existing: Default::default(),
            exclude: Default::default(),
        })
    };
    let run = |enable| -> Result<Value> {
        let plan = switch(enable, None)?;
        assert_eq!(plan["blocked"], json!([]), "{plan}");
        assert!(!plan.to_string().contains("profile-canary"));
        switch(enable, Some(plan["review"].as_str().unwrap().to_string()))
    };
    let result = run(true)?;
    assert_eq!(
        result["inventory"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["name"] == "local")
            .count(),
        1
    );
    assert!(!fs::read_to_string(f.lib.root.join("library-v1.json"))?.contains("profile-canary"));
    f.lib.execute(Request::Restore {
        id: result["history"]["restore"]["id"].as_str().unwrap().into(),
    })?;
    assert_eq!(fs::read_to_string(&path)?, initial);
    run(true)?;
    let mut doc = crate::inventory::parse_config(&path)?;
    assert_eq!(doc["mcpServers"]["docs"]["command"], "example");
    let stale = switch(false, None)?;
    doc["oauthAccount"]["name"] = json!("new-profile");
    doc["mcpServers"]["later"] = json!({"command":"user-added"});
    let updated = serde_json::to_string_pretty(&doc)?;
    fs::write(&path, &updated)?;
    assert!(switch(false, Some(stale["review"].as_str().unwrap().into())).is_err());
    let snap = f.lib.execute(Request::Scan)?;
    assert!(
        snap["inventory"]["warnings"].as_array().unwrap().is_empty(),
        "{snap}"
    );
    let removed = run(false)?;
    doc["mcpServers"].as_object_mut().unwrap().remove("docs");
    let saved: Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
    assert_eq!(saved, doc);
    f.lib.execute(Request::Restore {
        id: removed["history"]["restore"]["id"].as_str().unwrap().into(),
    })?;
    assert_eq!(fs::read_to_string(&path)?, updated);
    doc["mcpServers"]["docs"] = json!({"command":"user-replacement"});
    fs::write(&path, serde_json::to_string(&doc)?)?;
    run(false)?;
    assert_eq!(crate::inventory::parse_config(&path)?, doc);
    Ok(())
}

#[test]
fn claude_home_conflict_names_the_server_and_leaves_profile_intact() -> Result<()> {
    let f = Fixture::new()?;
    let path = f.lib.home.join(".claude.json");
    let text = r#"{"mcpServers":{"docs":{"command":"other"}}}"#;
    fs::write(&path, text)?;
    let plan = f.lib.execute(Request::Switch {
        target: Target {
            group: "Work".into(),
            harness: "Claude Code".into(),
            project: None,
        },
        enable: true,
        review: None,
        adopt: false,
        existing: Default::default(),
        exclude: Default::default(),
        minutes: None,
    })?;
    assert_eq!(plan["conflicts"][0]["name"], "docs", "{plan}");
    assert_eq!(fs::read_to_string(&path)?, text);
    Ok(())
}

#[test]
fn added_servers_deploy_without_their_values() -> Result<()> {
    let f = Fixture::new()?;
    let text = "TRACKER_TOKEN=s3cret LEVEL=info npx -y @acme/tracker-mcp";
    let found = f.lib.execute(Request::McpRead { text: text.into() })?;
    let add = |servers: &Value, version| {
        f.lib.execute(Request::McpAdd {
            version,
            group: "Work".into(),
            servers: serde_json::from_value(servers.clone()).unwrap(),
            origin: None,
        })
    };
    let snap = add(&found["servers"], 1)?;
    let version = snap["version"].as_u64().unwrap();
    // The same name can't be added twice, and nothing half-added stays.
    assert!(add(&found["servers"], version).is_err());
    let items = snap["inventory"]["items"].as_array().unwrap();
    let id = items.iter().find(|i| i["name"] == "tracker").unwrap()["id"].clone();
    let id = id.as_str().unwrap();
    assert!(id.starts_with("mcp:") && !snap.to_string().contains("s3cret"));

    for (harness, file) in [
        ("Codex", ".codex/config.toml"),
        ("Claude Code", ".mcp.json"),
    ] {
        let target = || Target {
            group: "Work".into(),
            harness: harness.into(),
            project: Some(f.project.clone()),
        };
        let switch = |review| {
            f.lib.execute(Request::Switch {
                minutes: None,
                target: target(),
                enable: true,
                review,
                adopt: false,
                exclude: Default::default(),
                existing: Default::default(),
            })
        };
        let plan = switch(None)?;
        assert_eq!(plan["blocked"], json!([]));
        switch(plan["review"].as_str().map(Into::into))?;
        let written = fs::read_to_string(f.project.join(file))?;
        assert!(
            written.contains("connect") && !written.contains("s3cret"),
            "{written}"
        );
    }
    // Only the private config holds the values.
    let mut holding = vec![];
    let mut folders = vec![f.lib.root.clone()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder)? {
            let path = entry?.path();
            if path.is_dir() {
                folders.push(path);
            } else if String::from_utf8_lossy(&fs::read(&path)?).contains("s3cret") {
                holding.push(path);
            }
        }
    }
    assert_eq!(holding.len(), 1, "{holding:?}");
    assert!(holding[0].starts_with(f.lib.root.join("mcp/servers")));
    assert_eq!(
        fs::metadata(&holding[0])?.permissions().mode() & 0o777,
        0o600
    );
    let dedicated = f.lib.execute(Request::McpMode {
        id: id.into(),
        mode: crate::mcp::shared::Mode::Dedicated,
        idle: 300,
        review: None,
    });
    assert!(
        dedicated
            .unwrap_err()
            .to_string()
            .contains("Only the shared config")
    );

    // Deleting an unused server keeps its config until History lets go of it.
    let snap = add(
        &f.lib.execute(Request::McpRead {
            text: "KEY=other-s3cret npx -y @acme/spare".into(),
        })?["servers"],
        f.lib.execute(Request::Scan)?["version"].as_u64().unwrap(),
    )?;
    let items = snap["inventory"]["items"].as_array().unwrap();
    let spare = items.iter().find(|i| i["name"] == "spare").unwrap()["id"].clone();
    let config = || -> Result<Option<String>> {
        let state: State = serde_json::from_slice(&fs::read(f.lib.root.join("library-v1.json"))?)?;
        Ok(match state.sharing.get(spare.as_str().unwrap()) {
            Some(s) => Some(fs::read_to_string(crate::mcp::shared::config_path(
                &f.lib.root,
                s,
            ))?),
            None => None,
        })
    };
    let delete = |id: &str, review| {
        f.lib.execute(Request::DeleteResources {
            version: snap["version"].as_u64().unwrap(),
            ids: [id.to_owned()].into(),
            review,
        })
    };
    assert!(delete(id, None).is_err(), "deployed");
    let review = delete(spare.as_str().unwrap(), None)?["review"].clone();
    let review = review.as_str().unwrap();
    delete(spare.as_str().unwrap(), Some(review.into()))?;
    assert_eq!(config()?, None);
    f.lib.execute(Request::Restore { id: review.into() })?;
    assert!(config()?.unwrap().contains("other-s3cret"));
    Ok(())
}

/// A server someone added to Claude Code, deployed to `h` and read back.
fn deployed(h: &'static str, server: &Value) -> Result<(Value, Value)> {
    let f = Fixture::new()?;
    fs::write(
        f.source.join(".mcp.json"),
        json!({"mcpServers":{"docs":server}}).to_string(),
    )?;
    let change = |review| {
        f.lib.execute(Request::Switch {
            target: Target {
                group: "Work".into(),
                harness: h.into(),
                project: None,
            },
            enable: true,
            review,
            adopt: false,
            existing: Default::default(),
            minutes: None,
            exclude: Default::default(),
        })
    };
    let plan = change(None)?;
    assert_eq!(plan["blocked"], json!([]), "{h}");
    change(Some(plan["review"].as_str().unwrap().into()))?;
    let file = crate::inventory::harnesses()
        .iter()
        .find_map(|other| (other.name == h).then_some(other.mcp_user?))
        .unwrap();
    let inv = crate::inventory::scan(&f.lib.home, &Catalog::default());
    let item = inv
        .items
        .iter()
        .find(|item| item.name == "docs" && item.path == f.lib.home.join(file));
    let Some(item) = item else {
        return Ok((Value::Null, plan["changes"].clone()));
    };
    let written = item.server.clone().unwrap();
    Ok((written, crate::mcp::canonical(item)?))
}

#[test]
fn servers_read_the_same_variables_in_every_harness() -> Result<()> {
    let local = json!({"command":"docs","args":["--stdio"],"env":{"TOKEN":"${TOKEN}"}});
    let remote = json!({"type":"http","url":"https://example.org/mcp",
        "headers":{"Authorization":"Bearer ${TOKEN}","X-Key":"${KEY}"}});
    for h in crate::inventory::harnesses() {
        if h.mcp_user.is_none() {
            continue;
        }
        let (written, read) = deployed(h.name, &local)?;
        let expected = match h.name {
            "Codex" => json!({"command":"docs","args":["--stdio"],"env_vars":["TOKEN"]}),
            // Its servers get the whole environment.
            "Antigravity" => {
                assert_eq!(written, json!({"command":"docs","args":["--stdio"]}));
                continue;
            }
            "OpenCode" | "Kilo Code" => {
                json!({"type":"local","command":["docs","--stdio"],"environment":{"TOKEN":"{env:TOKEN}"}})
            }
            "Cursor" => {
                json!({"command":"docs","args":["--stdio"],"env":{"TOKEN":"${env:TOKEN}"}})
            }
            "GitHub Copilot" => {
                json!({"type":"local","command":"docs","args":["--stdio"],"env":{"TOKEN":"${TOKEN}"}})
            }
            _ => local.clone(),
        };
        assert_eq!((written, read), (expected, local.clone()), "{}", h.name);
        let (written, read) = deployed(h.name, &remote)?;
        if h.name == "Codex" {
            assert_eq!(
                written,
                json!({"url":"https://example.org/mcp","bearer_token_env_var":"TOKEN",
                    "env_http_headers":{"X-Key":"KEY"}})
            );
        }
        assert_eq!(read, remote, "{}", h.name);
    }
    // Docker passes on a variable it gets itself.
    let docker = json!({"command":"docker","args":["run","-e","TOKEN=${TOKEN}","docs"]});
    let (written, _) = deployed("Codex", &docker)?;
    assert_eq!(
        written,
        json!({"command":"docker","args":["run","-e","TOKEN","docs"],"env_vars":["TOKEN"]})
    );
    // A harness that can't fill in a value never gets the reference as text.
    let default = json!({"command":"docs","args":["--port","${PORT:-3000}"]});
    assert_eq!(deployed("Grok", &default)?.1, default);
    for h in ["Codex", "Cursor", "OpenCode", "Antigravity"] {
        let (written, changes) = deployed(h, &default)?;
        assert!(written.is_null() && changes.to_string().contains("PORT"));
    }
    Ok(())
}

#[test]
fn plugin_servers_need_no_wrapper_and_know_their_folder() -> Result<()> {
    let f = Fixture::new()?;
    let file = f.source.join(".mcp.json");
    fs::write(
        &file,
        "{\n  // ours\n  \"docs\": {\"command\": \"${CLAUDE_PLUGIN_ROOT}/bin/docs\"},\n  \"other\": {\"url\": \"https://example.org/mcp\"}\n}\n",
    )?;
    let id = format!("mcp:{}#docs", file.display());
    let scan = f.lib.execute(Request::Scan)?;
    let servers = scan["inventory"]["items"].as_array().unwrap().iter();
    assert_eq!(servers.filter(|i| i["kind"] == "MCP").count(), 2);
    f.apply("Work", true)?;
    let written: Value = serde_json::from_str(&fs::read_to_string(f.project.join(".mcp.json"))?)?;
    assert_eq!(
        written["mcpServers"]["docs"]["command"],
        json!(f.source.join("bin/docs"))
    );
    f.apply("Work", false)?;
    let entry = f.lib.execute(Request::Inspect {
        id: id.clone(),
        private: false,
        entry: true,
    })?;
    assert!(
        entry["text"]
            .as_str()
            .unwrap()
            .contains("CLAUDE_PLUGIN_ROOT")
    );
    let delete = |review| {
        f.lib.execute(Request::DeleteResources {
            version: f.lib.execute(Request::Scan)?["version"].as_u64().unwrap(),
            ids: BTreeSet::from([id.clone()]),
            review,
        })
    };
    let plan = delete(None)?;
    delete(Some(plan["review"].as_str().unwrap().into()))?;
    let left = fs::read_to_string(&file)?;
    assert!(left.contains("// ours") && left.contains("other") && !left.contains("docs"));
    Ok(())
}

#[test]
fn secrets_and_values_only_one_harness_knows_are_never_copied() -> Result<()> {
    let f = Fixture::new()?;
    let env = |name: &str, value: &str| json!({"command":"docs","env":{(name):value}});
    let header = |value: &str| json!({"type":"http","url":"https://example.org/mcp","headers":{"Authorization":value}});
    let args = |args: Value| json!({"command":"docs","args":args});
    let url = |url: &str| json!({"type":"http","url":url});
    for (server, ok) in [
        (
            json!({"command":"docs","$comment":"Our docs","description":"Docs"}),
            true,
        ),
        // What `claude mcp add` and Copilot CLI write when nothing is set.
        (
            json!({"type":"stdio","command":"docs","args":[],"env":{},"tools":["*"]}),
            true,
        ),
        (env("LOG_LEVEL", "debug"), true),
        (env("API_URL", "https://example.org/api/v4"), true),
        (env("TOKEN", "${GITHUB_TOKEN}"), true),
        (env("TOKEN", "canary"), false),
        (
            env("DATABASE", "postgres://me:canary@example.org/db"),
            false,
        ),
        (env("API_URL", "https://me:canary@example.org"), false),
        (
            env("API_URL", "https://example.org/hooks/Canary8f3aC91b"),
            false,
        ),
        (env("ID", "Canary8f3aC91b"), false),
        (env("TOKEN", "${TOKEN:-canary}"), false),
        (env("TOKEN", "canary${TOKEN}"), false),
        (env("DATA", "${CLAUDE_PLUGIN_DATA:canary}"), false),
        (url("https://example.org/mcp?client=claude-code"), true),
        (
            url("https://example.org/mcp?read_only=true&features=docs%2Cdatabase"),
            true,
        ),
        (url("https://example.org/@team/docs/mcp"), true),
        (url("https://example.org/mcp?apiKey=canary"), false),
        (url("https://example.org/mcp?id=Canary8f3aC91b"), false),
        (url("https://example.org/mcp?Canary8f3aC91b"), false),
        (url("https://me:canary@example.org/mcp"), false),
        (url("https://example.org?@canary.example"), false),
        (url("https://example.org\\@canary.example/mcp"), false),
        (url("https://${CANARY}/mcp"), false),
        (header("Bearer ${TOKEN}"), true),
        (header("Bearer canary"), false),
        (header("Bearer ${TOKEN:-canary}"), false),
        (args(json!(["--token", "${TOKEN}"])), true),
        (
            args(json!(["--header", "Authorization: Bearer ${TOKEN}"])),
            true,
        ),
        (args(json!(["--token", "canary"])), false),
        (args(json!(["--token", "${TOKEN:-canary}"])), false),
        (
            args(json!(["--token", "${TOKEN}", "--secret", "canary"])),
            false,
        ),
        (args(json!(["-e", "TOKEN=canary"])), false),
        (args(json!(["--api-key=canary${KEY}"])), false),
    ] {
        fs::write(
            f.lib.home.join(".claude.json"),
            json!({"mcpServers":{"docs":server}}).to_string(),
        )?;
        let inv = crate::inventory::scan(&f.lib.home, &Catalog::default());
        let item = inv.items.iter().find(|item| item.name == "docs").unwrap();
        let result = crate::mcp::canonical(item);
        assert_eq!(result.is_ok(), ok, "{server}");
        assert!(!format!("{result:?}").to_lowercase().contains("canary"));
    }
    // An address made for one person stays on this computer.
    for (address, personal) in [
        (
            "https://example.org/api/mcp/s/MDk3NjQyMDItZGYyNy00/mcp",
            true,
        ),
        (
            "https://example.org/mcp/3f2b1c9e-0a4d-4c1b-9e55-7d1f0a6b2c33/sse",
            true,
        ),
        (
            "https://example.org/v2/google-workspace-tools-2025/mcp",
            false,
        ),
    ] {
        assert_eq!(crate::mcp::personal(&url(address)), personal, "{address}");
    }
    Ok(())
}
