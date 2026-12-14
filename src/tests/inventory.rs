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
