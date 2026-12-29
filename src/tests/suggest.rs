use super::*;

/// The library with a few guides, by collection.
fn guides(f: &Fixture) -> Result<()> {
    for (name, about, group) in [
        ("react-best-practices", "React components", "Frontend/React"),
        ("form-design", "Forms that people finish", "Frontend/React"),
        ("react-motion", "Move things", "Frontend/React/Animation"),
        ("react-native-expert", "React Native apps", "Mobile"),
        ("lightning", "React in Salesforce", "Salesforce/React"),
        ("vitest", "Tests with Vitest", "Vitest and Jest"),
        ("jest", "Tests with Jest", "Vitest and Jest"),
        ("vue", "Vue components", "Frontend/Vue"),
    ] {
        let folder = f.source.join(name);
        fs::create_dir(&folder)?;
        let text = format!("---\nname: {name}\ndescription: {about}\n---\n");
        fs::write(folder.join("SKILL.md"), text)?;
        f.change_catalog(|catalog| {
            catalog.add_group(group);
            let id = folder.display().to_string();
            let labels = catalog.labels.entry(id).or_default();
            labels.groups.insert(group.into());
        })?;
    }
    Ok(())
}

fn suggest(f: &Fixture, folder: &Path) -> Result<Value> {
    let folders = Some(vec![folder.to_owned()]);
    let mut found = f.lib.execute(Request::Suggest { folders })?;
    Ok(found["projects"][0].take())
}

#[test]
fn a_project_gets_the_collections_for_what_it_uses() -> Result<()> {
    let f = Fixture::new()?;
    guides(&f)?;
    // Not one of the projects yet.
    let shop = f.project.with_file_name("shop");
    fs::create_dir(&shop)?;
    let uses = json!({ "dependencies": { "react": "1", "vite": "1", "vitest": "1" } });
    fs::write(shop.join("package.json"), uses.to_string())?;

    let found = suggest(&f, &shop)?;
    let id = |name: &str| f.source.join(name).display().to_string();
    let fits = found["collections"].as_array().unwrap().iter();
    let fits = fits.map(|fit| (fit["group"].as_str().unwrap(), &fit["only"], &fit["of"]));
    // All of React with what is in it, and one half of the other.
    assert_eq!(
        fits.collect::<Vec<_>>(),
        [
            ("Frontend/React", &Value::Null, &json!(3)),
            ("Vitest and Jest", &json!([id("vitest")]), &json!(2)),
        ]
    );
    assert_eq!(found["known"], false);
    let missing = found["missing"].as_array().unwrap();
    assert!(missing.iter().any(|one| one["name"] == "Vite"));
    assert!(!missing.iter().any(|one| one["name"] == "React"));

    // Deploying there adds the project.
    let change = |review: Value| -> Result<Value> {
        let version = f.lib.execute(Request::Scan)?["version"].take();
        let target = |group: &str| json!({"group": group, "harness": "Codex", "project": shop});
        f.lib.execute(serde_json::from_value(json!({
            "action": "batch",
            "version": version,
            "rows": [
                { "target": target("Frontend/React"), "action": "enable" },
                {
                    "target": target("Vitest and Jest"),
                    "action": "enable",
                    "exclude": [id("jest")],
                },
            ],
            "review": review,
        }))?)
    };
    let plan = change(Value::Null)?;
    assert_eq!(plan["blocked"], json!([]), "{plan:#}");
    let before = f.lib.execute(Request::Scan)?;
    let has = |snap: &Value| {
        let all = snap["catalog"]["projects"].as_array().unwrap();
        all.iter().any(|path| *path == json!(shop))
    };
    assert!(!has(&before));
    let snap = change(plan["review"].clone())?;
    assert!(has(&snap));
    let there = |name: &str| shop.join(".codex/skills").join(name).exists();
    assert!(there("react-motion") && there("vitest") && !there("jest"));

    let found = suggest(&f, &shop)?;
    let mut fits = found["collections"].as_array().unwrap().iter();
    assert!(fits.all(|fit| fit["have"] == json!(["Codex"])));
    let groups = ["Vitest and Jest".to_owned()].into();
    let tokens = f.lib.execute(Request::Weigh { groups })?;
    assert_eq!(tokens["tokens"].as_object().unwrap().len(), 2);
    Ok(())
}
