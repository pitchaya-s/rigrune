use super::*;
fn batch(
    f: &Fixture,
    hosts: &[&str],
    action: &str,
    version: u64,
    review: Option<&str>,
) -> Result<Value> {
    // "Group:Harness" picks another collection than Shared.
    let rows = hosts
        .iter()
        .map(|h| {
            let (group, harness) = h.split_once(':').unwrap_or(("Shared", h));
            json!({"target":{"group":group,"harness":harness,"project":f.project},"action":action})
        })
        .collect::<Vec<_>>();
    f.lib.execute(serde_json::from_value(
        json!({"action":"batch","version":version,"rows":rows,"review":review}),
    )?)
}

#[test]
fn shared_paths_across_harnesses_use_one_transaction_and_one_outcome() -> Result<()> {
    let f = Fixture::new()?;
    // Two collections give Codex the same skill folder.
    let hosts = ["Codex", "Work/Review:Codex", "Claude Code"];
    let plan = batch(&f, &hosts, "enable", 1, None)?;
    assert_eq!(plan["blocked"], json!([]));
    let id = plan["review"].as_str().unwrap();
    let snap = batch(&f, &hosts, "enable", 1, Some(id))?;
    let paths = snap["history"]["restore"]["paths"].as_array().unwrap();
    assert_eq!(paths.len(), 3, "{paths:?}");
    assert_eq!(snap["assignments"].as_array().unwrap().len(), 3);
    assert!(batch(&f, &hosts, "enable", 1, Some(id)).is_err());
    let outcome = || f.lib.execute(Request::Outcome { id: id.into() });
    assert_eq!(outcome()?["status"], "Applied");
    let version = snap["version"].as_u64().unwrap();
    let off = batch(&f, &hosts, "disable", version, None)?;
    let off_id = off["review"].as_str().unwrap();
    batch(&f, &hosts, "disable", version, Some(off_id))?;
    let shared = f.project.join(".codex/skills/review");
    assert!(!shared.is_symlink());
    f.lib.execute(Request::Restore { id: off_id.into() })?;
    assert!(shared.is_symlink());
    f.lib.execute(Request::Restore { id: id.into() })?;
    assert_eq!(outcome()?["status"], "Restored");
    Ok(())
}

#[test]
fn a_blocked_batch_never_applies_the_other_rows() -> Result<()> {
    let f = Fixture::new()?;
    let hosts = ["Codex", "Claude Code"];
    fs::create_dir_all(f.project.join(".claude/skills/review"))?;
    let plan = batch(&f, &hosts, "enable", 1, None)?;
    assert_ne!(plan["blocked"], json!([]));
    assert!(batch(&f, &hosts, "enable", 1, plan["review"].as_str()).is_err());
    assert!(!f.project.join(".codex").exists());
    Ok(())
}

#[test]
fn copies_are_shared_until_the_last_assignment_is_disabled() -> Result<()> {
    let f = Fixture::new()?;
    f.change_catalog(|c| c.copy_deployments = true)?;
    let hosts = ["Codex", "Work/Review:Codex"];
    let plan = batch(&f, &hosts, "enable", 2, None)?;
    let snap = batch(&f, &hosts, "enable", 2, plan["review"].as_str())?;
    let version = snap["version"].as_u64().unwrap();
    let path = f.project.join(".codex/skills/review");
    assert!(path.is_dir() && !path.is_symlink());
    let off = batch(&f, &hosts, "disable", version, None)?;
    batch(&f, &hosts, "disable", version, off["review"].as_str())?;
    assert!(!path.exists());
    f.lib.execute(Request::Restore {
        id: off["review"].as_str().unwrap().into(),
    })?;
    assert!(path.is_dir() && !path.is_symlink());
    Ok(())
}

#[test]
fn a_skill_kept_in_the_shared_folder_gets_no_second_copy() -> Result<()> {
    let f = Fixture::new()?;
    let kept = f.lib.home.join(".agents/skills/personal");
    fs::create_dir_all(&kept)?;
    fs::write(kept.join("SKILL.md"), "---\ndescription: Mine\n---")?;
    let snap = f.lib.execute(Request::Scan)?;
    let mut catalog: Catalog = serde_json::from_value(snap["catalog"].clone())?;
    let items = snap["inventory"]["items"].as_array().unwrap();
    let item = items.iter().find(|i| i["name"] == "personal").unwrap();
    let mut labels = Labels::default();
    labels.groups.insert("Mine".into());
    catalog
        .labels
        .insert(item["id"].as_str().unwrap().into(), labels);
    catalog.groups.insert("Mine".into());
    let version = snap["version"].as_u64().unwrap();
    f.lib.execute(Request::Save { version, catalog })?;

    let hosts = ["Mine:Codex", "Mine:Claude Code"];
    let plan = batch(&f, &hosts, "enable", version + 1, None)?;
    batch(&f, &hosts, "enable", version + 1, plan["review"].as_str())?;
    assert!(!f.project.join(".codex/skills/personal").exists());
    // Claude Code doesn't read that folder.
    assert!(f.project.join(".claude/skills/personal").is_symlink());
    Ok(())
}

#[test]
fn a_harness_reading_a_shared_folder_gets_no_second_copy() -> Result<()> {
    let f = Fixture::new()?;
    let changes =
        |plan: &Value| -> Vec<String> { serde_json::from_value(plan["changes"].clone()).unwrap() };
    let has = |plan: &Value, prefix: &str| changes(plan).iter().any(|c| c.starts_with(prefix));
    // OpenCode comes first but is planned after Claude Code, which writes the folder it reads.
    let hosts = ["OpenCode", "Claude Code"];
    let plan = batch(&f, &hosts, "enable", 1, None)?;
    assert_eq!(plan["blocked"], json!([]));
    assert!(
        has(&plan, "Already read · OpenCode reads review from"),
        "{:?}",
        changes(&plan)
    );
    let snap = batch(&f, &hosts, "enable", 1, plan["review"].as_str())?;
    assert!(f.project.join(".claude/skills/review").is_symlink());
    assert!(!f.project.join(".opencode/skills/review").exists());
    let opencode = |snap: &Value| {
        snap["assignments"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["target"]["harness"] == "OpenCode")
            .cloned()
            .unwrap()
    };
    let provided = opencode(&snap)["provided"].clone();
    assert_eq!(
        provided.as_object().unwrap().values().collect::<Vec<_>>(),
        [&json!("Claude Code")]
    );

    // Turning Claude Code off says OpenCode loses the skill, and the scan shows it.
    let version = snap["version"].as_u64().unwrap();
    let off = batch(&f, &["Claude Code"], "disable", version, None)?;
    assert!(has(&off, "Loses skill · OpenCode"), "{:?}", changes(&off));
    let snap = batch(
        &f,
        &["Claude Code"],
        "disable",
        version,
        off["review"].as_str(),
    )?;
    assert!(opencode(&snap).get("provided").is_none());

    // An update gives OpenCode its own copy, and Claude Code coming back flags it.
    let version = snap["version"].as_u64().unwrap();
    let update = batch(&f, &["OpenCode"], "refresh", version, None)?;
    let snap = batch(
        &f,
        &["OpenCode"],
        "refresh",
        version,
        update["review"].as_str(),
    )?;
    assert!(f.project.join(".opencode/skills/review").is_symlink());
    let version = snap["version"].as_u64().unwrap();
    let on = batch(&f, &["Claude Code"], "enable", version, None)?;
    assert!(has(&on, "Duplicate skill · OpenCode"), "{:?}", changes(&on));
    Ok(())
}
