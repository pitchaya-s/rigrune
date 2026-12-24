use super::*;

const CODEX: &str = "# Mine\nmodel = 'example'\n";

impl Fixture {
    fn at(
        &self,
        harness: &str,
        project: bool,
        enable: bool,
        review: Option<String>,
    ) -> Result<Value> {
        self.lib.execute(Request::Switch {
            minutes: None,
            adopt: false,
            existing: Default::default(),
            // Skills never go through a link, so these leave them out.
            exclude: BTreeSet::from([self.source.join("review").display().to_string()]),
            target: Target {
                group: "Work".into(),
                project: project.then(|| self.project.clone()),
                harness: harness.into(),
            },
            enable,
            review,
        })
    }
    fn set(&self, harness: &str, enable: bool) -> Result<Value> {
        let plan = self.at(harness, false, enable, None)?;
        ensure!(plan["blocked"] == json!([]), "{}", plan["blocked"]);
        self.at(
            harness,
            false,
            enable,
            Some(plan["review"].as_str().unwrap().into()),
        )?;
        Ok(plan)
    }
    fn undo(&self) -> Result<Value> {
        let scan = self.lib.execute(Request::Scan)?;
        let id = scan["history"]["restore"]["id"].as_str().unwrap().into();
        self.lib.execute(Request::Restore { id })
    }
}

/// Settings files kept in a dotfiles repository change there, and say so.
#[test]
fn linked_settings_change_where_they_are_kept() -> Result<()> {
    for whole in [false, true] {
        let f = Fixture::new()?;
        let dotfiles = f.lib.home.join("dotfiles");
        let real = dotfiles.join("codex/config.toml");
        fs::create_dir_all(dotfiles.join(".git"))?;
        fs::create_dir_all(real.parent().unwrap())?;
        fs::write(&real, CODEX)?;
        let folder = f.lib.home.join(".codex");
        let link = if whole {
            symlink("dotfiles/codex", &folder)?;
            folder.clone()
        } else {
            fs::create_dir(&folder)?;
            symlink("../dotfiles/codex/config.toml", folder.join("config.toml"))?;
            folder.join("config.toml")
        };
        let read = || fs::read_to_string(&real).unwrap();

        let plan = f.set("Codex", true)?;
        let note = format!(
            "Linked file · {} leads to {}, in the Git repository {}.",
            folder.join("config.toml").display(),
            real.display(),
            dotfiles.display()
        );
        let said = |c: &Value| c.as_str().unwrap().starts_with(&note);
        assert_eq!(
            plan["changes"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|c| said(c))
                .count(),
            1
        );
        assert!(read().contains("mcp_servers.docs") && link.is_symlink());

        // Nothing drifted, and the scan says where the file is.
        let scan = f.lib.execute(Request::Scan)?;
        assert_eq!(scan["inventory"]["warnings"], json!([]));
        assert_eq!(
            scan["inventory"]["linked"][folder.join("config.toml").to_str().unwrap()],
            json!(real)
        );

        f.undo()?;
        assert_eq!(read(), CODEX);
        f.set("Codex", true)?;
        f.set("Codex", false)?;
        assert_eq!(read(), CODEX);
        assert!(link.is_symlink());

        // A link that moved on leaves the old file alone.
        f.set("Codex", true)?;
        let deployed = read();
        let other = dotfiles.join("other");
        fs::create_dir(&other)?;
        fs::write(other.join("config.toml"), CODEX)?;
        fs::remove_file(&link)?;
        symlink(
            if whole {
                other
            } else {
                other.join("config.toml")
            },
            &link,
        )?;
        assert!(
            f.undo()
                .unwrap_err()
                .to_string()
                .contains("leads to another file")
        );
        assert_eq!(read(), deployed);
    }
    Ok(())
}

/// A repository from someone else can't point RigRune at the user's files.
#[test]
fn project_links_that_leave_the_project_are_not_followed() -> Result<()> {
    let f = Fixture::new()?;
    let private = f.lib.home.join("mcp.json");
    let text = r#"{"mcpServers":{"unseen-private-name":{"command":"mine"}}}"#;
    fs::write(&private, text)?;
    let link = f.project.join(".mcp.json");
    symlink(&private, &link)?;
    let scan = f.lib.execute(Request::Scan)?;
    assert!(!scan.to_string().contains("unseen-private-name"));
    let plan = f.at("Claude Code", true, true, None)?;
    assert!(
        plan["blocked"][0]
            .as_str()
            .unwrap()
            .contains("outside the project")
    );
    let review = plan["review"].as_str().unwrap().to_owned();
    assert!(f.at("Claude Code", true, true, Some(review)).is_err());
    assert_eq!(fs::read_to_string(&private)?, text);

    // One that stays inside is fine.
    fs::remove_file(&link)?;
    fs::create_dir(f.project.join("config"))?;
    fs::write(f.project.join("config/mcp.json"), "{}")?;
    symlink("config/mcp.json", &link)?;
    let plan = f.at("Claude Code", true, true, None)?;
    assert_eq!(plan["blocked"], json!([]));
    Ok(())
}

/// Someone moves a file RigRune made into their dotfiles. Removing the last
/// server keeps the file, so that the link still leads somewhere.
#[test]
fn removal_never_leaves_a_link_without_its_file() -> Result<()> {
    let f = Fixture::new()?;
    f.set("Cursor", true)?;
    let link = f.lib.home.join(".cursor/mcp.json");
    let real = f.lib.home.join("cursor-mcp.json");
    fs::rename(&link, &real)?;
    symlink(&real, &link)?;
    f.set("Cursor", false)?;
    assert!(link.is_symlink());
    assert_eq!(fs::read_to_string(&real)?, "{}\n");
    Ok(())
}

/// Some people link the MCP files of several harnesses to one file.
#[test]
fn harnesses_that_share_a_file_through_links_take_turns() -> Result<()> {
    let f = Fixture::new()?;
    let real = f.lib.home.join("mcp.json");
    fs::write(&real, "{}")?;
    for path in [".cursor/mcp.json", ".gemini/settings.json"] {
        let link = f.lib.home.join(path);
        fs::create_dir(link.parent().unwrap())?;
        symlink(&real, link)?;
    }
    let version = f.lib.execute(Request::Scan)?["version"].clone();
    let rows = ["Cursor", "Gemini CLI"].map(|harness| {
        json!({"action": "enable",
            "target": {"group": "Work", "harness": harness, "project": null}})
    });
    let plan = f.lib.execute(serde_json::from_value(
        json!({"action": "batch", "version": version, "rows": rows}),
    )?)?;
    assert!(plan["blocked"].to_string().contains("the same file"));
    f.set("Cursor", true)?;
    let plan = f.at("Gemini CLI", false, true, None)?;
    assert!(
        plan["changes"]
            .to_string()
            .contains("Already there · docs is the same")
    );
    Ok(())
}
