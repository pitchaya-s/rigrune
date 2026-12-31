use super::*;
use crate::stack::Level;

fn guide(f: &Fixture, name: &str, about: &str, group: &str) -> Result<()> {
    let folder = f.source.join(name);
    fs::create_dir(&folder)?;
    let text = format!("---\nname: {name}\ndescription: {about}\n---\n");
    fs::write(folder.join("SKILL.md"), text)?;
    f.change_catalog(|catalog| {
        catalog.add_group(group);
        let id = folder.display().to_string();
        let labels = catalog.labels.entry(id).or_default();
        labels.groups.insert(group.into());
    })
}

/// The library with a few guides, by collection.
fn guides(f: &Fixture) -> Result<()> {
    for (name, about, group) in [
        ("react-components", "React components", "Frontend/React"),
        ("form-design", "Forms that people finish", "Frontend/React"),
        ("react-motion", "Move things", "Frontend/React/Animation"),
        ("react-native-expert", "React Native apps", "Mobile"),
        ("lightning", "React in Salesforce", "Salesforce/React"),
        ("vitest", "Tests with Vitest", "Vitest and Jest"),
        ("jest", "Tests with Jest", "Vitest and Jest"),
        ("vue", "Vue components", "Frontend/Vue"),
    ] {
        guide(f, name, about, group)?;
    }
    Ok(())
}

fn suggest(f: &Fixture, folder: &Path, level: Level) -> Result<Value> {
    let folders = Some(vec![folder.to_owned()]);
    let mut found = f.lib.execute(Request::Suggest { folders, level })?;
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

    let found = suggest(&f, &shop, Level::Normal)?;
    let id = |name: &str| f.source.join(name).display().to_string();
    let fits = found["collections"].as_array().unwrap().iter();
    let fits = fits.map(|fit| (fit["group"].as_str().unwrap(), &fit["only"], &fit["of"]));
    // One half of the first, and all of React with what is in it.
    assert_eq!(
        fits.collect::<Vec<_>>(),
        [
            ("Vitest and Jest", &json!([id("vitest")]), &json!(2)),
            ("Frontend/React", &Value::Null, &json!(3)),
        ]
    );
    // The best ones by themselves, with the collection each is in.
    let best = |found: &Value| -> Vec<String> {
        let all = found["best"].as_array().unwrap().iter();
        all.map(|one| one["id"].as_str().unwrap().into()).collect()
    };
    let one = &found["best"][0];
    // React has nothing that surely fits, and still gets the best there is.
    let ids = [id("vitest"), id("react-components")];
    assert_eq!(best(&found), ids, "{:#}", found["best"]);
    let few = suggest(&f, &shop, Level::Few)?;
    assert_eq!(best(&few), ids);
    let many = best(&suggest(&f, &shop, Level::Many)?);
    assert!(many.contains(&id("form-design")) && !many.contains(&id("vue")));
    assert_eq!(one["group"], "Vitest and Jest");
    assert_eq!(one["reason"]["file"], "package.json");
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

    let found = suggest(&f, &shop, Level::Normal)?;
    let mut fits = found["collections"].as_array().unwrap().iter();
    assert!(fits.all(|fit| fit["have"] == json!(["Codex"])));
    // They aren't suggested again, and another project says who has them.
    assert!(best(&found).is_empty());
    let other = f.project.with_file_name("other");
    fs::create_dir(&other)?;
    fs::write(other.join("package.json"), uses.to_string())?;
    let found = suggest(&f, &other, Level::Normal)?;
    assert!(best(&found).contains(&id("vitest")));
    assert_eq!(found["best"][0]["also"], json!(shop));
    let groups = ["Vitest and Jest".to_owned()].into();
    let tokens = f.lib.execute(Request::Weigh { groups })?;
    assert_eq!(tokens["tokens"].as_object().unwrap().len(), 2);
    Ok(())
}

#[test]
fn what_public_projects_choose_comes_first() -> Result<()> {
    let f = Fixture::new()?;
    guide(&f, "rust-best-practices", "Rust", "Languages/Rust")?;
    for n in 0..9 {
        guide(&f, &format!("rust-part-{n}"), "Rust", "Languages/Rust")?;
        guide(&f, &format!("docker-part-{n}"), "Docker", "Docker")?;
    }
    guide(&f, "axum", "Web servers with axum", "Languages/Rust")?;
    guide(&f, "grill-me", "Questions about a plan", "Everyday")?;
    fs::write(
        f.project.join("Cargo.toml"),
        "[dependencies]\nserde = '1'\n",
    )?;
    fs::write(f.project.join("main.rs"), "x".repeat(900))?;
    fs::write(f.project.join("Dockerfile"), "FROM scratch\n")?;

    let folders = Some(vec![f.project.clone()]);
    let found = f.lib.execute(Request::Suggest {
        folders,
        level: Level::Normal,
    })?;
    let id = |name: &str| f.source.join(name).display().to_string();
    let groups = |found: &Value, key: &str| -> Vec<String> {
        let all = found[key].as_array().unwrap().iter();
        all.map(|fit| fit["group"].as_str().unwrap().into())
            .collect()
    };
    let project = &found["projects"][0];
    // All about Rust fits, but this project doesn't use axum.
    assert_eq!(groups(project, "collections"), ["Languages/Rust", "Docker"]);
    let rust = &project["collections"][0];
    let only = rust["only"].as_array().unwrap();
    assert!(only.len() == 10 && !only.contains(&json!(id("axum"))));
    assert_eq!(rust["picks"][0]["id"], id("rust-best-practices"));
    assert_eq!(rust["picks"][0]["with"], "Rust");
    // Many Rust projects have it, and this one has nothing to do with Tauri.
    let offered = |found: &Value, name: &str| {
        let absent = found["absent"].as_array().unwrap().iter();
        absent.map(|one| &one["name"]).any(|one| one == name)
    };
    assert!(!offered(project, "tauri-v2"));
    let everywhere = &found["everywhere"];
    assert_eq!(groups(everywhere, "collections"), ["Everyday"]);
    assert!(offered(everywhere, "frontend-design") && !offered(everywhere, "grill-me"));
    Ok(())
}
