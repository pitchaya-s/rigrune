use super::*;
use std::process::Command;

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let mut git = Command::new("git");
    for name in crate::library::sync::OUTSIDE {
        git.env_remove(name);
    }
    let out = git
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .output()?;
    ensure!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(String::from_utf8(out.stdout)?)
}

fn status(dir: &Path) -> Result<String> {
    git(dir, &["status", "--porcelain", "-uall"])
}

fn changes(plan: &Value) -> String {
    plan["changes"].to_string()
}

#[test]
fn git_shows_nothing_that_was_deployed_and_the_file_comes_back_as_it_was() -> Result<()> {
    let f = Fixture::new()?;
    git(&f.project, &["init", "-q"])?;
    git(
        &f.project,
        &["commit", "-q", "--allow-empty", "-m", "first"],
    )?;
    let exclude = f.project.join(".git/info/exclude");
    fs::create_dir_all(exclude.parent().unwrap())?;
    let mine = "# my own\n*.log\n/notes";
    fs::write(&exclude, mine)?;

    let plan = f.switch("Work", true, None)?;
    assert!(changes(&plan).contains("Hidden from Git"), "{plan}");
    f.apply("Work", true)?;
    assert!(f.project.join(".mcp.json").is_file());
    assert_eq!(status(&f.project)?, "");
    assert!(fs::read_to_string(&exclude)?.starts_with(mine));

    // A worktree reads the same file, so both keep their lines in it.
    let tree = f.project.with_file_name("tree with [x]");
    let add = ["worktree", "add", "-q", "--detach", tree.to_str().unwrap()];
    git(&f.project, &add)?;
    let nested = tree.join("a b/[pkg]");
    fs::create_dir_all(&nested)?;
    f.change_catalog(|c| _ = c.projects.insert(nested.clone()))?;
    let row = |review| {
        f.lib.execute(Request::Switch {
            minutes: None,
            adopt: false,
            existing: Default::default(),
            exclude: Default::default(),
            target: Target {
                group: "Shared".into(),
                project: Some(nested.clone()),
                harness: "Codex".into(),
            },
            enable: true,
            review,
        })
    };
    let plan = row(None)?;
    row(Some(plan["review"].as_str().unwrap().into()))?;
    assert!(nested.join(".codex/skills/review").exists());
    assert_eq!(status(&tree)? + &status(&f.project)?, "");

    // Showing them is one setting, and what someone else adds always shows.
    f.change_catalog(|c| c.hide_from_git = Some(false))?;
    assert_eq!(fs::read_to_string(&exclude)?, format!("{mine}\n"));
    assert!(status(&f.project)?.contains(".mcp.json"));
    f.change_catalog(|c| c.hide_from_git = None)?;
    fs::write(f.project.join(".claude/mine.md"), "mine")?;
    assert_eq!(status(&f.project)?, "?? .claude/mine.md\n");

    let snap = f.apply("Work", false)?;
    let text = fs::read_to_string(&exclude)?;
    assert!(!text.contains(".mcp.json") && text.contains("\\[pkg]/.codex/skills/review"));
    let id = snap["history"]["restore"]["id"].as_str().unwrap();
    f.lib.execute(Request::Restore { id: id.into() })?;
    assert_eq!(status(&f.project)?, "?? .claude/mine.md\n");
    Ok(())
}

#[test]
fn a_review_says_what_git_still_shows() -> Result<()> {
    let f = Fixture::new()?;
    git(&f.project, &["init", "-q"])?;
    fs::write(f.project.join(".mcp.json"), r#"{"mcpServers":{}}"#)?;
    fs::write(f.project.join(".gitignore"), "!.claude/skills/**\n")?;
    git(&f.project, &["add", "."])?;
    git(&f.project, &["commit", "-qm", "first"])?;
    let plan = f.switch("Work", true, None)?;
    let text = changes(&plan);
    let shown = |name: &str, why: &str| {
        text.contains(&format!(
            "Shown in Git · {} {why}",
            f.project.join(name).display()
        ))
    };
    assert!(
        shown(".mcp.json", "is part of the repository")
            && shown(".claude/skills/review", "has a rule in .gitignore")
            && !text.contains("Hidden from Git"),
        "{text}"
    );
    f.apply("Work", true)?;
    assert_eq!(
        status(&f.project)?,
        " M .mcp.json\n?? .claude/skills/review\n"
    );
    f.apply("Work", false)?;

    // Someone else's link is not RigRune's to change.
    let exclude = f.project.join(".git/info/exclude");
    let other = f.project.with_file_name("other");
    fs::write(&other, "theirs\n")?;
    fs::remove_file(&exclude).ok();
    fs::create_dir_all(exclude.parent().unwrap())?;
    symlink(&other, &exclude)?;
    fs::write(f.project.join(".gitignore"), "")?;
    let plan = f.switch("Shared", true, None)?;
    assert!(changes(&plan).contains("nothing is hidden"), "{plan}");
    f.apply("Shared", true)?;
    assert_eq!(fs::read_to_string(&other)?, "theirs\n");

    // Copies are for committing, but an older link still isn't.
    fs::remove_file(&exclude)?;
    f.change_catalog(|c| c.copy_into_projects = true)?;
    assert!(!status(&f.project)?.contains(".claude"));
    f.apply("Work", true)?;
    assert!(!changes(&f.refresh("Work", None, None)?).contains("Hidden from Git"));
    Ok(())
}
