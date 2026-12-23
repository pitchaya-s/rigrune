use super::*;
#[test]
fn refresh_reconciles_nested_members_once_and_restores_as_one_change() -> Result<()> {
    use std::os::unix::fs::MetadataExt;
    let f = Fixture::new()?;
    f.apply("Shared", true)?;
    f.apply("Work", true)?;
    let link = f.project.join(".claude/skills/review");
    let inode = fs::symlink_metadata(&link)?.ino();
    let other = f.source.join("qa");
    fs::create_dir(&other)?;
    fs::write(other.join("SKILL.md"), "Check the result")?;
    f.change_catalog(|c| {
        for label in c.labels.values_mut() {
            label.groups.remove("Work/Review");
        }
        c.labels
            .entry(other.display().to_string())
            .or_default()
            .groups
            .insert("Work/Review".into());
    })?;
    let plan = f.refresh("Work", None, None)?;
    assert_eq!(plan["blocked"], json!([]));
    let installed = f.project.join(".claude/skills/qa");
    let server = f.project.join(".mcp.json");
    assert!(server.exists() && !installed.exists());
    let updated = f.refresh("Work", None, Some(plan["review"].as_str().unwrap().into()))?;
    assert!(installed.is_symlink() && !server.exists());
    assert_eq!(fs::symlink_metadata(&link)?.ino(), inode);
    let undo = &updated["history"]["restore"];
    assert_eq!(undo["paths"].as_array().unwrap().len(), 2);
    f.lib.execute(Request::Restore {
        id: undo["id"].as_str().unwrap().into(),
    })?;
    assert!(!installed.is_symlink() && server.exists());
    assert_eq!(fs::symlink_metadata(&link)?.ino(), inode);
    Ok(())
}

#[test]
fn refresh_preserves_deadline_exclusions_and_unchanged_links() -> Result<()> {
    use std::os::unix::fs::MetadataExt;
    let f = Fixture::new()?;
    let server = format!("mcp:{}/.mcp.json#docs", f.source.display());
    let timed = |review| Request::Switch {
        target: Target {
            group: "Work".into(),
            harness: "Claude Code".into(),
            project: Some(f.project.clone()),
        },
        enable: true,
        minutes: Some(60),
        adopt: false,
        existing: Default::default(),
        exclude: BTreeSet::from([server.clone()]),
        review,
    };
    let plan = f.lib.execute(timed(None))?;
    let initial = f
        .lib
        .execute(timed(Some(plan["review"].as_str().unwrap().into())))?;
    let link = f.project.join(".claude/skills/review");
    let inode = fs::symlink_metadata(&link)?.ino();
    let path = f.source.join("new");
    fs::create_dir(&path)?;
    fs::write(path.join("SKILL.md"), "New")?;
    f.change_catalog(|c| {
        c.labels
            .entry(path.display().to_string())
            .or_default()
            .groups
            .insert("Work".into());
    })?;
    let plan = f.refresh("Work", None, None)?;
    let updated = f.refresh("Work", None, Some(plan["review"].as_str().unwrap().into()))?;
    assert_eq!(
        updated["assignments"][0]["expires"],
        initial["assignments"][0]["expires"]
    );
    assert_eq!(updated["assignments"][0]["excluded"], json!([server]));
    assert_eq!(fs::symlink_metadata(&link)?.ino(), inode);
    assert!(!f.project.join(".mcp.json").exists());
    assert!(f.project.join(".claude/skills/new").exists());
    let plan = f.refresh("Work", Some(BTreeSet::new()), None)?;
    f.refresh(
        "Work",
        Some(BTreeSet::new()),
        Some(plan["review"].as_str().unwrap().into()),
    )?;
    assert!(f.project.join(".mcp.json").exists());
    Ok(())
}

#[test]
fn refresh_rejects_stale_membership_and_restores_a_removed_server() -> Result<()> {
    let f = Fixture::new()?;
    f.apply("Work", true)?;
    let excluded = BTreeSet::from([f.source.join("review").display().to_string()]);
    let plan = f.refresh("Work", Some(excluded.clone()), None)?;
    f.change_catalog(|c| {
        c.groups.insert("Other".into());
    })?;
    assert!(
        f.refresh(
            "Work",
            Some(excluded.clone()),
            Some(plan["review"].as_str().unwrap().into())
        )
        .is_err()
    );
    fs::write(f.project.join(".mcp.json"), "{}")?;
    let plan = f.refresh("Work", Some(excluded.clone()), None)?;
    assert_eq!(plan["blocked"], json!([]), "{plan}");
    assert!(f.project.join(".claude/skills/review").is_symlink());
    let review = plan["review"].as_str().unwrap().into();
    f.refresh("Work", Some(excluded), Some(review))?;
    assert!(fs::read_to_string(f.project.join(".mcp.json"))?.contains("docs"));
    assert!(!f.project.join(".claude/skills/review").exists());
    Ok(())
}

#[test]
fn legacy_assignments_default_to_their_known_claims() -> Result<()> {
    let f = Fixture::new()?;
    let mut snap = f.apply("Work", true)?;
    let catalog: Catalog = serde_json::from_value(snap["catalog"].take())?;
    let old: Assignment = serde_json::from_value(json!({
        "target":snap["assignments"][0]["target"],
        "claims":{"destination":[f.source.join("review")]}
    }))?;
    assert_eq!(
        old.exclusions(&catalog),
        BTreeSet::from([format!("mcp:{}/.mcp.json#docs", f.source.display())])
    );
    Ok(())
}
