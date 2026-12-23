//! Deployed files that a harness or a person changed since. Every deployment
//! can still be updated and removed, and no edit is lost without a choice.
use super::*;
use crate::deploy::{Choices, Existing};

struct Drift(Fixture);

impl Drift {
    fn target(harness: &str) -> Target {
        Target {
            group: "Work".into(),
            harness: harness.into(),
            project: None,
        }
    }
    fn plan(
        &self,
        action: &str,
        harness: &str,
        existing: &Choices,
        review: Option<String>,
    ) -> Result<Value> {
        self.0.lib.execute(match action {
            "update" => Request::Refresh {
                target: Self::target(harness),
                exclude: None,
                review,
                adopt: false,
                existing: existing.clone(),
            },
            action => Request::Switch {
                target: Self::target(harness),
                enable: action == "deploy",
                review,
                minutes: None,
                adopt: false,
                existing: existing.clone(),
                exclude: Default::default(),
            },
        })
    }
    fn run(&self, action: &str, harness: &str, existing: Choices) -> Result<(String, Value)> {
        let plan = self.plan(action, harness, &existing, None)?;
        assert_eq!(plan["blocked"], json!([]), "{plan}");
        let review = plan["review"].as_str().unwrap().to_owned();
        let snap = self.plan(action, harness, &existing, Some(review))?;
        Ok((plan["changes"].to_string(), snap))
    }
    fn restore(&self, snap: &Value) -> Result<()> {
        let id = snap["history"]["restore"]["id"].as_str().unwrap().into();
        self.0.lib.execute(Request::Restore { id })?;
        Ok(())
    }
    fn server(&self) -> String {
        format!("mcp:{}/.mcp.json#docs", self.0.source.display())
    }
    fn skill(&self) -> String {
        self.0.source.join("review").display().to_string()
    }
}

#[test]
fn settings_a_harness_rewrites_stay_manageable() -> Result<()> {
    let d = Drift(Fixture::new()?);
    let codex = d.0.lib.home.join(".codex/config.toml");
    let gemini = d.0.lib.home.join(".gemini/settings.json");
    fs::create_dir_all(codex.parent().unwrap())?;
    fs::write(&codex, "# mine\nmodel = \"x\"\n")?;
    d.run("deploy", "Codex", Choices::new())?;
    d.run("deploy", "Gemini CLI", Choices::new())?;

    let trust = "\n[projects.\"/work\"]\ntrust_level = \"trusted\"\n";
    fs::write(&codex, fs::read_to_string(&codex)? + trust)?;
    let mut doc = crate::inventory::parse_config(&gemini)?;
    doc["theme"] = json!("GitHub");
    fs::write(&gemini, serde_json::to_string(&doc)?)?;

    for harness in ["Codex", "Gemini CLI"] {
        let (changes, _) = d.run("update", harness, Choices::new())?;
        assert!(changes.contains("Keep · "), "{changes}");
    }
    let (_, snap) = d.run("remove", "Codex", Choices::new())?;
    let text = fs::read_to_string(&codex)?;
    assert!(text.starts_with("# mine\nmodel = \"x\"\n"), "{text}");
    assert!(text.ends_with(trust) && !text.contains("docs"), "{text}");
    d.restore(&snap)?;
    assert!(fs::read_to_string(&codex)?.contains("[mcp_servers.docs]"));

    d.run("remove", "Gemini CLI", Choices::new())?;
    let doc = crate::inventory::parse_config(&gemini)?;
    assert_eq!(doc["theme"], "GitHub");
    assert!(doc["mcpServers"].get("docs").is_none());
    Ok(())
}

#[test]
fn an_edited_server_is_kept_or_replaced_by_choice() -> Result<()> {
    let d = Drift(Fixture::new()?);
    let file = d.0.lib.home.join(".codex/config.toml");
    d.run("deploy", "Codex", Choices::new())?;
    let edited = fs::read_to_string(&file)?.replace("\"example\"", "\"mine\"");
    fs::write(&file, &edited)?;

    let plan = d.plan("update", "Codex", &Choices::new(), None)?;
    assert_eq!(plan["conflicts"][0]["id"], json!(d.server()), "{plan}");

    let choose = |choice| Choices::from([(d.server(), choice)]);
    let (_, snap) = d.run("update", "Codex", choose(Existing::Keep))?;
    assert_eq!(fs::read_to_string(&file)?, edited);
    assert!(
        snap["assignments"][0]["excluded"]
            .to_string()
            .contains("docs")
    );
    d.restore(&snap)?;

    let (_, snap) = d.run("update", "Codex", choose(Existing::Replace))?;
    assert!(fs::read_to_string(&file)?.contains("\"example\""));
    d.restore(&snap)?;
    assert_eq!(fs::read_to_string(&file)?, edited);

    let (changes, _) = d.run("remove", "Codex", Choices::new())?;
    assert!(changes.contains("Left in place · docs"), "{changes}");
    assert_eq!(fs::read_to_string(&file)?, edited);
    Ok(())
}

#[test]
fn deleted_targets_come_back_or_are_forgotten() -> Result<()> {
    for copy in [false, true] {
        let d = Drift(Fixture::new()?);
        d.0.change_catalog(|c| c.copy_deployments = copy)?;
        let skill = d.0.lib.home.join(".codex/skills/review");
        let file = d.0.lib.home.join(".codex/config.toml");
        let delete = || -> Result<()> {
            if copy {
                fs::remove_dir_all(&skill)?;
            } else {
                fs::remove_file(&skill)?;
            }
            fs::remove_file(&file)?;
            Ok(())
        };
        d.run("deploy", "Codex", Choices::new())?;
        delete()?;
        let (_, snap) = d.run("update", "Codex", Choices::new())?;
        assert!(skill.join("SKILL.md").exists());
        assert!(fs::read_to_string(&file)?.contains("docs"));
        d.restore(&snap)?;
        assert!(!skill.exists() && !file.exists());

        let (changes, snap) = d.run("remove", "Codex", Choices::new())?;
        assert!(changes.contains("Already gone · "), "{changes}");
        assert_eq!(snap["assignments"], json!([]));
        assert!(!skill.exists() && !file.exists());
        d.run("deploy", "Codex", Choices::new())?;
        assert!(skill.join("SKILL.md").exists());
    }
    Ok(())
}

#[test]
fn an_edited_copy_survives_removal_and_waits_for_a_choice_on_update() -> Result<()> {
    let d = Drift(Fixture::new()?);
    d.0.change_catalog(|c| c.copy_deployments = true)?;
    let skill = d.0.lib.home.join(".codex/skills/review");
    d.run("deploy", "Codex", Choices::new())?;
    fs::write(skill.join("SKILL.md"), "edited here")?;
    fs::write(skill.join("notes.txt"), "keep me")?;

    let plan = d.plan("update", "Codex", &Choices::new(), None)?;
    assert_eq!(plan["conflicts"][0]["id"], json!(d.skill()), "{plan}");
    let replace = Choices::from([(d.skill(), Existing::Replace)]);
    let (_, snap) = d.run("update", "Codex", replace)?;
    assert!(!skill.join("notes.txt").exists());
    d.restore(&snap)?;
    assert_eq!(fs::read_to_string(skill.join("notes.txt"))?, "keep me");

    let (_, snap) = d.run("remove", "Codex", Choices::new())?;
    assert_eq!(fs::read_to_string(skill.join("SKILL.md"))?, "edited here");
    assert_eq!(snap["assignments"], json!([]));
    Ok(())
}

#[test]
fn a_missing_source_removes_dead_links_but_keeps_working_copies() -> Result<()> {
    for copy in [false, true] {
        let d = Drift(Fixture::new()?);
        d.0.change_catalog(|c| c.copy_deployments = copy)?;
        let skill = d.0.lib.home.join(".codex/skills/review");
        d.run("deploy", "Codex", Choices::new())?;
        fs::remove_dir_all(d.0.source.join("review"))?;
        d.run("update", "Codex", Choices::new())?;
        assert_eq!(skill.join("SKILL.md").exists(), copy);
        assert!(copy || fs::symlink_metadata(&skill).is_err());
        assert!(fs::read_to_string(d.0.lib.home.join(".codex/config.toml"))?.contains("docs"));
        d.run("remove", "Codex", Choices::new())?;
        assert!(fs::symlink_metadata(&skill).is_err());
    }
    Ok(())
}

/// `docs` deployed into a Codex config whose own `local` server is managed
/// where it is.
fn beside_an_adopted_server() -> Result<(Drift, PathBuf)> {
    let d = Drift(Fixture::new()?);
    let file = d.0.lib.home.join(".codex/config.toml");
    fs::create_dir_all(file.parent().unwrap())?;
    fs::write(
        &file,
        "model = \"x\"\n\n[mcp_servers.local]\ncommand = \"mine\"\n",
    )?;
    d.0.change_catalog(|c| {
        c.add_group("Own");
        let id = format!("mcp:{}#local", file.display());
        c.labels.entry(id).or_default().groups.insert("Own".into());
    })?;
    d.run("deploy", "Codex", Choices::new())?;
    own(&d, "deploy")?;
    Ok((d, file))
}

/// Adopt, update or remove the deployment of `local`.
fn own(d: &Drift, action: &str) -> Result<String> {
    let target = || Target {
        group: "Own".into(),
        harness: "Codex".into(),
        project: None,
    };
    let send = |review| {
        d.0.lib.execute(match action {
            "update" => Request::Refresh {
                target: target(),
                exclude: None,
                review,
                adopt: false,
                existing: Default::default(),
            },
            action => Request::Switch {
                target: target(),
                enable: action == "deploy",
                review,
                minutes: None,
                adopt: action == "deploy",
                existing: Default::default(),
                exclude: Default::default(),
            },
        })
    };
    let plan = send(None)?;
    assert_eq!(plan["blocked"], json!([]), "{plan}");
    send(Some(plan["review"].as_str().unwrap().into()))?;
    Ok(plan["changes"].to_string())
}

/// Receipts from 0.1.0-alpha.4 have no digest for each server.
fn forget_values(d: &Drift) -> Result<()> {
    let path = d.0.lib.root.join("library-v1.json");
    let mut state: Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
    for receipt in state["owned"].as_object_mut().unwrap().values_mut() {
        for (_, fields) in receipt.as_object_mut().unwrap() {
            if let Some(fields) = fields.as_object_mut() {
                fields.remove("values");
            }
        }
    }
    fs::write(&path, serde_json::to_string(&state)?)?;
    Ok(())
}

#[test]
fn edits_beside_an_adopted_server_survive_every_review() -> Result<()> {
    for legacy in [false, true] {
        let (d, file) = beside_an_adopted_server()?;
        if legacy {
            forget_values(&d)?;
        }
        let trust = "\n[projects.\"/work\"]\ntrust_level = \"trusted\"\n";
        let text = fs::read_to_string(&file)?.replace("\"example\"", "\"edited\"") + trust;
        fs::write(&file, &text)?;

        // Reviewing the other deployment must not take the edit over.
        own(&d, "update")?;
        assert!(fs::read_to_string(&file)?.contains("\"edited\""));
        let (changes, _) = d.run("remove", "Codex", Choices::new())?;
        assert!(changes.contains("Left in place · docs"), "{changes}");
        own(&d, "remove")?;
        let doc = crate::inventory::parse_config(&file)?;
        assert_eq!(doc["model"], "x");
        assert_eq!(doc["projects"]["/work"]["trust_level"], "trusted");
        assert_eq!(doc["mcp_servers"]["docs"]["command"], "edited");
        assert!(doc["mcp_servers"].get("local").is_none());
        own(&d, "deploy")?;
        let doc = crate::inventory::parse_config(&file)?;
        assert_eq!(doc["mcp_servers"]["local"]["command"], "mine");
        assert_eq!(doc["mcp_servers"]["docs"]["command"], "edited");
    }
    Ok(())
}

#[test]
fn an_adopted_server_deleted_from_its_file_can_still_be_removed() -> Result<()> {
    let (d, file) = beside_an_adopted_server()?;
    fs::write(&file, "model = \"y\"\n")?;
    d.run("update", "Codex", Choices::new())?;
    assert!(fs::read_to_string(&file)?.contains("docs"));
    own(&d, "remove")?;
    d.run("remove", "Codex", Choices::new())?;
    assert_eq!(fs::read_to_string(&file)?.trim(), "model = \"y\"");
    Ok(())
}
