//! Resources that already sit where a deployment would go.
use super::*;
use crate::deploy::{Choices, Existing};
use std::collections::BTreeMap;

fn put(path: &Path, text: &str) -> Result<()> {
    fs::create_dir_all(path.parent().unwrap())?;
    fs::write(path, text)?;
    Ok(())
}

fn switch(f: &Fixture, harness: &str, existing: Choices, review: Option<&str>) -> Result<Value> {
    f.lib.execute(Request::Switch {
        minutes: None,
        adopt: false,
        existing,
        exclude: Default::default(),
        target: Target {
            group: "Work".into(),
            harness: harness.into(),
            project: None,
        },
        enable: true,
        review: review.map(Into::into),
    })
}

fn choose(id: &str, choice: Existing) -> Choices {
    Choices::from([(id.to_owned(), choice)])
}

fn restore(f: &Fixture, snap: &Value) -> Result<Value> {
    f.lib.execute(Request::Restore {
        id: snap["history"]["restore"]["id"].as_str().unwrap().into(),
    })
}

const SAME: &str = "---\ndescription: Review a patch\n---";

#[test]
fn identical_skills_are_taken_over_and_undo_brings_them_back() -> Result<()> {
    let f = Fixture::new()?;
    let there = f.lib.home.join(".codex/skills/review");
    put(&there.join("SKILL.md"), SAME)?;
    let old = there.display().to_string();
    let source = f.source.join("review").display().to_string();
    f.change_catalog(|c| {
        c.add_group("Mine");
        let labels = c.labels.entry(old.clone()).or_default();
        labels.groups.insert("Mine".into());
        labels.favorite = true;
    })?;
    let plan = switch(&f, "Codex", Choices::new(), None)?;
    assert_eq!(plan["blocked"], json!([]), "{plan}");
    let snap = switch(&f, "Codex", Choices::new(), plan["review"].as_str())?;
    assert_eq!(fs::read_link(&there)?, f.source.join("review"));
    // The kept resource joins the collections of the copy it replaced.
    let labels = &snap["catalog"]["labels"];
    assert!(labels.get(&old).is_none());
    assert!(labels[&source]["favorite"].as_bool().unwrap());
    assert!(labels[&source]["groups"].to_string().contains("Mine"));

    let snap = restore(&f, &snap)?;
    assert!(!there.is_symlink());
    assert_eq!(fs::read_to_string(there.join("SKILL.md"))?, SAME);
    let labels = &snap["catalog"]["labels"];
    assert_eq!(labels[&old]["groups"], json!(["Mine"]));
    assert!(!labels[&source]["groups"].to_string().contains("Mine"));
    Ok(())
}

#[test]
fn different_skills_wait_for_a_choice_and_never_lose_an_edit() -> Result<()> {
    let f = Fixture::new()?;
    let there = f.lib.home.join(".codex/skills/review");
    put(&there.join("SKILL.md"), "my own version")?;
    put(&there.join("notes.txt"), "keep me")?;
    let id = f.source.join("review").display().to_string();

    let plan = switch(&f, "Codex", Choices::new(), None)?;
    assert_eq!(plan["conflicts"][0]["id"], json!(id), "{plan}");
    assert_eq!(plan["blocked"].as_array().unwrap().len(), 1);
    assert!(switch(&f, "Codex", Choices::new(), plan["review"].as_str()).is_err());

    // Keeping it still deploys the rest of the collection.
    let keep = || choose(&id, Existing::Keep);
    let plan = switch(&f, "Codex", keep(), None)?;
    assert_eq!(plan["blocked"], json!([]), "{plan}");
    let kept = switch(&f, "Codex", keep(), plan["review"].as_str())?;
    assert_eq!(
        fs::read_to_string(there.join("SKILL.md"))?,
        "my own version"
    );
    assert!(fs::read_to_string(f.lib.home.join(".codex/config.toml"))?.contains("docs"));
    restore(&f, &kept)?;

    let replace = || choose(&id, Existing::Replace);
    let plan = switch(&f, "Codex", replace(), None)?;
    assert_eq!(plan["blocked"], json!([]), "{plan}");
    // An edit after the review stops the replacement.
    fs::write(there.join("notes.txt"), "edited since")?;
    assert!(switch(&f, "Codex", replace(), plan["review"].as_str()).is_err());
    assert_eq!(fs::read_to_string(there.join("notes.txt"))?, "edited since");

    let plan = switch(&f, "Codex", replace(), None)?;
    let snap = switch(&f, "Codex", replace(), plan["review"].as_str())?;
    assert!(there.is_symlink());
    restore(&f, &snap)?;
    assert_eq!(
        fs::read_to_string(there.join("SKILL.md"))?,
        "my own version"
    );
    assert_eq!(fs::read_to_string(there.join("notes.txt"))?, "edited since");
    Ok(())
}

#[test]
fn a_skill_another_deployment_reads_can_only_be_kept() -> Result<()> {
    let f = Fixture::new()?;
    let there = f.lib.home.join(".codex/skills/review");
    put(&there.join("SKILL.md"), "my own version")?;
    f.change_catalog(|c| {
        c.add_group("Mine");
        c.labels
            .entry(there.display().to_string())
            .or_default()
            .groups
            .insert("Mine".into());
    })?;
    f.apply("Mine", true)?;
    let id = f.source.join("review").display().to_string();
    let plan = switch(&f, "Codex", choose(&id, Existing::Replace), None)?;
    assert!(plan["conflicts"][0]["locked"].is_string(), "{plan}");
    let plan = switch(&f, "Codex", choose(&id, Existing::Keep), None)?;
    assert_eq!(plan["blocked"], json!([]), "{plan}");
    Ok(())
}

#[test]
fn replacing_a_server_keeps_the_rest_of_the_file() -> Result<()> {
    let f = Fixture::new()?;
    let path = f.lib.home.join(".codex/config.toml");
    let text = "# mine\nmodel = \"x\"\n\n[mcp_servers.docs]\ncommand = \"other\"\n\n[mcp_servers.keep]\ncommand = \"keep\"\n";
    put(&path, text)?;
    let id = format!("mcp:{}#docs", f.source.join(".mcp.json").display());
    let plan = switch(&f, "Codex", Choices::new(), None)?;
    assert_eq!(plan["conflicts"][0]["id"], json!(id), "{plan}");
    let replace = || choose(&id, Existing::Replace);
    let plan = switch(&f, "Codex", replace(), None)?;
    assert_eq!(plan["blocked"], json!([]), "{plan}");
    let snap = switch(&f, "Codex", replace(), plan["review"].as_str())?;
    let edited = fs::read_to_string(&path)?;
    let doc: toml::Table = toml::from_str(&edited)?;
    assert_eq!(
        doc["mcp_servers"]["docs"]["command"].as_str(),
        Some("example")
    );
    assert_eq!(doc["mcp_servers"]["keep"]["command"].as_str(), Some("keep"));
    assert!(edited.starts_with("# mine\nmodel = \"x\"\n"));
    restore(&f, &snap)?;
    assert_eq!(fs::read_to_string(&path)?, text);

    // The same server under the same name needs no second entry.
    let same =
        "[mcp_servers.docs]\ncommand = \"example\"\nargs = [\"private-canary\"]\nenabled = true\n";
    fs::write(&path, same)?;
    let plan = switch(&f, "Codex", Choices::new(), None)?;
    assert_eq!(plan["blocked"], json!([]), "{plan}");
    switch(&f, "Codex", Choices::new(), plan["review"].as_str())?;
    assert_eq!(fs::read_to_string(&path)?, same);
    Ok(())
}

#[test]
fn links_someone_else_made_are_replaced_without_touching_their_target() -> Result<()> {
    let f = Fixture::new()?;
    let dotfiles = f.lib.home.join("dotfiles/review");
    put(&dotfiles.join("SKILL.md"), "from dotfiles")?;
    let there = f.lib.home.join(".codex/skills/review");
    fs::create_dir_all(there.parent().unwrap())?;
    symlink(&dotfiles, &there)?;
    let id = f.source.join("review").display().to_string();
    let plan = switch(&f, "Codex", Choices::new(), None)?;
    assert_eq!(plan["conflicts"].as_array().unwrap().len(), 1, "{plan}");
    let replace = || choose(&id, Existing::Replace);
    let plan = switch(&f, "Codex", replace(), None)?;
    let snap = switch(&f, "Codex", replace(), plan["review"].as_str())?;
    assert_eq!(fs::read_link(&there)?, f.source.join("review"));
    assert_eq!(
        fs::read_to_string(dotfiles.join("SKILL.md"))?,
        "from dotfiles"
    );
    restore(&f, &snap)?;
    assert_eq!(fs::read_link(&there)?, dotfiles);
    Ok(())
}

#[test]
fn instructions_reach_other_tools_and_stop_at_their_own_files() -> Result<()> {
    let f = Fixture::new()?;
    let source = f.project.join("CLAUDE.md");
    put(&source, "Prefer small commits.\n")?;
    let id = format!("native:{}", source.display());
    f.change_catalog(|c| {
        c.add_group("Rules");
        c.labels
            .entry(id.clone())
            .or_default()
            .groups
            .insert("Rules".into());
    })?;
    let run = |harness: &str, enable: bool, existing: Choices, review: Option<&str>| {
        f.lib.execute(Request::Switch {
            minutes: None,
            adopt: false,
            existing,
            exclude: Default::default(),
            target: Target {
                group: "Rules".into(),
                harness: harness.into(),
                project: Some(f.project.clone()),
            },
            enable,
            review: review.map(Into::into),
        })
    };
    let readers = || -> Result<Value> {
        let snap = f.lib.execute(Request::Scan)?;
        let items = snap["inventory"]["items"].as_array().unwrap();
        Ok(items.iter().find(|i| i["id"] == id).unwrap()["readers"].clone())
    };
    assert!(readers()?.to_string().contains("OpenCode"));
    // Cursor already reads CLAUDE.md, so a second copy would load twice.
    let plan = run("Cursor", true, Choices::new(), None)?;
    assert!(plan["changes"].to_string().contains("Already read"));

    // The link is relative, so it still works in a clone of the project.
    let link = f.project.join("AGENTS.md");
    let plan = run("Codex", true, Choices::new(), None)?;
    assert_eq!(plan["blocked"], json!([]), "{plan}");
    run("Codex", true, Choices::new(), plan["review"].as_str())?;
    assert_eq!(fs::read_link(&link)?, Path::new("CLAUDE.md"));
    assert!(readers()?.to_string().contains("Codex"));
    let plan = run("Codex", false, Choices::new(), None)?;
    run("Codex", false, Choices::new(), plan["review"].as_str())?;
    assert!(!link.is_symlink() && source.is_file());

    // A different file needs a choice, even if it imports this one. Codex
    // doesn't follow imports.
    fs::write(&link, "@CLAUDE.md\n")?;
    let plan = run("Codex", true, Choices::new(), None)?;
    assert_eq!(plan["conflicts"][0]["id"], json!(id), "{plan}");
    assert_eq!(fs::read_to_string(&link)?, "@CLAUDE.md\n");
    Ok(())
}

#[test]
fn namesakes_in_one_collection_never_answer_for_the_file_already_there() -> Result<()> {
    let f = Fixture::new()?;
    let other = f.lib.home.join(".gemini/skills/review");
    put(&other.join("SKILL.md"), "second version")?;
    let there = f.lib.home.join(".codex/skills/review");
    put(&there.join("SKILL.md"), "my own version")?;
    f.change_catalog(|c| {
        c.labels
            .entry(other.display().to_string())
            .or_default()
            .groups
            .insert("Work".into());
    })?;
    let mut existing = Choices::new();
    let mut seen = vec![];
    // Answer one conflict at a time, always taking the new resource.
    let plan = loop {
        let plan = switch(&f, "Codex", existing.clone(), None)?;
        let Some(conflict) = plan["conflicts"].get(0) else {
            break plan;
        };
        seen.push(conflict["both"].as_bool().unwrap());
        let key = conflict["key"].as_str().unwrap().to_owned();
        assert!(existing.insert(key, Existing::Replace).is_none());
    };
    // The file already there was asked about, and so was the namesake.
    assert!(seen.contains(&true) && seen.contains(&false), "{seen:?}");
    assert_eq!(plan["blocked"], json!([]), "{plan}");
    let snap = switch(&f, "Codex", existing, plan["review"].as_str())?;
    assert!(there.is_symlink());
    restore(&f, &snap)?;
    assert_eq!(
        fs::read_to_string(there.join("SKILL.md"))?,
        "my own version"
    );
    Ok(())
}

/// Every file, link and folder below `root`, with its permissions.
fn tree(root: &Path) -> Result<BTreeMap<PathBuf, (u32, String)>> {
    use std::os::unix::fs::PermissionsExt;
    let mut found = BTreeMap::new();
    let mut pending = vec![root.to_owned()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            let meta = fs::symlink_metadata(&path)?;
            let text = if meta.is_symlink() {
                fs::read_link(&path)?.display().to_string()
            } else if meta.is_dir() {
                pending.push(path.clone());
                String::new()
            } else {
                fs::read_to_string(&path)?
            };
            found.insert(path, (meta.permissions().mode(), text));
        }
    }
    Ok(found)
}

#[test]
fn turning_a_deployment_off_leaves_everything_as_it_was() -> Result<()> {
    // The skill already there is different, identical, or a link elsewhere.
    for (kind, copies) in [
        ("different", false),
        ("identical", false),
        ("identical", true),
        ("link", false),
    ] {
        let f = Fixture::new()?;
        f.change_catalog(|c| c.copy_deployments = copies)?;
        let skill = f.lib.home.join(".codex/skills/review");
        match kind {
            "link" => {
                put(&f.lib.home.join("elsewhere/SKILL.md"), "another")?;
                fs::create_dir_all(skill.parent().unwrap())?;
                std::os::unix::fs::symlink("../../elsewhere", &skill)?;
            }
            "identical" => put(&skill.join("SKILL.md"), SAME)?,
            _ => put(&skill.join("SKILL.md"), "my own version")?,
        }
        put(
            &f.lib.home.join(".codex/config.toml"),
            "# mine\nmodel = \"x\"\n\n[mcp_servers.docs]\ncommand = \"mine\" # keep\n\n[profiles.a]\nmodel = \"y\"\n",
        )?;
        put(&f.lib.home.join(".grok/config.toml"), "[ui]\na = 1\n")?;
        let before = tree(&f.lib.home)?;
        let replace = || {
            [
                f.source.join("review").display().to_string(),
                format!("mcp:{}#docs", f.source.join(".mcp.json").display()),
            ]
            .map(|id| (id, Existing::Replace))
            .into()
        };
        let off = |harness: &str| -> Result<Value> {
            let request = |review: Option<&str>| {
                f.lib.execute(Request::Switch {
                    minutes: None,
                    adopt: false,
                    existing: Default::default(),
                    exclude: Default::default(),
                    target: Target {
                        group: "Work".into(),
                        harness: harness.into(),
                        project: None,
                    },
                    enable: false,
                    review: review.map(Into::into),
                })
            };
            let plan = request(None)?;
            assert_eq!(plan["blocked"], json!([]), "{plan}");
            request(plan["review"].as_str())
        };
        for harness in ["Codex", "Claude Code"] {
            let plan = switch(&f, harness, replace(), None)?;
            assert_eq!(plan["blocked"], json!([]), "{plan}");
            switch(&f, harness, replace(), plan["review"].as_str())?;
        }
        let on = tree(&f.lib.home)?;
        assert_ne!(on, before);
        off("Codex")?;
        let snap = off("Claude Code")?;
        assert_eq!(tree(&f.lib.home)?, before, "{kind}, copies: {copies}");
        // History still knows the way in both directions.
        let snap = restore(&f, &snap)?;
        let snap = restore(&f, &snap)?;
        assert_eq!(tree(&f.lib.home)?, on);
        let snap = restore(&f, &snap)?;
        restore(&f, &snap)?;
        assert_eq!(tree(&f.lib.home)?, before);
    }
    Ok(())
}
