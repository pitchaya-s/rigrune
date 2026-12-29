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
fn one_collection_takes_over_what_another_gives_up() -> Result<()> {
    let f = Fixture::new()?;
    let swap = |off: &str, on: &str, version: u64, review: Option<&str>| {
        let row = |group: &str, harness: &str, action: &str| json!({"target":{"group":group,"harness":harness,"project":f.project},"action":action});
        let rows = json!([
            row(on, "Codex", "enable"),
            row(off, "Codex", "disable"),
            row(off, "Claude Code", "disable"),
            row(on, "Claude Code", "enable"),
        ]);
        f.lib.execute(serde_json::from_value(
            json!({"action":"batch","version":version,"rows":rows,"review":review}),
        )?)
    };
    for copies in [false, true] {
        let edit = |c: &mut Catalog| {
            c.copy_deployments = copies;
            c.copy_into_projects = copies;
        };
        f.change_catalog(edit)?;
        let version = || Ok::<_, anyhow::Error>(f.lib.execute(Request::Scan)?["version"].as_u64());
        let hosts = ["Shared:Codex", "Shared:Claude Code"];
        let plan = batch(&f, &hosts, "enable", version()?.unwrap(), None)?;
        let first = batch(
            &f,
            &hosts,
            "enable",
            version()?.unwrap(),
            plan["review"].as_str(),
        )?;
        let skills = [".codex/skills/review", ".claude/skills/review"].map(|p| f.project.join(p));
        let servers = f.project.join(".mcp.json");
        assert!(
            skills
                .iter()
                .all(|p| p.is_symlink() != copies && p.exists())
        );

        let mut at = first["version"].as_u64().unwrap();
        let mut last = String::new();
        for (off, on, has) in [
            ("Shared", "Work/Review", true),
            ("Work/Review", "Shared", false),
            ("Shared", "Work/Review", true),
        ] {
            let plan = swap(off, on, at, None)?;
            assert_eq!(plan["blocked"], json!([]));
            last = plan["review"].as_str().unwrap().into();
            let snap = swap(off, on, at, Some(&last))?;
            at = snap["version"].as_u64().unwrap();
            assert!(
                skills
                    .iter()
                    .all(|p| p.is_symlink() != copies && p.exists())
            );
            let text = fs::read_to_string(&servers).unwrap_or_default();
            assert_eq!(text.contains("docs"), has, "{text}");
            let deployed = snap["assignments"].as_array().unwrap();
            assert!(deployed.iter().all(|a| a.get("changed").is_none()));
        }
        f.lib.execute(Request::Restore { id: last })?;
        assert!(skills.iter().all(|p| p.exists()));
        let plan = batch(&f, &hosts, "disable", version()?.unwrap(), None)?;
        batch(
            &f,
            &hosts,
            "disable",
            version()?.unwrap(),
            plan["review"].as_str(),
        )?;
        assert!(skills.iter().all(|p| !p.exists()));
    }
    Ok(())
}

#[test]
fn collections_with_the_same_skills_change_in_one_review() -> Result<()> {
    let f = Fixture::new()?;
    let second = f.source.with_file_name("second");
    for (root, name) in [(&f.source, "extra"), (&second, "review"), (&second, "lint")] {
        let folder = root.join(name);
        fs::create_dir_all(&folder)?;
        let text = format!("---\ndescription: {name} from elsewhere\n---");
        fs::write(folder.join("SKILL.md"), text)?;
    }
    let id = |root: &Path, name: &str| root.join(name).to_str().unwrap().to_owned();
    f.change_catalog(|c| {
        c.sources.insert(second.clone());
        c.groups.insert("Other".into());
        for (group, item) in [
            ("Shared", id(&f.source, "extra")),
            ("Other", id(&second, "review")),
            ("Other", id(&second, "lint")),
        ] {
            c.labels
                .entry(item)
                .or_default()
                .groups
                .insert(group.into());
        }
    })?;
    let link = |name: &str| fs::read_link(f.project.join(".claude/skills").join(name)).ok();
    let apply = |rows: &[(&str, &str, &[String])]| -> Result<Value> {
        let rows = rows
            .iter()
            .map(|(group, action, exclude)| {
                json!({"target":{"group":group,"harness":"Claude Code","project":f.project},"action":action,"exclude":exclude})
            })
            .collect::<Vec<_>>();
        let version = f.lib.execute(Request::Scan)?["version"].clone();
        let send = |review: Value| {
            f.lib.execute(serde_json::from_value(
                json!({"action":"batch","version":version,"rows":rows,"review":review}),
            )?)
        };
        let plan = send(Value::Null)?;
        assert_eq!(plan["blocked"], json!([]));
        send(plan["review"].clone())?;
        Ok(plan["changes"].clone())
    };
    let review = [id(&f.source, "review")];
    let extra = [id(&f.source, "extra")];
    apply(&[("Shared", "enable", &[])])?;
    // One stays as it is while another collection wants the same skill.
    apply(&[
        ("Work/Review", "enable", &[]),
        ("Shared", "refresh", &extra),
    ])?;
    assert!(link("review").is_some() && link("extra").is_none());
    // Both give it up, one of them entirely.
    let changes = apply(&[("Shared", "refresh", &[]), ("Work/Review", "disable", &[])])?;
    assert!(link("review").is_some(), "{changes}");
    apply(&[
        ("Work/Review", "enable", &[]),
        ("Shared", "refresh", &review),
    ])?;
    assert!(link("review").is_some());
    apply(&[("Shared", "refresh", &[])])?;
    let changes = apply(&[
        ("Shared", "refresh", &review),
        ("Work/Review", "disable", &[]),
    ])?;
    assert!(
        link("review").is_none() && link("extra").is_some(),
        "{changes}"
    );
    apply(&[("Shared", "disable", &[])])?;
    // Another skill with the same name stays out.
    let changes = apply(&[("Other", "enable", &[]), ("Shared", "enable", &[])])?;
    assert!(
        changes.to_string().contains("Left out · review"),
        "{changes}"
    );
    assert!(
        ["review", "extra", "lint"]
            .iter()
            .all(|name| link(name).is_some())
    );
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
