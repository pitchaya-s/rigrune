use super::*;

#[test]
fn filter_inclusion_and_omission_are_shared_by_scan_and_deployment() -> Result<()> {
    let f = Fixture::new()?;
    f.change_catalog(|c| {
        c.groups.insert("Combined".into());
        c.filters.insert(
            "Docs".into(),
            serde_json::from_value(json!({"kind":"MCP","query":"docs","reader":"Local folder"}))
                .unwrap(),
        );
        c.recipes.insert(
            "Combined".into(),
            serde_json::from_value(json!({"includes":["Shared"],"filters":["Docs"]})).unwrap(),
        );
    })?;
    let s = f.lib.execute(Request::Scan)?;
    assert_eq!(s["memberships"]["Combined"].as_object().unwrap().len(), 2);
    f.apply("Combined", true)?;
    assert!(f.project.join(".mcp.json").exists());
    let id = f.source.join("review").display().to_string();
    f.change_catalog(|c| {
        c.recipes.get_mut("Combined").unwrap().omit.insert(id);
    })?;
    let plan = f.refresh("Combined", None, None)?;
    f.refresh(
        "Combined",
        None,
        Some(plan["review"].as_str().unwrap().into()),
    )?;
    assert!(!f.project.join(".claude/skills/review").exists());
    assert!(f.project.join(".mcp.json").exists());
    Ok(())
}

#[test]
fn nesting_and_references_cannot_form_a_cycle() -> Result<()> {
    let f = Fixture::new()?;
    let result = f.change_catalog(|c| {
        c.recipes.insert(
            "Work/Review".into(),
            serde_json::from_value(json!({"includes":["Work"]})).unwrap(),
        );
    });
    assert!(result.unwrap_err().to_string().contains("cycle"));
    assert_eq!(f.lib.execute(Request::Scan)?["version"], 1);
    Ok(())
}

#[test]
fn a_saved_filter_can_match_several_kinds() -> Result<()> {
    let f = Fixture::new()?;
    f.change_catalog(|c| {
        for (name, kind) in [("Skills", "Skill"), ("Both", "Skill,MCP")] {
            c.groups.insert(name.into());
            c.filters.insert(
                name.into(),
                serde_json::from_value(json!({"kind":kind,"query":"","reader":"Local folder"}))
                    .unwrap(),
            );
            c.recipes.insert(
                name.into(),
                serde_json::from_value(json!({"filters":[name]})).unwrap(),
            );
        }
    })?;
    let s = f.lib.execute(Request::Scan)?;
    assert_eq!(s["memberships"]["Skills"].as_object().unwrap().len(), 1);
    assert_eq!(s["memberships"]["Both"].as_object().unwrap().len(), 2);
    Ok(())
}

#[test]
fn a_saved_filter_can_match_several_readers_and_scopes() -> Result<()> {
    let f = Fixture::new()?;
    let filters = [
        ("One", "Local folder", "Source"),
        ("Either", "Nobody,Local folder", "Nowhere\nSource"),
        ("Neither", "Nobody", "Source"),
        ("Elsewhere", "Local folder", "Nowhere"),
    ];
    f.change_catalog(|c| {
        for (name, reader, location) in filters {
            c.groups.insert(name.into());
            c.filters.insert(
                name.into(),
                serde_json::from_value(
                    json!({"kind":"All","query":"","reader":reader,"location":location}),
                )
                .unwrap(),
            );
            c.recipes.insert(
                name.into(),
                serde_json::from_value(json!({"filters":[name]})).unwrap(),
            );
        }
    })?;
    let s = f.lib.execute(Request::Scan)?;
    let count = |name: &str| {
        s["memberships"][name]
            .as_object()
            .map_or(0, |members| members.len())
    };
    assert!(count("One") > 0);
    assert_eq!(count("Either"), count("One"));
    assert_eq!(count("Neither"), 0);
    assert_eq!(count("Elsewhere"), 0);
    Ok(())
}
