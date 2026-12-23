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
