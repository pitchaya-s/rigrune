use super::*;

const AGENT: &str =
    "---\nname: reviewer\ndescription: Reviews diffs\ntools: Read, Grep\n---\n\nYou review code.\n";

// Put native files into an "Agents" collection.
fn collect(f: &Fixture, paths: &[&Path]) -> Result<()> {
    f.change_catalog(|c| {
        c.groups.insert("Agents".into());
        for path in paths {
            let mut labels = Labels::default();
            labels.groups.insert("Agents".into());
            c.labels
                .insert(format!("native:{}", path.display()), labels);
        }
    })
}

fn switch(f: &Fixture, harness: &str, enable: bool, review: Option<String>) -> Result<Value> {
    f.lib.execute(Request::Switch {
        target: Target {
            group: "Agents".into(),
            harness: harness.into(),
            project: Some(f.project.clone()),
        },
        enable,
        review,
        adopt: false,
        existing: Default::default(),
        minutes: None,
        exclude: Default::default(),
    })
}

// Preview, check nothing is blocked, apply and return the preview.
fn apply(f: &Fixture, harness: &str, enable: bool) -> Result<Value> {
    let plan = switch(f, harness, enable, None)?;
    assert_eq!(plan["blocked"], json!([]), "{harness}");
    switch(
        f,
        harness,
        enable,
        Some(plan["review"].as_str().unwrap().into()),
    )?;
    Ok(plan)
}

fn changes(plan: &Value) -> Vec<String> {
    serde_json::from_value(plan["changes"].clone()).unwrap()
}

fn write(path: &Path, text: &str) -> Result<()> {
    fs::create_dir_all(path.parent().unwrap())?;
    fs::write(path, text)?;
    Ok(())
}

#[test]
fn a_claude_agent_reaches_every_harness_in_its_own_format() -> Result<()> {
    let f = Fixture::new()?;
    let source = f.lib.home.join(".claude/agents/reviewer.md");
    write(&source, AGENT)?;
    collect(&f, &[&source])?;
    for (harness, rel) in [
        ("Codex", ".codex/agents/reviewer.toml"),
        ("Gemini CLI", ".gemini/agents/reviewer.md"),
        ("GitHub Copilot", ".github/agents/reviewer.agent.md"),
        ("OpenCode", ".opencode/agents/reviewer.md"),
        ("Kilo Code", ".kilo/agents/reviewer.md"),
        ("Kiro", ".kiro/agents/reviewer.json"),
        ("Antigravity", ".agents/agents/reviewer.md"),
    ] {
        let path = f.project.join(rel);
        let plan = apply(&f, harness, true)?;
        let changes = changes(&plan);
        assert!(
            changes.contains(&format!(
                "Translate · {} → {}",
                source.display(),
                path.display()
            )),
            "{changes:?}"
        );
        assert!(changes.contains(&"Not carried over · reviewer · tools".into()));
        assert!(changes.iter().any(|c| c.starts_with("Tool limits removed")));
        let text = fs::read_to_string(&path)?;
        assert!(text.contains("You review code.") && text.contains("Reviews diffs"));
        // A plain scan finds the translation as that harness's own agent.
        let mut catalog = Catalog::default();
        catalog.projects.insert(f.project.clone());
        let raw = crate::inventory::scan(&f.lib.home, &catalog);
        let found = raw
            .items
            .iter()
            .find(|item| item.path == path)
            .unwrap_or_else(|| panic!("{harness} did not rediscover {rel}"));
        assert_eq!((found.kind, found.readers[0]), ("Agent", harness));
        // The library credits the original instead of listing a second agent.
        let scan = f.lib.execute(Request::Scan)?;
        let items = scan["inventory"]["items"].as_array().unwrap();
        assert!(!items.iter().any(|item| item["path"] == json!(path)));
        let original = items.iter().find(|i| i["path"] == json!(source)).unwrap();
        let location = f.project.to_str().unwrap();
        assert_eq!(original["locations"][location], json!([harness]));
        apply(&f, harness, false)?;
        assert!(!path.exists(), "{harness}");
    }
    // Cursor and Grok already read Claude Code's home agents.
    for harness in ["Cursor", "Grok"] {
        let plan = switch(&f, harness, true, None)?;
        assert!(changes(&plan).contains(&format!(
            "Already read · {harness} uses {} where it is",
            source.display()
        )));
    }
    // Claude Code itself still gets a project copy it can check in.
    apply(&f, "Claude Code", true)?;
    assert!(f.project.join(".claude/agents/reviewer.md").exists());
    Ok(())
}

#[test]
fn translations_follow_the_original_and_never_overwrite_edits() -> Result<()> {
    let f = Fixture::new()?;
    let source = f.project.join(".claude/agents/reviewer.md");
    write(&source, AGENT)?;
    collect(&f, &[&source])?;
    apply(&f, "Codex", true)?;
    let path = f.project.join(".codex/agents/reviewer.toml");
    let refresh = |review: Option<String>| {
        f.lib.execute(Request::Refresh {
            target: Target {
                group: "Agents".into(),
                harness: "Codex".into(),
                project: Some(f.project.clone()),
            },
            exclude: None,
            review,
            adopt: false,
            existing: Default::default(),
        })
    };
    let plan = refresh(None)?;
    assert!(changes(&plan).contains(&format!("Keep · {}", path.display())));

    write(&source, &AGENT.replace("Reviews diffs", "Reviews patches"))?;
    let plan = refresh(None)?;
    assert!(
        changes(&plan)
            .iter()
            .any(|c| c.starts_with("Update translation ·"))
    );
    refresh(Some(plan["review"].as_str().unwrap().into()))?;
    assert!(fs::read_to_string(&path)?.contains("Reviews patches"));

    fs::write(&path, "name = \"reviewer\"\n")?;
    let plan = refresh(None)?;
    assert_eq!(
        plan["blocked"],
        json!([format!(
            "A different reviewer.md is already in {}. Keep it or replace it.",
            path.display()
        )])
    );
    Ok(())
}

#[test]
fn commands_translate_placeholders_and_refuse_shell_blocks() -> Result<()> {
    let f = Fixture::new()?;
    let fix = f.project.join(".claude/commands/fix.md");
    write(
        &fix,
        "---\ndescription: Fix an issue\n---\nFix issue $ARGUMENTS.\n",
    )?;
    collect(&f, &[&fix])?;
    apply(&f, "Gemini CLI", true)?;
    let toml: toml::Table = toml::from_str(&fs::read_to_string(
        f.project.join(".gemini/commands/fix.toml"),
    )?)?;
    assert_eq!(toml["prompt"].as_str(), Some("Fix issue {{args}}."));
    apply(&f, "Gemini CLI", false)?;

    let status = f.project.join(".claude/commands/status.md");
    write(&status, "Summarise !`git status`.\n")?;
    collect(&f, &[&status])?;
    let plan = switch(&f, "OpenCode", true, None)?;
    assert!(changes(&plan).contains(
        &"Left out · status.md · The command runs shell commands with !`…`. Translate it by hand."
            .into()
    ));
    // Codex has no command format, so nothing is left to install there.
    let plan = switch(&f, "Codex", true, None)?;
    assert_eq!(
        plan["blocked"],
        json!(["Nothing to install for Codex. Each resource is already there or was left out."])
    );
    Ok(())
}

#[test]
fn library_agents_deploy_in_claude_code_format_and_travel_in_collections() -> Result<()> {
    let f = Fixture::new()?;
    // A library folder holds agents and commands as a Claude Code plugin does.
    let agent = f.source.join("agents/reviewer.md");
    let command = f.source.join("commands/fix.md");
    write(&agent, AGENT)?;
    write(
        &command,
        "---\ndescription: Fix an issue\n---\nFix issue $ARGUMENTS.\n",
    )?;
    collect(&f, &[&agent, &command])?;
    let scan = f.lib.execute(Request::Scan)?;
    let item = scan["inventory"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["path"] == json!(agent))
        .unwrap();
    assert_eq!(item["description"], "Reviews diffs");
    assert_eq!(item["readers"], json!(["Local folder"]));

    // Claude Code links the original. Gemini CLI reads a translation.
    let plan = apply(&f, "Claude Code", true)?;
    assert!(changes(&plan).iter().any(|c| c.starts_with("Live link")));
    assert_eq!(
        fs::read_link(f.project.join(".claude/agents/reviewer.md"))?,
        agent
    );
    let plan = apply(&f, "Gemini CLI", true)?;
    assert!(changes(&plan).contains(&format!(
        "Translate · {} → {}",
        command.display(),
        f.project.join(".gemini/commands/fix.toml").display()
    )));
    assert!(fs::read_to_string(f.project.join(".gemini/commands/fix.toml"))?.contains("{{args}}"));

    // A portable collection carries both, and a second library reuses an
    // identical agent instead of copying it.
    let ids = [&agent, &command]
        .iter()
        .map(|p| format!("native:{}", p.display()))
        .collect();
    let exported = f.lib.execute(Request::Export { ids })?;
    assert_eq!(exported["package"]["agents"]["reviewer.md"], AGENT);
    let other = Fixture::new()?;
    write(&other.lib.home.join(".claude/agents/reviewer.md"), AGENT)?;
    let merge = |review| {
        other.lib.execute(Request::Merge {
            group: "Shared".into(),
            package: serde_json::from_value(exported["package"].clone()).unwrap(),
            review,
        })
    };
    let preview = merge(None)?;
    assert_eq!(preview["blocked"], json!([]));
    let lines = serde_json::to_string(&preview["changes"])?;
    assert!(lines.contains("Reuse Agent:reviewer.md") && lines.contains("Import Command:fix.md"));
    merge(Some(preview["review"].as_str().unwrap().into()))?;
    let names = other.lib.execute(Request::Scan)?["inventory"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["kind"] == "Command")
        .map(|i| i["name"].clone())
        .collect::<Vec<_>>();
    assert_eq!(names, [json!("fix.md")]);
    Ok(())
}
