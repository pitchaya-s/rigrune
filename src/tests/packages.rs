use super::*;
#[test]
fn portable_collections_round_trip_without_host_metadata() -> Result<()> {
    let first = Fixture::new()?;
    let second = Fixture::new()?;
    let current = first.lib.execute(Request::Scan)?;
    let ids = current["inventory"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap().to_string())
        .collect();
    let exported = first.lib.execute(Request::Export { ids })?;
    assert!(
        !exported
            .to_string()
            .contains(first.source.to_str().unwrap())
    );
    for version in 1..=2 {
        let data = second.lib.execute(Request::Import {
            package: serde_json::from_value(exported["package"].clone())?,
            group: "Incoming/Tools".into(),
            version,
        })?;
        assert_eq!(data["catalog"]["groups"][0], "Incoming");
        assert_eq!(data["catalog"]["sources"].as_array().unwrap().len(), 2);
        assert_eq!(data["inventory"]["items"].as_array().unwrap().len(), 4);
        assert!(data["assignments"].as_array().unwrap().is_empty());
    }
    Ok(())
}
#[test]
fn ungrouped_import_stays_in_the_library_across_updates() -> Result<()> {
    let f = Fixture::new()?;
    let before = f.lib.execute(Request::Scan)?;
    let pack = |text: &str| {
        serde_json::from_value(json!({
            "format": 1, "skills": {"standalone": {"SKILL.md": text}}, "servers": {},
            "tags": {"Skill:standalone": ["infra"]}
        }))
        .unwrap()
    };
    let installed = f.lib.execute(Request::Import {
        package: pack("first"),
        version: 1,
        group: String::new(),
    })?;
    let updated = f.lib.execute(Request::Update {
        source: PathBuf::from(installed["imports"][0]["path"].as_str().unwrap()),
        package: pack("second"),
        version: 2,
    })?;
    for snap in [installed, updated] {
        assert_eq!(snap["catalog"]["groups"], before["catalog"]["groups"]);
        assert_eq!(snap["imports"][0]["group"], "");
        let item = snap["inventory"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["name"] == "standalone")
            .unwrap();
        let meta = &snap["catalog"]["labels"][item["id"].as_str().unwrap()];
        assert_eq!(meta["groups"], json!([]));
        assert_eq!(meta["tags"], json!(["infra"]));
    }
    Ok(())
}

#[test]
fn imported_revisions_move_labels_and_preserve_local_edits() -> Result<()> {
    let f = Fixture::new()?;
    let pack = |body: &str| -> package::Package {
        serde_json::from_value(json!({
            "format":1,"skills":{"platform":{"SKILL.md":body}},"servers":{},
            "tags":{"Skill:platform":["infra"]}
        }))
        .unwrap()
    };
    let snap = f.lib.execute(Request::Import {
        package: pack("one"),
        version: 1,
        group: "Platforms".into(),
    })?;
    let first = PathBuf::from(snap["imports"][0]["path"].as_str().unwrap());
    let next = f.lib.execute(Request::Update {
        version: 2,
        source: first.clone(),
        package: pack("two"),
    })?;
    let second = PathBuf::from(next["imports"][0]["path"].as_str().unwrap());
    assert_ne!(first, second);
    assert_eq!(
        next["catalog"]["labels"][second.join("platform").to_str().unwrap()]["tags"],
        json!(["infra"])
    );
    assert_eq!(fs::read_to_string(first.join("platform/SKILL.md"))?, "one");
    fs::write(second.join("platform/SKILL.md"), "customized")?;
    assert!(
        f.lib
            .execute(Request::Update {
                version: 3,
                source: second.clone(),
                package: pack("three")
            })
            .is_err()
    );
    assert_eq!(
        fs::read_to_string(second.join("platform/SKILL.md"))?,
        "customized"
    );
    Ok(())
}

#[test]
fn repeated_import_refuses_unreviewed_files() -> Result<()> {
    let f = Fixture::new()?;
    let import = |version| Request::Import {
        package: serde_json::from_value(json!({
            "format":1,"skills":{"tools":{"SKILL.md":"docs"}},"servers":{}
        }))
        .unwrap(),
        group: "Tools".into(),
        version,
    };
    f.lib.execute(import(1))?;
    let snap = f.lib.execute(import(2))?;
    let path = PathBuf::from(snap["imports"][0]["path"].as_str().unwrap()).join("tools/run.sh");
    fs::write(&path, "added locally")?;
    assert!(f.lib.execute(import(3)).is_err());
    assert_eq!(fs::read_to_string(&path)?, "added locally");

    // Installing it again brings back what was deleted.
    fs::remove_dir_all(path.parent().unwrap())?;
    f.lib.execute(import(3))?;
    let skill = path.with_file_name("SKILL.md");
    assert_eq!(fs::read_to_string(&skill)?, "docs");
    fs::write(&skill, "edited locally")?;
    assert!(f.lib.execute(import(4)).is_err());
    assert_eq!(fs::read_to_string(skill)?, "edited locally");
    Ok(())
}

#[test]
fn a_new_resource_is_deployable_and_never_replaces_another() -> Result<()> {
    let f = Fixture::new()?;
    let create = |version, kind: &str, name: &str, description: &str| Request::Create {
        version,
        kind: kind.into(),
        name: name.into(),
        description: description.into(),
        group: "Mine".into(),
    };
    let quoted = "Use when: writing \"release\" notes,\n or # a changelog";
    let snap = f.lib.execute(create(1, "Skill", "release-notes", quoted))?;
    let item = snap["inventory"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "release-notes")
        .unwrap();
    assert_eq!(
        item["description"],
        "Use when: writing \"release\" notes, or # a changelog"
    );
    assert_eq!(
        snap["catalog"]["labels"][item["id"].as_str().unwrap()]["groups"],
        json!(["Mine"])
    );
    for (kind, name, description) in [
        ("Skill", "release-notes", "Another one"),
        ("Skill", "../escape", "Outside"),
        ("Skill", "Release", "Uppercase"),
        ("Skill", "agents", "A library folder"),
        ("Skill", "silent", ""),
        ("Hook", "format", "Not supported"),
    ] {
        assert!(
            f.lib.execute(create(2, kind, name, description)).is_err(),
            "{kind} {name}"
        );
    }
    f.lib
        .execute(create(2, "Agent", "release-notes", "Writes them"))?;
    f.lib.execute(create(3, "Command", "release-notes", ""))?;
    Ok(())
}

#[test]
fn an_import_updates_while_it_is_deployed() -> Result<()> {
    let f = Fixture::new()?;
    let pack = |text: &str| -> package::Package {
        serde_json::from_value(json!({
            "format": 1,
            "skills": {"platform": {"SKILL.md": text}},
            "agents": {"helper.md": format!("---\nname: helper\ndescription: Helps\n---\n\n{text}\n")},
            "servers": {"kit": {"command": "npx", "args": [text]}},
        }))
        .unwrap()
    };
    let version = |snap: &Value| snap["version"].as_u64().unwrap();
    let row = |group: &str, harness: &str, action| deploy::batch::Selection {
        target: Target {
            group: group.into(),
            harness: harness.into(),
            project: Some(f.project.clone()),
        },
        action,
        adopt: false,
        exclude: None,
        existing: Default::default(),
    };
    let batch = |rows: &dyn Fn() -> Vec<deploy::batch::Selection>| -> Result<(String, Value)> {
        let version = version(&f.lib.execute(Request::Scan)?);
        let plan = f.lib.execute(Request::Batch {
            version,
            rows: rows(),
            projects: vec![],
            review: None,
        })?;
        assert_eq!(plan["blocked"], json!([]));
        let id = plan["review"].as_str().unwrap().to_owned();
        let snap = f.lib.execute(Request::Batch {
            version,
            rows: rows(),
            projects: vec![],
            review: Some(id.clone()),
        })?;
        Ok((id, snap))
    };
    let snap = f.lib.execute(Request::Import {
        package: pack("one"),
        version: 1,
        group: "Platforms".into(),
    })?;
    let first = PathBuf::from(snap["imports"][0]["path"].as_str().unwrap());
    // A second collection puts the same skill in the same place.
    f.change_catalog(|c| {
        c.groups.insert("Also".into());
        let id = first.join("platform").to_str().unwrap().to_owned();
        c.labels.get_mut(&id).unwrap().groups.insert("Also".into());
    })?;
    batch(&|| vec![row("Platforms", "Codex", deploy::Action::Enable)])?;
    batch(&|| vec![row("Also", "Codex", deploy::Action::Enable)])?;
    let link = f.project.join(".codex/skills/platform");
    let agent = f.project.join(".codex/agents/helper.toml");
    let servers = f.project.join(".codex/config.toml");
    let holds = |text: &str| -> Result<bool> {
        Ok(fs::read_to_string(link.join("SKILL.md"))? == text
            && fs::read_to_string(&agent)?.contains(text)
            && fs::read_to_string(&servers)?.contains(text))
    };
    assert!(holds("one")?);

    let differs = |text| -> Result<Vec<String>> {
        let files = package::differences(&first, &pack(text))?;
        Ok(files.into_iter().map(|file| file.path).collect())
    };
    assert_eq!(differs("one")?, [""; 0]);
    assert_eq!(
        differs("two")?,
        [".mcp.json", "agents/helper.md", "platform/SKILL.md"]
    );

    let snap = f.lib.execute(Request::Scan)?;
    let snap = f.lib.execute(Request::Update {
        version: version(&snap),
        source: first.clone(),
        package: pack("two"),
    })?;
    // Nothing deployed changes until its own review, and every place says so.
    assert!(holds("one")?);
    let named = |snap: &Value, name: &str| {
        let items = snap["inventory"]["items"].as_array().unwrap().clone();
        items.iter().filter(|i| i["name"] == name).count()
    };
    assert_eq!(named(&snap, "platform"), 1);
    let updates = |snap: &Value| {
        let count = |a: &Value| a["updates"].as_array().map_or(0, Vec::len);
        let list = snap["assignments"].as_array().unwrap();
        list.iter().map(count).collect::<Vec<_>>()
    };
    assert_eq!(updates(&snap), [3, 1]);

    let (id, snap) = batch(&|| {
        vec![
            row("Platforms", "Codex", deploy::Action::Refresh),
            row("Also", "Codex", deploy::Action::Refresh),
        ]
    })?;
    assert!(holds("two")?);
    assert_eq!(updates(&snap), [0, 0]);

    // Undoing the update brings the first revision back and offers it again.
    let snap = f.lib.execute(Request::Restore { id })?;
    assert!(holds("one")?);
    assert_eq!(updates(&snap), [3, 1]);
    Ok(())
}

#[test]
fn another_version_replaces_a_skill_in_place_and_can_be_undone() -> Result<()> {
    let f = Fixture::new()?;
    let skill = f.source.join("review");
    fs::create_dir(skill.join("notes"))?;
    fs::write(skill.join("notes/old.md"), "old")?;
    fs::write(skill.join("kept.md"), "kept")?;
    let before = fs::read_to_string(skill.join("SKILL.md"))?;
    let pack = json!({"format": 1, "servers": {}, "skills": {"review": {
        "SKILL.md": "---\ndescription: Newer\n---", "kept.md": "kept", "scripts/run.sh": "echo hi",
    }}});
    let replace = |ids: &str, review: Option<&str>| {
        f.lib.execute(Request::Replace {
            version: 1,
            ids: [ids.to_owned()].into(),
            package: serde_json::from_value(pack.clone())?,
            review: review.map(Into::into),
        })
    };
    let id = skill.to_str().unwrap();
    let plan = replace(id, None)?;
    let changed = plan["files"].as_array().unwrap();
    let paths = changed.iter().map(|f| f["path"].as_str().unwrap());
    assert_eq!(
        paths.collect::<Vec<_>>(),
        ["SKILL.md", "notes/old.md", "scripts/run.sh"]
    );
    let review = plan["review"].as_str().unwrap();
    // An edit made after the review stops it before anything is written.
    fs::write(skill.join("SKILL.md"), "edited")?;
    assert!(replace(id, Some(review)).is_err());
    assert!(!skill.join("scripts").exists());
    fs::write(skill.join("SKILL.md"), &before)?;

    replace(id, Some(review))?;
    assert!(fs::read_to_string(skill.join("SKILL.md"))?.contains("Newer"));
    assert_eq!(fs::read_to_string(skill.join("scripts/run.sh"))?, "echo hi");
    assert!(!skill.join("notes/old.md").exists());
    f.lib.execute(Request::Restore { id: review.into() })?;
    assert_eq!(fs::read_to_string(skill.join("SKILL.md"))?, before);
    assert_eq!(fs::read_to_string(skill.join("notes/old.md"))?, "old");
    assert!(!skill.join("scripts/run.sh").exists());

    // A server shares its file with other settings.
    let server = format!("mcp:{}#docs", f.source.join(".mcp.json").display());
    assert!(replace(&server, None).is_err());
    Ok(())
}
