use super::*;
use std::os::unix::fs::PermissionsExt;

#[test]
fn copies_refresh_and_restore_without_overwriting_local_changes() -> Result<()> {
    let f = Fixture::new()?;
    f.change_catalog(|c| c.copy_deployments = true)?;
    let src = f.source.join("review");
    let dest = f.project.join(".claude/skills/review");
    fs::create_dir_all(src.join("tools/empty"))?;
    fs::write(src.join("tools/run"), [0, 255, 42])?;
    fs::set_permissions(src.join("tools/run"), fs::Permissions::from_mode(0o755))?;
    let scan = f.apply("Shared", true)?;
    assert!(!dest.is_symlink());
    assert!(dest.join("tools/empty").is_dir());
    assert_eq!(fs::read(dest.join("tools/run"))?, [0, 255, 42]);
    assert_eq!(
        fs::metadata(dest.join("tools/run"))?.permissions().mode() & 0o777,
        0o755
    );
    assert_eq!(scan["assignments"][0]["updates"], json!(null));
    assert_eq!(
        scan["inventory"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["name"] == "review")
            .count(),
        1
    );
    let original = fs::read(src.join("SKILL.md"))?;
    fs::write(src.join("SKILL.md"), "second")?;
    assert_eq!(fs::read(dest.join("SKILL.md"))?, original);
    f.change_catalog(|c| c.copy_deployments = false)?;
    let scan = f.lib.execute(Request::Scan)?;
    assert_eq!(scan["assignments"][0]["updates"], json!([src]));
    let stale = f.refresh("Shared", None, None)?;
    fs::write(src.join("SKILL.md"), "third")?;
    assert!(
        f.refresh(
            "Shared",
            None,
            Some(stale["review"].as_str().unwrap().into())
        )
        .is_err()
    );
    let plan = f.refresh("Shared", None, None)?;
    let id = plan["review"].as_str().unwrap().to_owned();
    f.refresh("Shared", None, Some(id.clone()))?;
    assert!(!dest.is_symlink());
    assert_eq!(fs::read_to_string(dest.join("SKILL.md"))?, "third");
    f.lib.execute(Request::Restore { id })?;
    assert_eq!(fs::read(dest.join("SKILL.md"))?, original);
    fs::write(dest.join("tools/run"), "edited")?;
    assert_ne!(f.refresh("Shared", None, None)?["blocked"], json!([]));
    fs::write(dest.join("tools/run"), [0, 255, 42])?;
    f.apply("Shared", false)?;
    assert!(!dest.exists());
    assert_eq!(fs::read_to_string(src.join("SKILL.md"))?, "third");
    Ok(())
}

#[test]
fn copies_native_documents_but_keeps_the_mcp_writer() -> Result<()> {
    let f = Fixture::new()?;
    let source = f.lib.home.join(".claude/CLAUDE.md");
    fs::create_dir_all(source.parent().unwrap())?;
    fs::write(&source, "instructions")?;
    f.change_catalog(|c| {
        c.copy_deployments = true;
        c.labels
            .entry(format!("native:{}", source.display()))
            .or_default()
            .groups
            .insert("Work".into());
    })?;
    f.apply("Work", true)?;
    let dest = f.project.join("CLAUDE.md");
    assert!(!dest.is_symlink());
    assert_eq!(fs::read_to_string(&dest)?, "instructions");
    assert!(fs::read_to_string(f.project.join(".mcp.json"))?.contains("docs"));
    f.apply("Work", false)?;
    assert!(!dest.exists());
    assert!(source.is_file());
    Ok(())
}

#[test]
fn projects_can_take_copies_while_links_inside_them_stay_relative() -> Result<()> {
    let f = Fixture::new()?;
    let local = f.project.join(".kiro/skills/local");
    fs::create_dir_all(&local)?;
    fs::write(local.join("SKILL.md"), "---\ndescription: Local\n---")?;
    f.change_catalog(|c| {
        c.copy_into_projects = true;
        let labels = c.labels.entry(local.display().to_string()).or_default();
        labels.groups.insert("Shared".into());
    })?;
    f.apply("Shared", true)?;
    let skills = f.project.join(".claude/skills");
    assert!(!skills.join("review").is_symlink());
    assert_eq!(
        fs::read_link(skills.join("local"))?,
        Path::new("../../.kiro/skills/local")
    );

    // Moving the original away would break the link that leads to it.
    let adopt = f.lib.execute(Request::Switch {
        minutes: None,
        adopt: true,
        existing: Default::default(),
        exclude: Default::default(),
        target: Target {
            group: "Shared".into(),
            project: Some(f.project.clone()),
            harness: "Kiro".into(),
        },
        enable: true,
        review: None,
    });
    let refused = match adopt {
        Ok(plan) => plan["blocked"].to_string(),
        Err(error) => error.to_string(),
    };
    assert!(refused.contains("links"), "{refused}");
    f.apply("Shared", false)?;
    assert!(!skills.join("local").exists() && local.join("SKILL.md").is_file());
    Ok(())
}
