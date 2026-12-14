use super::*;

#[test]
fn home_and_project_writers_round_trip_every_advertised_target() -> Result<()> {
    for h in crate::inventory::harnesses() {
        for project in [false, true] {
            let f = Fixture::new()?;
            let (base, skills, config) = if project {
                (&f.project, h.project, h.mcp_project)
            } else {
                (&f.lib.home, h.user, h.mcp_user)
            };
            let group = if config.is_some() { "Work" } else { "Shared" };
            let change = |enable, review| {
                f.lib.execute(Request::Switch {
                    target: Target {
                        group: group.into(),
                        harness: h.name.into(),
                        project: project.then(|| f.project.clone()),
                    },
                    enable,
                    review,
                    adopt: false,
                    minutes: None,
                    exclude: Default::default(),
                })
            };
            let apply = |enable| -> Result<()> {
                let plan = change(enable, None)?;
                assert_eq!(plan["blocked"], json!([]), "{} project={project}", h.name);
                change(enable, Some(plan["review"].as_str().unwrap().into()))?;
                Ok(())
            };
            let link = base.join(skills).join("review");
            apply(true)?;
            assert_eq!(fs::read_link(&link)?, f.source.join("review"));
            if let Some(rel) = config {
                let path = base.join(rel);
                let scanned = crate::inventory::scan(&f.lib.home, &{
                    let mut c = Catalog::default();
                    c.projects.insert(f.project.clone());
                    c
                });
                let item = scanned
                    .items
                    .iter()
                    .find(|r| r.path == path && r.kind == "MCP" && r.name == "docs")
                    .unwrap_or_else(|| panic!("{} did not rediscover {}", h.name, path.display()));
                assert_eq!(
                    crate::mcp::canonical(item)?,
                    json!({"command":"example","args":["private-canary"]})
                );
            }
            apply(false)?;
            assert!(fs::symlink_metadata(link).is_err());
            if let Some(rel) = config {
                assert!(!base.join(rel).exists());
            }
        }
    }
    Ok(())
}

#[test]
fn discovers_harness_specific_and_shared_skill_directories() -> Result<()> {
    let f = Fixture::new()?;
    for (root, dir) in [
        (&f.lib.home, ".hermes/skills/productivity/notes"),
        (&f.lib.home, ".openclaw/workspace/skills/mail"),
        (&f.lib.home, ".openclaw/skills/managed"),
        (&f.lib.home, ".grok/skills/build"),
        (&f.lib.home, ".agents/skills/personal"),
        (&f.project, ".hermes/skills/tasks"),
        (&f.project, "skills/team"),
        (&f.project, ".grok/skills/check"),
        (&f.project, ".agents/skills/shared"),
    ] {
        let path = root.join(dir);
        fs::create_dir_all(&path)?;
        fs::write(path.join("SKILL.md"), "example")?;
    }
    let scan = f.lib.execute(Request::Scan)?;
    let readers = |name: &str| {
        &scan["inventory"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["name"] == name)
            .unwrap()["readers"]
    };
    for (name, harness) in [
        ("notes", "Hermes"),
        ("tasks", "Hermes"),
        ("mail", "OpenClaw"),
        ("team", "OpenClaw"),
        ("managed", "OpenClaw"),
        ("build", "Grok"),
        ("check", "Grok"),
    ] {
        assert_eq!(readers(name), &json!([harness]));
    }
    let shared = readers("shared").as_array().unwrap();
    let personal = readers("personal").as_array().unwrap();
    assert!(shared.contains(&json!("OpenClaw")) && personal.contains(&json!("OpenClaw")));
    assert!(shared.contains(&json!("Hermes")) && !personal.contains(&json!("Hermes")));
    assert!(personal.contains(&json!("Grok")) && !shared.contains(&json!("Grok")));
    Ok(())
}
