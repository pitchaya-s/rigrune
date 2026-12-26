//! Notes that Claude Code keeps about a project, on two computers.
use super::*;

const SHOP: &str = "memory/github.com/acme/shop";

impl Desk {
    /// Check out a project, the way Claude Code would know it.
    fn clone(&self, path: &str, address: &str) -> Result<PathBuf> {
        let project = self.lib.home.join(path);
        fs::create_dir_all(&project)?;
        git(&project, &["init", "-q"])?;
        if !address.is_empty() {
            git(&project, &["remote", "add", "origin", address])?;
        }
        let known = self.lib.home.join(".claude.json");
        let old = fs::read_to_string(&known).unwrap_or("{}".into());
        let mut doc: Value = serde_json::from_str(&old)?;
        doc["projects"][project.to_str().unwrap()] = json!({});
        fs::write(known, doc.to_string())?;
        let name = project.to_string_lossy().replace(['/', '.', '_'], "-");
        let folder = self.lib.home.join(".claude/projects").join(name);
        Ok(folder.join("memory"))
    }

    fn remember(&self, wanted: bool) -> Result<Value> {
        self.sync(Sync::Connect {
            url: self.url(),
            all: false,
            collections: Default::default(),
            send: true,
            deployments: true,
            memory: Some(wanted),
            config: None,
        })
    }
}

fn write(folder: &Path, files: &[(&str, &str)]) -> Result<()> {
    fs::create_dir_all(folder)?;
    for (name, text) in files {
        fs::write(folder.join(name), text)?;
    }
    Ok(())
}

fn read(folder: &Path, name: &str) -> Option<String> {
    fs::read_to_string(folder.join(name)).ok()
}

/// Two computers with the same project in different places, and its notes in
/// both.
fn pair(desks: &Desks) -> Result<([Desk; 2], [PathBuf; 2])> {
    let (one, two) = (desks.desk("one")?, desks.desk("two")?);
    let here = one.clone("code/shop", "https://github.com/Acme/Shop.git")?;
    let there = two.clone("work/the.shop", "git@github.com:acme/shop.git")?;
    write(
        &here,
        &[
            (
                "MEMORY.md",
                "# Shop\n\n- [Ports](ports.md) — 3000 is taken\n- [Style](style.md) — tabs\n",
            ),
            ("ports.md", "one\ntwo\nthree\n"),
            ("style.md", "Use tabs.\n"),
        ],
    )?;
    one.remember(true)?;
    one.settle()?;
    two.remember(true)?;
    two.settle()?;
    Ok(([one, two], [here, there]))
}

#[test]
fn notes_go_along_only_when_someone_chooses_that() -> Result<()> {
    let desks = Desks::new()?;
    let one = desks.desk("zero")?;
    one.add("Work", "review", "Review it")?;
    let shop = one.clone("code/shop", "https://github.com/acme/shop.git")?;
    write(&shop, &[("ports.md", "3000 is taken.\n")])?;
    one.connect(&["Work"])?;
    let plan = one.settle()?;
    assert_eq!(
        names(&plan["outgoing"]),
        ["add Collection:Work", "add Skill:review"]
    );
    assert_eq!(plan["notes"], json!([]));

    let ([_, two], [here, there]) = pair(&desks)?;
    assert_eq!(
        read(&here, "MEMORY.md"),
        Some(desks.show(&format!("{SHOP}/MEMORY.md"))?)
    );
    // The other computer has them where Claude Code looks, with its own index.
    assert_eq!(
        read(&there, "ports.md").as_deref(),
        Some("one\ntwo\nthree\n")
    );
    assert_eq!(
        read(&there, "MEMORY.md").as_deref(),
        Some("- [Ports](ports.md) — 3000 is taken\n- [Style](style.md) — tabs\n")
    );
    // Turning it off leaves both sides alone.
    two.remember(false)?;
    fs::remove_file(there.join("ports.md"))?;
    let plan = two.check(json!({}))?;
    assert_eq!(plan["outgoing"], json!([]));
    assert_eq!(plan["incoming"], json!([]));
    // By now the version here is the older one. Nothing says so, and nothing
    // is overwritten without asking.
    desks.commit(|dir| Ok(fs::write(dir.join(SHOP).join("style.md"), "Use spaces.\n")?))?;
    two.remember(true)?;
    let plan = two.check(json!({}))?;
    assert_eq!(
        names(&plan["incoming"]),
        [format!("add {}", key("ports.md"))]
    );
    assert_eq!(
        names(&plan["conflicts"]),
        [format!("- {}", key("style.md"))]
    );
    Ok(())
}

fn key(file: &str) -> String {
    format!("Note:github.com/acme/shop/{file}")
}

#[test]
fn both_computers_change_notes_and_their_lines() -> Result<()> {
    let desks = Desks::new()?;
    let ([one, two], [here, there]) = pair(&desks)?;
    // One edits the end of a note, forgets another and learns something new.
    write(
        &here,
        &[
            (
                "MEMORY.md",
                "# Shop\n\n- [Ports](ports.md) — 3000 is taken\n- [Docker](docker.md) — for tests\n",
            ),
            ("ports.md", "one\ntwo\nthree\nfour\n"),
            ("docker.md", "Tests run in Docker.\n"),
        ],
    )?;
    fs::remove_file(here.join("style.md"))?;
    // The other edits the start, and writes in the index itself.
    write(
        &there,
        &[
            (
                "MEMORY.md",
                "Build with make.\n\n- [Ports](ports.md) — 3000 and 4000 are taken\n- [Style](style.md) — tabs\n- [Names](names.md)\n",
            ),
            ("ports.md", "zero\none\ntwo\nthree\n"),
            ("names.md", "Short names.\n"),
        ],
    )?;
    one.settle()?;
    let plan = two.settle()?;
    let title = |row: &Value| row["name"].as_str().unwrap().to_owned();
    let incoming = plan["incoming"].as_array().unwrap().iter().map(title);
    assert_eq!(
        incoming.collect::<Vec<_>>(),
        ["shop/docker", "shop/ports", "shop/style"]
    );
    one.settle()?;
    for folder in [&here, &there] {
        assert_eq!(
            read(folder, "ports.md").as_deref(),
            Some("zero\none\ntwo\nthree\nfour\n")
        );
        assert_eq!(read(folder, "style.md"), None);
        assert_eq!(read(folder, "names.md").as_deref(), Some("Short names.\n"));
        let index = read(folder, "MEMORY.md").unwrap();
        assert!(!index.contains("style.md"), "{index}");
        for line in [
            "Build with make.",
            "- [Ports](ports.md) — 3000 and 4000 are taken",
            "- [Docker](docker.md) — for tests",
            "- [Names](names.md)",
        ] {
            assert_eq!(index.matches(line).count(), 1, "{index}");
        }
    }
    // The same line, twice. Someone has to choose.
    fs::write(here.join("names.md"), "Long names.\n")?;
    fs::write(there.join("names.md"), "Clear names.\n")?;
    one.settle()?;
    let plan = two.check(json!({}))?;
    assert_eq!(
        names(&plan["conflicts"]),
        [format!("- {}", key("names.md"))]
    );
    let choice = json!({key("names.md"): "repository"});
    let plan = two.check(choice.clone())?;
    two.apply(&plan, choice)?;
    assert_eq!(read(&there, "names.md").as_deref(), Some("Long names.\n"));
    Ok(())
}

#[test]
fn a_computer_without_the_notes_never_deletes_them() -> Result<()> {
    let desks = Desks::new()?;
    let ([one, two], [here, there]) = pair(&desks)?;
    let before = desks.files()?;
    // A computer that doesn't have the project leaves its notes alone.
    let three = desks.desk("three")?;
    let scratch = three.clone("scratch", "")?;
    write(&scratch, &[("idea.md", "Try it.\n")])?;
    three.remember(true)?;
    let plan = three.check(json!({}))?;
    assert_eq!(plan["upToDate"], true);
    let said = plan["notes"].to_string();
    assert!(
        said.contains("The notes of scratch stay on this computer."),
        "{said}"
    );
    assert!(
        said.contains("The notes of acme/shop wait in the repository"),
        "{said}"
    );
    assert_eq!(desks.files()?, before);
    // They arrive once it does.
    let late = three.clone("shop", "ssh://git@github.com:22/acme/shop")?;
    let plan = three.settle()?;
    assert_eq!(plan["outgoing"], json!([]));
    assert_eq!(read(&late, "style.md").as_deref(), Some("Use tabs.\n"));
    // Claude Code's files are gone, and not one note that someone deleted.
    fs::remove_dir_all(two.lib.home.join(".claude/projects"))?;
    let plan = two.settle()?;
    assert_eq!(plan["outgoing"], json!([]));
    assert_eq!(read(&there, "style.md").as_deref(), Some("Use tabs.\n"));
    // Somebody did delete these.
    fs::remove_file(there.join("style.md"))?;
    fs::remove_file(there.join("ports.md"))?;
    let plan = two.settle()?;
    assert_eq!(
        names(&plan["outgoing"]),
        [
            format!("remove {}", key("ports.md")),
            format!("remove {}", key("style.md"))
        ]
    );
    assert!(!desks.files()?.iter().any(|path| path.starts_with("memory")));
    one.settle()?;
    assert_eq!(read(&here, "style.md"), None);
    assert_eq!(read(&here, "MEMORY.md").as_deref(), Some("# Shop\n\n"));
    // History takes them back.
    let history = one.lib.execute(Request::Scan)?["history"].take();
    let id = history["restore"]["id"].as_str().unwrap().to_owned();
    one.lib.execute(Request::Restore { id })?;
    assert_eq!(read(&here, "style.md").as_deref(), Some("Use tabs.\n"));
    Ok(())
}

#[test]
fn a_note_with_a_secret_stays_with_its_line() -> Result<()> {
    let desks = Desks::new()?;
    let ([one, two], [here, there]) = pair(&desks)?;
    let token = format!("ghp_{}", "a1B2c3D4e5F6g7H8i9J0".repeat(2).split_at(36).0);
    let index = "# Shop\n\nUse make.\n\n- [Ports](ports.md) — 3000 is taken\n- [Staging login](login.md) — for the staging server\n- [Style](style.md) — tabs\n";
    write(
        &here,
        &[
            ("MEMORY.md", index),
            ("login.md", &format!("Use {token} there.\n")),
        ],
    )?;
    let plan = one.settle()?;
    assert_eq!(names(&plan["held"]), [format!("- {}", key("login.md"))]);
    let sent = desks.show(&format!("{SHOP}/MEMORY.md"))?;
    assert!(
        sent.contains("Use make.") && !sent.contains("login"),
        "{sent}"
    );
    assert_eq!(
        git(&desks.remote, &["log", "--all", "-p", "-S", "staging"])?,
        ""
    );
    // What comes back leaves the line where it is.
    two.settle()?;
    fs::write(there.join("style.md"), "Use spaces.\n")?;
    let changed = read(&there, "MEMORY.md").unwrap().replace("tabs", "spaces");
    fs::write(there.join("MEMORY.md"), changed)?;
    two.settle()?;
    one.settle()?;
    assert_eq!(
        read(&here, "MEMORY.md"),
        Some(index.replace("tabs", "spaces"))
    );
    assert_eq!(read(&here, "style.md").as_deref(), Some("Use spaces.\n"));
    Ok(())
}
