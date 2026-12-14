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
