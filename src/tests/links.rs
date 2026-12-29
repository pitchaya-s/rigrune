use super::*;
use std::os::unix::fs::MetadataExt;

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
            // The skill has tests of its own below.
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

impl Fixture {
    /// Deploy, update or remove the collection with the skill.
    fn skill(&self, action: &str, harness: &str, project: bool) -> Result<Value> {
        let version = self.lib.execute(Request::Scan)?["version"].clone();
        let project = project.then_some(&self.project);
        let run = |review: Option<&Value>| {
            self.lib.execute(serde_json::from_value(json!({
                "action": "batch", "version": version, "review": review,
                "rows": [{"action": action,
                    "target": {"group": "Shared", "harness": harness, "project": project}}],
            }))?)
        };
        let plan = run(None)?;
        ensure!(plan["blocked"] == json!([]), "{}", plan["blocked"]);
        run(Some(&plan["review"]))?;
        Ok(plan)
    }
}

/// Many people link one harness's skills to another's. Both then use one
/// copy, which stays until neither needs it.
#[test]
fn harnesses_with_the_same_skill_folder_share_what_is_in_it() -> Result<()> {
    let f = Fixture::new()?;
    let home = &f.lib.home;
    let real = home.join(".agents/skills");
    fs::create_dir_all(&real)?;
    fs::create_dir(home.join(".claude"))?;
    let link = home.join(".claude/skills");
    symlink("../.agents/skills", &link)?;
    let skill = real.join("review");

    f.skill("enable", "Codex", false)?;
    f.skill("enable", "Claude Code", false)?;
    assert_eq!(fs::read_link(&skill)?, f.source.join("review"));
    let scan = f.lib.execute(Request::Scan)?;
    for assignment in scan["assignments"].as_array().unwrap() {
        for sign in ["updates", "changed", "moved"] {
            assert_eq!(assignment[sign], Value::Null, "{assignment}");
        }
    }
    f.skill("disable", "Codex", false)?;
    assert!(skill.join("SKILL.md").is_file());
    f.skill("disable", "Claude Code", false)?;
    assert!(fs::symlink_metadata(&skill).is_err());
    f.undo()?;
    assert!(link.join("review/SKILL.md").is_file());
    assert!(link.is_symlink());
    Ok(())
}

/// The review says where a linked folder leads, and what was there comes back.
#[test]
fn a_linked_folder_changes_where_it_is_kept() -> Result<()> {
    let f = Fixture::new()?;
    let dotfiles = f.lib.home.join("dotfiles");
    let mine = dotfiles.join("claude/skills/review/SKILL.md");
    fs::create_dir_all(dotfiles.join(".git"))?;
    fs::create_dir_all(mine.parent().unwrap())?;
    fs::write(&mine, "---\ndescription: Mine\n---")?;
    let folder = f.lib.home.join(".claude");
    symlink("dotfiles/claude", &folder)?;

    // Mine differs, so nothing happens before an answer.
    let refused = f.skill("enable", "Claude Code", false).unwrap_err();
    assert!(refused.to_string().contains("review"), "{refused}");
    assert!(fs::read_to_string(&mine)?.contains("Mine"));
    fs::remove_dir_all(mine.parent().unwrap())?;

    let plan = f.skill("enable", "Claude Code", false)?;
    let note = format!(
        "Linked folder · {} leads to {}, in the Git repository {}.",
        folder.display(),
        dotfiles.join("claude").display(),
        dotfiles.display()
    );
    assert!(plan["changes"].to_string().contains(&note), "{plan}");
    assert!(mine.is_file());

    // A folder that moved somewhere else takes the deployment along.
    let other = f.lib.home.join("other");
    fs::create_dir_all(other.join("skills"))?;
    fs::remove_file(&folder)?;
    symlink(&other, &folder)?;
    f.skill("refresh", "Claude Code", false)?;
    assert!(other.join("skills/review").is_symlink());
    assert!(fs::symlink_metadata(mine.parent().unwrap()).is_err());
    Ok(())
}

/// Someone moves a folder RigRune deployed to into their dotfiles.
#[test]
fn a_folder_that_became_a_link_keeps_its_deployments() -> Result<()> {
    let f = Fixture::new()?;
    f.skill("enable", "Claude Code", false)?;
    let folder = f.lib.home.join(".claude");
    let real = f.lib.home.join("dotfiles");
    fs::rename(&folder, &real)?;
    symlink("dotfiles", &folder)?;
    let skill = real.join("skills/review");
    f.skill("disable", "Claude Code", false)?;
    assert!(fs::symlink_metadata(&skill).is_err());
    f.undo()?;
    assert!(skill.is_symlink());
    // An update goes by the real path from then on, and leaves nothing behind.
    f.skill("refresh", "Claude Code", false)?;
    assert!(skill.is_symlink() && folder.is_symlink());
    f.skill("disable", "Claude Code", false)?;
    assert!(fs::symlink_metadata(&skill).is_err());
    Ok(())
}

#[test]
fn a_project_folder_that_leads_out_of_the_project_stays_untouched() -> Result<()> {
    let f = Fixture::new()?;
    let outside = f.lib.home.join("private");
    fs::create_dir(&outside)?;
    fs::create_dir(f.project.join(".claude"))?;
    symlink(&outside, f.project.join(".claude/skills"))?;
    let refused = f.skill("enable", "Claude Code", true).unwrap_err();
    assert!(
        refused.to_string().contains("outside the project"),
        "{refused}"
    );
    assert_eq!(fs::read_dir(&outside)?.count(), 0);
    Ok(())
}

/// A collection keeps what a harness no longer has, once it has a copy.
#[test]
fn the_library_gets_its_own_copy() -> Result<()> {
    let f = Fixture::new()?;
    let home = &f.lib.home;
    let config = home.join(".codex/config.toml");
    let studio = home.join("studio/server");
    fs::create_dir_all(config.parent().unwrap())?;
    let servers = format!(
        "[mcp_servers.studio]\ncommand = \"{}\"\nstartup_timeout_sec = 60\n\n[mcp_servers.tracker]\ncommand = \"tracker\"\nenv = {{ TRACKER_TOKEN = \"s3cret-value-1\" }}\n",
        studio.display()
    );
    fs::write(&config, &servers)?;
    let other = home.join(".config/opencode/opencode.json");
    fs::create_dir_all(other.parent().unwrap())?;
    let same = json!({"mcp": {"studio": {"type": "local", "command": [&studio], "enabled": true}}});
    fs::write(&other, same.to_string())?;
    let skill = home.join(".claude/skills/draw");
    fs::create_dir_all(skill.join("scripts"))?;
    fs::write(skill.join("SKILL.md"), "---\ndescription: Draw\n---\n")?;
    fs::write(skill.join("scripts/run.sh"), "#!/bin/sh\n")?;

    let own = |name: &str| format!("mcp:{}#{name}", config.display());
    let skill_id = skill.display().to_string();
    let scan = f.lib.execute(Request::Scan)?;
    let mut catalog: Catalog = serde_json::from_value(scan["catalog"].clone())?;
    catalog.groups.insert("Games".into());
    for id in [own("studio"), own("tracker"), skill_id.clone()] {
        let labels = catalog.labels.entry(id).or_default();
        labels.groups.insert("Games".into());
        labels.tags.insert("fun".into());
    }
    let version = scan["version"].as_u64().unwrap();
    let scan = f.lib.execute(Request::Save { version, catalog })?;
    let copy = |scan: &Value, ids: &[&str]| {
        f.lib.execute(Request::CopyToLibrary {
            version: scan["version"].as_u64().unwrap(),
            ids: ids.iter().map(|id| (*id).to_owned()).collect(),
        })
    };
    let twin = format!("mcp:{}#studio", other.display());
    let after = copy(&scan, &[&own("studio"), &twin, &own("tracker"), &skill_id])?;
    // Both harnesses have one server, so one copy is enough.
    let bundles = f.lib.root.join("bundles").display().to_string();
    let members = after["memberships"]["Games"].as_object().unwrap();
    assert_eq!(members.len(), 3, "{members:?}");
    assert!(members.keys().all(|id| id.contains(&bundles)));
    for id in members.keys() {
        assert_eq!(after["catalog"]["labels"][id]["tags"], json!(["fun"]));
    }
    // The secret stays out of what collections and other computers get.
    assert!(!after.to_string().contains("s3cret"));
    assert_eq!(fs::read_to_string(&config)?, servers);
    // A second one isn't made, and the library's own can't be copied.
    let again = copy(&after, &[&own("studio")])?;
    assert_eq!(
        again["inventory"]["items"].as_array().unwrap().len(),
        after["inventory"]["items"].as_array().unwrap().len()
    );
    let copied = members.keys().find(|id| id.ends_with("#studio")).unwrap();
    let error = copy(&again, &[copied]).unwrap_err().to_string();
    assert_eq!(error, "studio is in the library already");

    fs::remove_file(&config)?;
    fs::remove_dir_all(&skill)?;
    let left = f.lib.execute(Request::Scan)?;
    assert_eq!(left["memberships"]["Games"].as_object().unwrap().len(), 3);
    let ran = members.keys().find(|id| id.ends_with("/draw")).unwrap();
    let script = Path::new(ran).join("scripts/run.sh");
    assert_eq!(fs::metadata(script)?.mode() & 0o111, 0o111);
    Ok(())
}
