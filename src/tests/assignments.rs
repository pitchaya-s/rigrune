use super::*;
#[test]
fn private_values_never_reach_catalog_or_preview() -> Result<()> {
    let f = Fixture::new()?;
    for v in [f.lib.execute(Request::Scan)?, f.switch("Work", true, None)?] {
        assert!(!v.to_string().contains("private-canary"));
    }
    assert!(!fs::read_to_string(f.lib.root.join("library-v1.json"))?.contains("private-canary"));
    assert_eq!(fs::read_dir(&f.project)?.count(), 0);
    Ok(())
}

#[test]
fn nested_mixed_assignment_preserves_other_claims() -> Result<()> {
    let f = Fixture::new()?;
    let link = f.project.join(".claude/skills/review");
    let server = f.project.join(".mcp.json");
    f.apply("Work", true)?;
    assert_eq!(fs::read_link(&link)?, f.source.join("review"));
    let expected: Value = serde_json::from_slice(&fs::read(f.source.join(".mcp.json"))?)?;
    let installed: Value = serde_json::from_slice(&fs::read(&server)?)?;
    assert_eq!(installed, expected);
    f.apply("Shared", true)?;
    f.apply("Work", false)?;
    assert!(link.exists());
    assert!(!server.exists());
    let snapshot = f.apply("Shared", false)?;
    assert!(!link.exists());
    assert_eq!(snapshot["assignments"], json!([]));
    assert_eq!(snapshot["inventory"]["warnings"], json!([]));
    assert_eq!(fs::read_dir(link.parent().unwrap())?.count(), 0);
    assert!(f.source.join("review/SKILL.md").exists());
    Ok(())
}

#[test]
fn external_config_collision_stops_entire_plan() -> Result<()> {
    let f = Fixture::new()?;
    fs::write(f.project.join(".mcp.json"), "keep this")?;
    let plan = f.switch("Work", true, None)?;
    assert!(!plan["blocked"].as_array().unwrap().is_empty());
    assert!(
        f.switch("Work", true, Some(plan["review"].as_str().unwrap().into()))
            .is_err()
    );
    assert!(!f.project.join(".claude").exists());
    assert_eq!(
        fs::read_to_string(f.project.join(".mcp.json"))?,
        "keep this"
    );
    Ok(())
}

#[test]
fn stale_reviews_and_stale_catalogs_are_rejected() -> Result<()> {
    let f = Fixture::new()?;
    let plan = f.switch("Work", true, None)?;
    fs::write(f.source.join("review/SKILL.md"), "changed")?;
    assert!(
        f.switch("Work", true, Some(plan["review"].as_str().unwrap().into()))
            .is_err()
    );
    assert!(
        f.lib
            .execute(Request::Save {
                version: 0,
                catalog: Catalog::default()
            })
            .is_err()
    );
    assert_eq!(fs::read_dir(f.project)?.count(), 0);
    Ok(())
}

#[test]
fn expiry_only_releases_the_temporary_claim() -> Result<()> {
    let f = Fixture::new()?;
    let timed = |review| Request::Switch {
        target: Target {
            group: "Shared".into(),
            project: Some(f.project.clone()),
            harness: "Claude Code".into(),
        },
        minutes: Some(60),
        adopt: false,
        existing: Default::default(),
        exclude: Default::default(),
        enable: true,
        review,
    };
    let review = f.lib.execute(timed(None))?;
    f.lib
        .execute(timed(Some(review["review"].as_str().unwrap().into())))?;
    f.apply("Work", true)?;
    let file = f.lib.root.join("library-v1.json");
    let mut state: State = serde_json::from_slice(&fs::read(&file)?)?;
    assert!(state.assignments[0].expires.is_some());
    state.assignments[0].expires = Some(1);
    library::persist(&file, &mut state)?;
    let snap = f.lib.execute(Request::Expire)?;
    assert_eq!(snap["assignments"].as_array().unwrap().len(), 1);
    assert!(f.project.join(".claude/skills/review").is_symlink());
    Ok(())
}

#[test]
fn review_covers_skill_assets_and_script_changes() -> Result<()> {
    let f = Fixture::new()?;
    let script = f.source.join("review/helper");
    fs::write(&script, [0, 255, 2])?;
    let plan = f.switch("Shared", true, None)?;
    assert_eq!(plan["blocked"], json!([]));
    fs::write(&script, [0, 255, 3])?;
    assert!(
        f.switch(
            "Shared",
            true,
            Some(plan["review"].as_str().unwrap().into())
        )
        .is_err()
    );
    assert!(!f.project.join(".claude").exists());
    Ok(())
}
