use super::*;
#[test]
fn edits_block_retirement() -> Result<()> {
    let f = Fixture::new()?;
    f.apply("Work", true)?;
    fs::write(f.project.join(".mcp.json"), "{}")?;
    let plan = f.switch("Work", false, None)?;
    assert!(!plan["blocked"].as_array().unwrap().is_empty());
    assert!(
        f.switch("Work", false, Some(plan["review"].as_str().unwrap().into()))
            .is_err()
    );
    assert!(f.project.join(".claude/skills/review").exists());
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
