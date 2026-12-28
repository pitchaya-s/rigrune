use super::*;

/// The library with a few guides, and a project that uses React.
fn guides(f: &Fixture) -> Result<()> {
    for (name, about, group) in [
        ("react-best-practices", "React components", "Frontend/React"),
        ("react-forms", "Forms in React", "Frontend/React"),
        ("react-native-expert", "React Native apps", "Mobile"),
        ("vue", "Vue components", "Frontend/Vue"),
        ("pinia", "Pinia stores for Vue", "Frontend/Vue"),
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
    uses(f, &["react", "vite"])
}

fn uses(f: &Fixture, names: &[&str]) -> Result<()> {
    let names = names.iter().map(|name| (*name, "1"));
    let names = names.collect::<std::collections::BTreeMap<_, _>>();
    let text = json!({ "dependencies": names }).to_string();
    Ok(fs::write(f.project.join("package.json"), text)?)
}

fn suggest(f: &Fixture) -> Result<Value> {
    let folders = Some(vec![f.project.clone()]);
    let online = false;
    let mut found = f.lib.execute(Request::Suggest { folders, online })?;
    Ok(found["projects"][0].take())
}

/// The names of what is picked.
fn picks(found: &Value) -> Vec<String> {
    let all = found["technologies"].as_array().unwrap().iter();
    let items = all.filter_map(|one| {
        let mut items = one["items"].as_array().unwrap().iter();
        items.find(|item| item["id"] == one["pick"])
    });
    items
        .map(|item| item["name"].as_str().unwrap().to_owned())
        .collect()
}

/// Names go with the technology each is for.
fn give(f: &Fixture, add: &[(&str, &str)], remove: &[&str]) -> Result<Value> {
    let id = |name: &str| f.source.join(name).display().to_string();
    let there = f.lib.execute(Request::Scan)?["assignments"] != json!([]);
    let change = |review: Value| -> Result<Value> {
        let version = f.lib.execute(Request::Scan)?["version"].take();
        f.lib.execute(serde_json::from_value(json!({
            "action": "batch",
            "version": version,
            "rows": [{
                "target": {
                    "group": "Projects/project", "harness": "Claude Code", "project": f.project,
                },
                "action": if there { "refresh" } else { "enable" },
            }],
            "projects": [{
                "folder": f.project,
                "group": "Projects/project",
                "add": add.iter().map(|(name, term)| (id(name), term)).collect::<std::collections::BTreeMap<_, _>>(),
                "remove": remove.iter().map(|name| id(name)).collect::<Vec<_>>(),
                "seen": ["react", "vue"],
            }],
            "review": review,
        }))?)
    };
    let plan = change(Value::Null)?;
    assert_eq!(plan["blocked"], json!([]), "{plan:#}");
    change(plan["review"].clone())
}

#[test]
fn a_project_gets_what_fits_it_and_only_new_things_later() -> Result<()> {
    let f = Fixture::new()?;
    guides(&f)?;
    let found = suggest(&f)?;
    assert_eq!(picks(&found), ["react-best-practices"]);
    assert_eq!(found["group"], "Projects/project");
    // The library has nothing for this one.
    let all = found["technologies"].as_array().unwrap();
    let vite = all.iter().find(|one| one["name"] == "Vite").unwrap();
    assert_eq!(vite["items"], json!([]));

    let before = f.lib.execute(Request::Scan)?;
    let link = |name: &str| f.project.join(".claude/skills").join(name);
    let snap = give(&f, &[("react-best-practices", "react")], &[])?;
    assert!(link("react-best-practices").exists());
    assert!(!link("react-native-expert").exists());
    let first = snap["history"]["restore"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(picks(&suggest(&f)?), Vec::<String>::new());

    // Undo leaves no trace, and everything is suggested again.
    let after = f.lib.execute(Request::Restore { id: first })?;
    assert_eq!(after["catalog"], before["catalog"]);
    assert_eq!(after["assignments"], before["assignments"]);
    assert_eq!(picks(&suggest(&f)?), ["react-best-practices"]);
    give(&f, &[("react-best-practices", "react")], &[])?;

    // The project moves to another framework.
    uses(&f, &["vue", "pinia"])?;
    let found = suggest(&f)?;
    assert_eq!(found["members"][0]["gone"], "react");
    // Someone decided about Vue above, but not about this.
    assert_eq!(picks(&found), ["pinia"]);
    give(&f, &[("pinia", "pinia")], &["react-best-practices"])?;
    assert!(link("pinia").exists() && !link("react-best-practices").exists());

    // The record follows a new name.
    let version = f.lib.execute(Request::Scan)?["version"].as_u64().unwrap();
    f.lib.execute(Request::Rename {
        version,
        from: "Projects".into(),
        to: "Repositories".into(),
    })?;
    let found = suggest(&f)?;
    assert_eq!(found["group"], "Repositories/project");
    assert_eq!(found["reviewed"], true);
    Ok(())
}
