use super::*;

const NOTE: &str = "---\nname: commit-rules\ndescription: Small commits, straight to main\nmetadata:\n  type: feedback\n---\n\nCommit straight to main. See [[ports]].\n\n**Why:** no reviewers.\n\nRelated: [[ports]]\n";
const SECTION: &str =
    "## Commit rules\n\nCommit straight to main. See ports.\n\n**Why:** no reviewers.";
const INDEX: &str = "# Shop\n\n- [Commit rules](commit-rules.md) — small ones\n- [Ports](ports.md) — 3000 is taken\n";

struct Notes {
    fixture: Fixture,
    project: PathBuf,
    folder: PathBuf,
}

impl Notes {
    fn new(project: &str) -> Result<Self> {
        let fixture = Fixture::new()?;
        let project = fixture.lib.home.join(project);
        fs::create_dir_all(&project)?;
        let name = project.to_string_lossy().replace(['/', '.', '_'], "-");
        let folder = fixture.lib.home.join(".claude/projects").join(name);
        let folder = folder.join("memory");
        fs::create_dir_all(&folder)?;
        for (name, text) in [
            ("MEMORY.md", INDEX),
            ("commit-rules.md", NOTE),
            ("ports.md", "3000 is taken.\n"),
            ("loose.md", "Nobody lists this one.\n"),
        ] {
            fs::write(folder.join(name), text)?;
        }
        Ok(Self {
            fixture,
            project,
            folder,
        })
    }
    fn run(&self, operation: &str, mut request: Value) -> Result<Value> {
        request["action"] = json!("memory");
        request["operation"] = json!(operation);
        self.fixture.lib.execute(serde_json::from_value(request)?)
    }
    /// Review and apply. Returns what the review said.
    fn apply(&self, operation: &str, mut request: Value) -> Result<Vec<String>> {
        let plan = self.run(operation, request.clone())?;
        ensure!(plan["blocked"] == json!([]), "{}", plan["blocked"]);
        request["review"] = plan["review"].clone();
        self.run(operation, request)?;
        let home = format!("{}/", self.fixture.lib.home.display());
        let changes = plan["changes"].to_string().replace(&home, "");
        Ok(serde_json::from_str(&changes)?)
    }
    fn undo(&self) -> Result<()> {
        let history = self.fixture.lib.execute(Request::Scan)?["history"].take();
        let id = history["restore"]["id"].as_str().unwrap().to_owned();
        self.fixture.lib.execute(Request::Restore { id })?;
        Ok(())
    }
    fn note(&self, name: &str) -> PathBuf {
        self.folder.join(name)
    }
    fn write(&self, path: &str, text: &str) -> Result<()> {
        let path = self.fixture.lib.home.join(path);
        fs::create_dir_all(path.parent().unwrap())?;
        Ok(fs::write(path, text)?)
    }
    fn read(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.fixture.lib.home.join(path)).ok()
    }
    fn promote(&self, harnesses: &[&str], project: bool) -> Result<Vec<String>> {
        let file = self.note("commit-rules.md");
        let request = json!({"file": file, "harnesses": harnesses, "project": project});
        self.apply("promote", request)
    }
}

#[test]
fn notes_belong_to_the_project_their_folder_is_named_after() -> Result<()> {
    let notes = Notes::new("my.code/shop-web_app")?;
    let list = notes.run("list", json!({}))?;
    let shop = &list["projects"][0];
    assert_eq!(shop["project"], json!(notes.project));
    assert_eq!(shop["name"], "shop-web_app");
    assert_eq!(shop["gone"], false);
    assert_eq!(shop["index"]["read"], Value::Null);
    let shown = shop["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|note| json!([note["title"], note["about"], note["type"], note["listed"]]));
    assert_eq!(
        shown.collect::<Vec<_>>(),
        [
            json!([
                "Commit rules",
                "Small commits, straight to main",
                "feedback",
                "read"
            ]),
            json!(["Loose", "", null, "missing"]),
            json!(["Ports", "3000 is taken", null, "read"]),
        ]
    );
    // What comes after the first 200 lines never reaches Claude Code.
    fs::write(notes.note("MEMORY.md"), "\n".repeat(200) + INDEX)?;
    let list = notes.run("list", json!({}))?;
    assert_eq!(list["projects"][0]["index"]["read"], 200);
    assert_eq!(list["projects"][0]["notes"][2]["listed"], "cut");
    // Claude Code still lists a project that is gone.
    notes.write(
        ".claude.json",
        &json!({"projects": {notes.project.to_str().unwrap(): {}}}).to_string(),
    )?;
    fs::remove_dir(&notes.project)?;
    let list = notes.run("list", json!({}))?;
    assert_eq!(list["projects"][0]["project"], json!(notes.project));
    assert_eq!(list["projects"][0]["gone"], true);
    Ok(())
}

#[test]
fn a_note_and_its_line_in_the_index_change_together() -> Result<()> {
    let notes = Notes::new("code/shop")?;
    let file = notes.note("commit-rules.md");
    notes.apply("delete", json!({"files": [file, notes.note("loose.md")]}))?;
    assert!(!file.exists() && !notes.note("loose.md").exists());
    assert_eq!(
        fs::read_to_string(notes.note("MEMORY.md"))?,
        "# Shop\n\n- [Ports](ports.md) — 3000 is taken\n"
    );
    notes.undo()?;
    assert_eq!(fs::read_to_string(&file)?, NOTE);
    assert_eq!(fs::read_to_string(notes.note("MEMORY.md"))?, INDEX);
    notes.apply("relist", json!({"file": notes.note("loose.md")}))?;
    assert_eq!(
        fs::read_to_string(notes.note("MEMORY.md"))?,
        format!("{INDEX}- [Loose](loose.md)\n")
    );

    let list = notes.run("list", json!({}))?;
    let revision = list["projects"][0]["notes"][2]["revision"].clone();
    let save = json!({"file": notes.note("ports.md"), "expected": revision, "text": "None.\n"});
    let plan = notes.run("save", save.clone())?;
    // Claude Code can write to it at any time.
    fs::write(notes.note("ports.md"), "4000 is taken.\n")?;
    let mut late = save.clone();
    late["review"] = plan["review"].clone();
    assert!(notes.run("save", late).is_err());
    assert_eq!(
        fs::read_to_string(notes.note("ports.md"))?,
        "4000 is taken.\n"
    );
    // A session starts with the index, so a new description belongs there too.
    let edit = |text: &str| -> Result<Vec<String>> {
        let list = notes.run("list", json!({}))?;
        let revision = list["projects"][0]["notes"][0]["revision"].clone();
        notes.apply(
            "save",
            json!({"file": file, "expected": revision, "text": text}),
        )
    };
    let own = edit(&NOTE.replace("Small commits", "Large commits"))?;
    assert_eq!(
        own[1],
        "Not changed · the index of shop describes it as: small ones"
    );
    edit(&NOTE.replace("Small commits, straight to main", "small ones"))?;
    let changed = edit(&NOTE.replace("Small commits, straight to main", "Large ones"))?;
    assert_eq!(changed[1], "Edit · the index of shop");
    let index = fs::read_to_string(notes.note("MEMORY.md"))?;
    assert!(index.contains("- [Commit rules](commit-rules.md) — Large ones\n"));
    // Only notes, and not whatever else someone names.
    notes.write("code/shop/README.md", "Shop\n")?;
    for request in [
        json!({"files": [notes.project.join("README.md")]}),
        json!({"files": [notes.note("../../../settings.json")]}),
        json!({"files": [notes.note("MEMORY.md")]}),
    ] {
        assert!(notes.run("delete", request).is_err());
    }
    Ok(())
}

#[test]
fn every_harness_gets_a_note_once_at_home() -> Result<()> {
    let notes = Notes::new("code/shop")?;
    notes.write(".claude/CLAUDE.md", "Be brief.\n\n\n")?;
    notes.write(".codex/AGENTS.md", "Use tabs.")?;
    let every = crate::inventory::harnesses();
    let every = every.iter().map(|h| h.name).collect::<Vec<_>>();
    let changes = notes.promote(&every, false)?;
    let changes = changes.iter().map(String::as_str).collect::<BTreeSet<_>>();
    // Grok, Kilo Code and OpenCode read Claude Code's file here, and
    // Antigravity reads Gemini CLI's.
    assert_eq!(
        changes,
        BTreeSet::from([
            "Add to · .claude/CLAUDE.md, for Claude Code, Grok, Kilo Code and OpenCode",
            "Add to · .codex/AGENTS.md, for Codex",
            "Create · .gemini/GEMINI.md, for Antigravity and Gemini CLI",
            "Create · .copilot/copilot-instructions.md, for GitHub Copilot",
            "Create · .kiro/steering/AGENTS.md, for Kiro",
            "Left out · Cursor. It has no instruction file for all projects, only rules in its settings",
        ])
    );
    let claude = format!("Be brief.\n\n{SECTION}\n");
    assert_eq!(notes.read(".claude/CLAUDE.md"), Some(claude.clone()));
    assert_eq!(
        notes.read(".codex/AGENTS.md"),
        Some(format!("Use tabs.\n\n{SECTION}\n"))
    );
    assert_eq!(
        notes.read(".gemini/GEMINI.md"),
        Some(format!("{SECTION}\n"))
    );
    assert_eq!(notes.read(".grok/AGENTS.md"), None);

    // A second time changes nothing.
    let again = notes.promote(&["Claude Code", "Codex", "Grok"], false)?;
    assert!(
        again.iter().all(|line| line.starts_with("Already there")),
        "{again:?}"
    );
    assert_eq!(notes.read(".claude/CLAUDE.md"), Some(claude));

    // With a file of its own, OpenCode would stop reading Claude Code's.
    notes.write(".claude/CLAUDE.md", "Be brief.\n")?;
    let alone = notes.promote(&["OpenCode"], false).unwrap_err().to_string();
    assert!(alone.contains("while it has no file of its own"), "{alone}");
    notes.write(".config/opencode/AGENTS.md", "Mine.\n")?;
    notes.promote(&["OpenCode"], false)?;
    assert_eq!(
        notes.read(".config/opencode/AGENTS.md"),
        Some(format!("Mine.\n\n{SECTION}\n"))
    );
    assert_eq!(notes.read(".claude/CLAUDE.md").unwrap(), "Be brief.\n");
    Ok(())
}

#[test]
fn a_note_goes_through_links_and_imports_in_a_project() -> Result<()> {
    let notes = Notes::new("code/shop")?;
    let harnesses = ["Claude Code", "Codex", "Cursor"];
    // Without files, Claude Code reads the AGENTS.md that the others need.
    let changes = notes.promote(&harnesses, true)?;
    assert_eq!(
        changes[0],
        "Create · code/shop/AGENTS.md, for Claude Code, Codex and Cursor"
    );
    assert_eq!(notes.read("code/shop/CLAUDE.md"), None);
    notes.undo()?;
    assert_eq!(notes.read("code/shop/AGENTS.md"), None);

    notes.write("code/shop/AGENTS.md", "Use tabs.\n")?;
    notes.write("code/shop/CLAUDE.md", "@AGENTS.md\n")?;
    notes.promote(&harnesses, true)?;
    assert_eq!(notes.read("code/shop/CLAUDE.md").unwrap(), "@AGENTS.md\n");
    notes.undo()?;

    let link = notes.project.join("CLAUDE.md");
    fs::remove_file(&link)?;
    symlink("AGENTS.md", &link)?;
    notes.promote(&harnesses, true)?;
    assert!(link.is_symlink());
    let text = format!("Use tabs.\n\n{SECTION}\n");
    assert_eq!(notes.read("code/shop/AGENTS.md"), Some(text));
    notes.undo()?;

    // A project's link can lead anywhere, so it isn't followed out of there.
    notes.write("private.md", "Mine.\n")?;
    fs::remove_file(&link)?;
    symlink(notes.fixture.lib.home.join("private.md"), &link)?;
    let outside = notes.promote(&["Claude Code"], true);
    assert!(outside.is_err(), "{outside:?}");
    assert_eq!(notes.read("private.md").unwrap(), "Mine.\n");

    // The note can go once the instructions say it.
    let file = notes.note("commit-rules.md");
    let request =
        json!({"file": file, "harnesses": ["Codex"], "text": "Be brief.", "remove": true});
    notes.apply("promote", request)?;
    assert!(!file.exists());
    assert_eq!(notes.read(".codex/AGENTS.md").unwrap(), "Be brief.\n");
    notes.undo()?;
    assert!(file.exists() && notes.read(".codex/AGENTS.md").is_none());
    Ok(())
}
