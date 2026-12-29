use super::*;
#[test]
fn retirement_leaves_edited_files_alone() -> Result<()> {
    let f = Fixture::new()?;
    f.apply("Work", true)?;
    fs::write(f.project.join(".mcp.json"), "{}")?;
    let snap = f.apply("Work", false)?;
    assert_eq!(snap["assignments"], json!([]));
    assert!(!f.project.join(".claude/skills/review").exists());
    assert_eq!(fs::read_to_string(f.project.join(".mcp.json"))?, "{}");
    Ok(())
}

#[test]
fn never_write_through_redirected_parents() -> Result<()> {
    let f = Fixture::new()?;
    symlink(&f.lib.home, f.project.join(".claude"))?;
    let plan = f.switch("Shared", true, None)?;
    assert!(
        f.switch(
            "Shared",
            true,
            Some(plan["review"].as_str().unwrap().into())
        )
        .is_err()
    );
    assert!(!f.lib.home.join("skills").exists());
    Ok(())
}

#[test]
fn adoption_and_undo_keep_original_skill_bytes() -> Result<()> {
    let f = Fixture::new()?;
    let original = f.project.join(".claude/skills/test");
    fs::create_dir_all(&original)?;
    fs::write(original.join("SKILL.md"), "original text")?;
    let mut snap = f.lib.execute(Request::Scan)?;
    let mut catalog: Catalog = serde_json::from_value(snap["catalog"].take())?;
    catalog.groups.insert("Existing".into());
    catalog
        .labels
        .entry(original.display().to_string())
        .or_default()
        .groups
        .insert("Existing".into());
    f.lib.execute(Request::Save {
        catalog,
        version: 1,
    })?;
    let action = |review| Request::Switch {
        minutes: None,
        target: Target {
            group: "Existing".into(),
            harness: "Claude Code".into(),
            project: Some(f.project.clone()),
        },
        enable: true,
        adopt: true,
        existing: Default::default(),
        exclude: Default::default(),
        review,
    };
    let plan = f.lib.execute(action(None))?;
    let result = f
        .lib
        .execute(action(Some(plan["review"].as_str().unwrap().into())))?;
    assert!(original.is_symlink());
    assert_eq!(
        fs::read_to_string(original.join("SKILL.md"))?,
        "original text"
    );
    let disabled = f.apply("Existing", false)?;
    assert!(!original.exists());
    let restore = |s: &Value| {
        f.lib.execute(Request::Restore {
            id: s["history"]["restore"]["id"].as_str().unwrap().into(),
        })
    };
    restore(&disabled)?;
    assert!(original.is_symlink());
    restore(&result)?;
    assert!(!original.is_symlink());
    assert_eq!(
        fs::read_to_string(original.join("SKILL.md"))?,
        "original text"
    );
    Ok(())
}

#[test]
fn restore_stops_before_undoing_anything_when_one_item_drifted() -> Result<()> {
    let f = Fixture::new()?;
    let snap = f.apply("Work", true)?;
    fs::write(f.project.join(".mcp.json"), "manual edits")?;
    assert!(
        f.lib
            .execute(Request::Restore {
                id: snap["history"]["restore"]["id"].as_str().unwrap().into()
            })
            .is_err()
    );
    assert!(f.project.join(".claude/skills/review").is_symlink());
    assert_eq!(
        fs::read_to_string(f.project.join(".mcp.json"))?,
        "manual edits"
    );
    Ok(())
}

#[test]
fn interrupted_restore_can_resume_with_some_paths_already_restored() -> Result<()> {
    let f = Fixture::new()?;
    let result = f.apply("Work", true)?;
    let file = f.lib.root.join("library-v1.json");
    let mut disk: Value = serde_json::from_slice(&fs::read(&file)?)?;
    let journal = &mut disk["journal"];
    let previous = journal["past"].as_array_mut().unwrap().pop().unwrap();
    let op = &previous["steps"][0];
    fs::rename(op["live"].as_str().unwrap(), op["slot"].as_str().unwrap())?;
    journal["pending"] = previous;
    fs::write(&file, serde_json::to_vec(&disk)?)?;
    assert!(f.switch("Shared", true, None).is_err());
    let restored = f.lib.execute(Request::Restore {
        id: result["history"]["restore"]["id"].as_str().unwrap().into(),
    })?;
    assert_eq!(restored["history"]["pending"], false);
    assert!(!f.project.join(".mcp.json").exists());
    assert!(!f.project.join(".claude/skills/review").exists());
    Ok(())
}

#[test]
fn only_catalog_files_can_be_edited_and_unreviewed_changes_are_rejected() -> Result<()> {
    let f = Fixture::new()?;
    let file = f.project.join("AGENTS.md");
    fs::write(&file, "before")?;
    let id = format!("native:{}", file.display());
    let view = f.lib.execute(Request::Inspect {
        id: id.clone(),
        private: false,
        entry: false,
    })?;
    let action = |review| Request::Edit {
        id: id.clone(),
        expected: view["revision"].as_str().unwrap().into(),
        text: "after".into(),
        review,
        entry: false,
    };
    assert!(
        f.lib
            .execute(Request::Inspect {
                id: "native:/unregistered".into(),
                private: false,
                entry: false,
            })
            .is_err()
    );
    let plan = f.lib.execute(action(None))?;
    fs::write(&file, "manual")?;
    assert!(
        f.lib
            .execute(action(Some(plan["review"].as_str().unwrap().into())))
            .is_err()
    );
    assert_eq!(fs::read_to_string(&file)?, "manual");
    Ok(())
}

#[test]
fn existing_relative_link_needs_consent_and_can_be_restored() -> Result<()> {
    let f = Fixture::new()?;
    let dir = f.project.join(".claude/skills");
    fs::create_dir_all(&dir)?;
    let link = dir.join("review");
    let relative = Path::new("../../../collection/review");
    symlink(relative, &link)?;
    assert!(
        !f.switch("Shared", true, None)?["blocked"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let adopt = |review| Request::Switch {
        target: Target {
            group: "Shared".into(),
            harness: "Claude Code".into(),
            project: Some(f.project.clone()),
        },
        enable: true,
        adopt: true,
        existing: Default::default(),
        minutes: None,
        exclude: Default::default(),
        review,
    };
    let plan = f.lib.execute(adopt(None))?;
    f.lib
        .execute(adopt(Some(plan["review"].as_str().unwrap().into())))?;
    assert_eq!(fs::read_link(&link)?, relative);
    let snap = f.apply("Shared", false)?;
    assert!(!link.is_symlink());
    assert!(f.source.join("review/SKILL.md").exists());
    f.lib.execute(Request::Restore {
        id: snap["history"]["restore"]["id"].as_str().unwrap().into(),
    })?;
    assert_eq!(fs::read_link(&link)?, relative);
    Ok(())
}

#[test]
fn delete_resources_is_atomic_and_restores_labels_and_bytes() -> Result<()> {
    let f = Fixture::new()?;
    let skill = f.source.join("review");
    fs::write(skill.join("asset"), [0, 1, 255])?;
    let file = f.source.join(".mcp.json");
    let original = r#"{ "mcpServers": { "docs": {"command":"a"}, "extra":{"command":"b"}, "keep":{"command":"c"} } }"#;
    fs::write(&file, original)?;
    let before = f.lib.execute(Request::Scan)?;
    let ids = before["inventory"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["name"] != "keep")
        .map(|i| i["id"].as_str().unwrap().to_owned())
        .collect::<BTreeSet<_>>();
    assert_eq!(ids.len(), 3);
    let delete = |review| Request::DeleteResources {
        version: before["version"].as_u64().unwrap(),
        ids: ids.clone(),
        review,
    };
    let review = f.lib.execute(delete(None))?["review"]
        .as_str()
        .unwrap()
        .to_owned();
    fs::write(skill.join("asset"), "changed")?;
    assert!(f.lib.execute(delete(Some(review.clone()))).is_err());
    assert_eq!(fs::read_to_string(&file)?, original);
    fs::write(skill.join("asset"), [0, 1, 255])?;
    let after = f.lib.execute(delete(Some(review.clone())))?;
    assert!(!skill.exists());
    assert_eq!(
        crate::inventory::parse_config(&file)?,
        json!({"mcpServers":{"keep":{"command":"c"}}})
    );
    assert_eq!(after["catalog"]["labels"], json!({}));
    fs::write(&file, "{}")?;
    assert!(
        f.lib
            .execute(Request::Restore { id: review.clone() })
            .is_err()
    );
    assert!(!skill.exists());
    Ok(())
}

#[test]
fn delete_skill_undo_includes_collection_membership() -> Result<()> {
    let f = Fixture::new()?;
    let skill = f.source.join("review");
    fs::write(skill.join("asset"), [0, 1, 255])?;
    // Someone else's link would lead nowhere, so it goes too.
    let link = f.lib.home.join(".config/opencode/skills/review");
    fs::create_dir_all(link.parent().unwrap())?;
    std::os::unix::fs::symlink(&skill, &link)?;
    let before = f.lib.execute(Request::Scan)?;
    let delete = |review| Request::DeleteResources {
        version: before["version"].as_u64().unwrap(),
        ids: BTreeSet::from([skill.display().to_string()]),
        review,
    };
    let plan = f.lib.execute(delete(None))?;
    let line = format!("Remove link · {}", link.display());
    assert!(plan["changes"].as_array().unwrap().contains(&json!(line)));
    let id = plan["review"].as_str().unwrap().to_owned();
    f.lib.execute(delete(Some(id.clone())))?;
    assert!(!link.is_symlink() && !skill.exists());
    let restored = f.lib.execute(Request::Restore { id })?;
    assert_eq!(restored["catalog"], before["catalog"]);
    assert_eq!(fs::read(skill.join("asset"))?, [0, 1, 255]);
    assert_eq!(fs::read_link(&link)?, skill);
    fs::remove_file(&link)?;
    f.apply("Work", true)?;
    let snap = f.lib.execute(Request::Scan)?;
    assert!(
        f.lib
            .execute(Request::DeleteResources {
                version: snap["version"].as_u64().unwrap(),
                ids: BTreeSet::from([skill.display().to_string()]),
                review: None
            })
            .is_err()
    );
    Ok(())
}

#[test]
fn delete_hook_and_server_keep_other_entries_and_restore_exact_config() -> Result<()> {
    let f = Fixture::new()?;
    for (rel, original) in [
        (
            ".gemini/settings.json",
            r#"{
        // keep this comment
        "theme":"dark","mcpServers":{"remove":{"command":"tool"},"other":{"command":"keep"}},
        "hooks":{"BeforeTool":[{"matcher":"*","hooks":[{"command":"remove-hook"},{"command":"keep-hook"}]}]}
        }"#,
        ),
        (
            ".codex/config.toml",
            r#"# keep this comment
theme="dark"
[mcp_servers.remove]
command="tool"
[mcp_servers.other]
command="keep"
[[hooks.PreToolUse]]
matcher="*"
[[hooks.PreToolUse.hooks]]
command="remove-hook"
[[hooks.PreToolUse.hooks]]
command="keep-hook"
"#,
        ),
    ] {
        let file = f.lib.home.join(rel);
        fs::create_dir_all(file.parent().unwrap())?;
        fs::write(&file, original)?;
        let snap = f.lib.execute(Request::Scan)?;
        let ids = snap["inventory"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|i| {
                i["path"] == json!(file) && (i["name"] == "remove" || i["name"] == "remove-hook")
            })
            .map(|i| i["id"].as_str().unwrap().to_owned())
            .collect::<BTreeSet<_>>();
        assert_eq!(ids.len(), 2);
        let delete = |review| Request::DeleteResources {
            version: snap["version"].as_u64().unwrap(),
            ids: ids.clone(),
            review,
        };
        let id = f.lib.execute(delete(None))?["review"]
            .as_str()
            .unwrap()
            .to_owned();
        f.lib.execute(delete(Some(id.clone())))?;
        let text = fs::read_to_string(&file)?;
        assert!(
            !text.contains("remove")
                && text.contains("keep-hook")
                && text.contains("keep this comment")
                && text.contains("other")
                && text.contains("dark"),
            "{text}"
        );
        f.lib.execute(Request::Restore { id })?;
        assert_eq!(fs::read_to_string(file)?, original);
    }
    Ok(())
}

#[test]
fn deployments_and_undo_follow_a_renamed_collection() -> Result<()> {
    let f = Fixture::new()?;
    f.apply("Shared", true)?;
    let snap = f.apply("Work", true)?;
    let rename = |snap: &Value, from: &str, to: &str| {
        f.lib.execute(Request::Rename {
            version: snap["version"].as_u64().unwrap(),
            from: from.into(),
            to: to.into(),
        })
    };
    assert!(rename(&snap, "Work", "Shared").is_err());
    assert!(rename(&snap, "Work", "Work/Inner").is_err());
    let snap = rename(&snap, "Work", "Team/Daily")?;
    let groups = |snap: &Value| {
        let all = snap["assignments"].as_array().unwrap().iter();
        all.map(|a| a["target"]["group"].as_str().unwrap().to_owned())
            .collect::<BTreeSet<_>>()
    };
    assert_eq!(
        groups(&snap),
        BTreeSet::from(["Shared".into(), "Team/Daily".into()])
    );
    let removed = f.apply("Team/Daily", false)?;
    assert!(!f.project.join(".mcp.json").exists());
    let snap = rename(&removed, "Team", "Crew")?;
    let snap = f.lib.execute(Request::Restore {
        id: snap["history"]["restore"]["id"].as_str().unwrap().into(),
    })?;
    assert!(f.project.join(".mcp.json").exists());
    assert_eq!(
        groups(&snap),
        BTreeSet::from(["Shared".into(), "Crew/Daily".into()])
    );
    assert!(!snap["catalog"]["groups"].to_string().contains("Team"));
    f.apply("Crew/Daily", false)?;
    Ok(())
}

#[test]
fn a_deleted_project_can_give_up_its_deployments() -> Result<()> {
    let f = Fixture::new()?;
    f.apply("Work", true)?;
    f.apply("Shared", true)?;
    fs::remove_dir_all(&f.project)?;
    let scan = f.lib.execute(Request::Scan)?;
    assert_eq!(scan["missingProjects"], json!([f.project]));
    let notices = &scan["inventory"]["warnings"];
    assert_eq!(notices.as_array().unwrap().len(), 1, "{notices}");
    let update = f.refresh("Work", None, None).unwrap_err().to_string();
    assert!(update.contains("no longer there"), "{update}");

    f.apply("Work", false)?;
    let scan = f.apply("Shared", false)?;
    assert_eq!(scan["assignments"], json!([]));
    assert!(!f.project.exists());
    f.change_catalog(|c| c.projects.clear())
}
