//! Two computers that keep their collections in one Git repository.
use super::*;
use crate::library::sync::Request as Sync;
use anyhow::Context;
use std::{collections::BTreeMap, os::unix::fs::PermissionsExt, process::Command};

mod notes;

struct Desk {
    lib: Library,
    remote: PathBuf,
}

/// A repository and the computers around it.
struct Desks {
    tmp: TempDir,
    remote: PathBuf,
}

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=Test", "-c", "user.email=test@localhost"])
        .args(args)
        .output()?;
    ensure!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

impl Desks {
    fn new() -> Result<Self> {
        let tmp = tempfile::tempdir()?;
        let remote = tmp.path().join("setup.git");
        fs::create_dir(&remote)?;
        git(&remote, &["init", "-q", "--bare", "-b", "main"])?;
        Ok(Self { tmp, remote })
    }

    fn desk(&self, name: &str) -> Result<Desk> {
        let home = self.tmp.path().join(name);
        fs::create_dir_all(home.join(".claude/skills"))?;
        let root = self.tmp.path().join(format!("{name}-library"));
        Ok(Desk {
            lib: Library::at(home, root),
            remote: self.remote.clone(),
        })
    }

    /// Change the repository the way someone without RigRune would.
    fn commit(&self, edit: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
        let dir = tempfile::tempdir_in(self.tmp.path())?;
        let url = self.remote.to_str().unwrap();
        git(dir.path(), &["clone", "-q", url, "."])?;
        edit(dir.path())?;
        git(dir.path(), &["add", "-A"])?;
        git(dir.path(), &["commit", "-q", "-m", "By hand"])?;
        git(dir.path(), &["push", "-q", "origin", "HEAD:main"])?;
        Ok(())
    }

    fn files(&self) -> Result<Vec<String>> {
        let list = git(&self.remote, &["ls-tree", "-r", "--name-only", "main"])?;
        Ok(list.lines().map(str::to_owned).collect())
    }

    fn show(&self, path: &str) -> Result<String> {
        git(&self.remote, &["show", &format!("main:{path}")])
    }
}

fn names(rows: &Value) -> Vec<String> {
    let rows = rows.as_array().unwrap().iter();
    rows.map(|r| {
        format!(
            "{} {}",
            r["change"].as_str().unwrap_or("-"),
            r["key"].as_str().unwrap()
        )
    })
    .collect()
}

fn pack(origin: &str, skills: &[(&str, &str)]) -> package::Package {
    let paths = skills.iter().map(|(path, _)| *path).collect::<Vec<_>>();
    let skills = skills.iter().map(|(path, text)| {
        let name = path.rsplit('/').next().unwrap();
        (name, json!({"SKILL.md": text}))
    });
    let skills = skills.collect::<BTreeMap<_, _>>();
    let pack =
        json!({"format": 1, "origin": origin, "paths": paths, "skills": skills, "servers": {}});
    serde_json::from_value(pack).unwrap()
}

impl Desk {
    fn url(&self) -> String {
        self.remote.to_str().unwrap().to_owned()
    }

    fn sync(&self, request: Sync) -> Result<Value> {
        self.lib.execute(Request::Sync(request))
    }

    fn connect(&self, collections: &[&str]) -> Result<Value> {
        self.sync(Sync::Connect {
            url: self.url(),
            all: false,
            collections: collections.iter().map(|c| (*c).into()).collect(),
            send: true,
            deployments: true,
            memory: None,
            config: None,
        })
    }

    fn check(&self, choices: Value) -> Result<Value> {
        self.sync(Sync::Check {
            url: self.url(),
            choices: serde_json::from_value(choices)?,
        })
    }

    fn apply(&self, plan: &Value, choices: Value) -> Result<Value> {
        self.sync(Sync::Apply {
            url: self.url(),
            choices: serde_json::from_value(choices)?,
            review: plan["review"].as_str().unwrap().into(),
            hold: None,
        })
    }

    /// Sync all but these changes.
    fn hold(&self, incoming: &[&str], outgoing: &[&str]) -> Result<Value> {
        let plan = self.check(json!({}))?;
        let hold = json!({"incoming": incoming, "outgoing": outgoing});
        let done = self.sync(Sync::Apply {
            url: self.url(),
            choices: BTreeMap::new(),
            review: plan["review"].as_str().unwrap().into(),
            hold: Some(serde_json::from_value(hold)?),
        })?;
        assert!(done["problem"].is_null(), "{}", done["problem"]);
        Ok(done)
    }

    /// Accept whatever a sync would change. Fails when it has a conflict.
    fn settle(&self) -> Result<Value> {
        let plan = self.check(json!({}))?;
        if plan["upToDate"] == true {
            return Ok(plan);
        }
        let done = self.apply(&plan, json!({}))?;
        assert!(done["problem"].is_null(), "{}", done["problem"]);
        let after = self.check(json!({}))?;
        assert_eq!(after["upToDate"], true, "{after:#}");
        Ok(plan)
    }

    fn catalog(&self, edit: impl FnOnce(&mut Catalog)) -> Result<()> {
        let mut snap = self.lib.execute(Request::Scan)?;
        let mut catalog: Catalog = serde_json::from_value(snap["catalog"].take())?;
        edit(&mut catalog);
        self.lib.execute(Request::Save {
            version: snap["version"].as_u64().unwrap(),
            catalog,
        })?;
        Ok(())
    }

    fn skill(&self, name: &str) -> PathBuf {
        self.lib.home.join(".claude/skills").join(name)
    }

    /// Write a skill into Claude Code's folder and add it to a collection.
    fn add(&self, group: &str, name: &str, text: &str) -> Result<()> {
        let dir = self.skill(name);
        fs::create_dir_all(&dir)?;
        fs::write(dir.join("SKILL.md"), text)?;
        self.catalog(|c| {
            c.add_group(group);
            let labels = c.labels.entry(dir.to_str().unwrap().into()).or_default();
            labels.groups.insert(group.into());
        })
    }

    /// Install skills from one commit of a GitHub repository, by path.
    fn import(&self, group: &str, origin: &str, skills: &[(&str, &str)]) -> Result<PathBuf> {
        let snap = self.lib.execute(Request::Scan)?;
        self.lib.execute(Request::Import {
            package: pack(origin, skills),
            version: snap["version"].as_u64().unwrap(),
            group: group.into(),
        })?;
        self.imported(origin)
    }

    /// Where an import is that has this commit.
    fn imported(&self, origin: &str) -> Result<PathBuf> {
        let snap = self.lib.execute(Request::Scan)?;
        let mut imports = snap["imports"].as_array().unwrap().iter();
        let found = imports.find(|import| import["origin"] == origin);
        let found = found.with_context(|| format!("{origin}: {:#}", snap["imports"]))?;
        Ok(found["path"].as_str().unwrap().into())
    }

    fn update(&self, old: &str, new: &str, skills: &[(&str, &str)]) -> Result<()> {
        let snap = self.lib.execute(Request::Scan)?;
        self.lib.execute(Request::Update {
            source: self.imported(old)?,
            package: pack(new, skills),
            version: snap["version"].as_u64().unwrap(),
        })?;
        Ok(())
    }

    /// Where the resource a collection holds is on this computer.
    fn place(&self, group: &str, name: &str) -> Result<PathBuf> {
        let snap = self.lib.execute(Request::Scan)?;
        let members = snap["memberships"][group].as_object();
        let members = members.context("No such collection")?;
        let items = snap["inventory"]["items"].as_array().unwrap();
        let item = items
            .iter()
            .find(|i| i["name"] == name && members.contains_key(i["id"].as_str().unwrap()));
        let path = item.context("Not in the collection")?["path"].as_str();
        Ok(path.unwrap().into())
    }
}

#[test]
fn a_setup_reaches_another_computer_and_edits_come_back() -> Result<()> {
    let desks = Desks::new()?;
    let (one, two) = (desks.desk("one")?, desks.desk("two")?);
    one.add("Work/Review", "review", "Review it")?;
    let dir = one.skill("review");
    let picture = [0x89, b'P', b'N', b'G', 0, 255, 254];
    fs::write(dir.join("shot.png"), picture)?;
    fs::create_dir(dir.join("scripts"))?;
    fs::write(dir.join("scripts/run"), "#!/bin/sh\necho one\n")?;
    let runs = fs::Permissions::from_mode(0o755);
    fs::set_permissions(dir.join("scripts/run"), runs)?;
    // The rest of what a repository can hold, from a folder of someone's own.
    let own = one.lib.home.parent().unwrap().join("own");
    fs::create_dir_all(own.join("agents"))?;
    fs::create_dir_all(own.join("commands"))?;
    fs::create_dir_all(own.join("hooks/format"))?;
    fs::write(
        own.join("agents/tester.md"),
        "---\nname: tester\ndescription: Tests\n---\nTest",
    )?;
    fs::write(own.join("commands/ship.md"), "Ship it")?;
    fs::create_dir_all(own.join("instructions"))?;
    fs::write(own.join("instructions/lazy.md"), "Write less")?;
    fs::write(
        own.join("hooks/format.json"),
        r#"{"hooks":{"PostToolUse":[{"matcher":"Edit","hooks":[{"type":"command","command":"${CLAUDE_PLUGIN_ROOT}/hooks/format/run.sh"}]}]}}"#,
    )?;
    fs::write(own.join("hooks/format/run.sh"), "#!/bin/sh\n")?;
    fs::write(
        own.join(".mcp.json"),
        r#"{"mcpServers":{"docs":{"command":"docs","args":["-v"]},"web":{"type":"http","url":"https://example.com/mcp"}}}"#,
    )?;
    one.catalog(|c| _ = c.sources.insert(own.clone()))?;
    let snap = one.lib.execute(Request::Scan)?;
    let items = snap["inventory"]["items"].as_array().unwrap().clone();
    one.catalog(|c| {
        for item in items
            .iter()
            .filter(|i| i["path"].as_str().unwrap().contains("/own/"))
        {
            let labels = c
                .labels
                .entry(item["id"].as_str().unwrap().into())
                .or_default();
            labels.groups.insert("Work/Review".into());
            labels.tags.insert("team".into());
        }
        c.folder_colors
            .insert("Work/Review".into(), "#335577".into());
    })?;

    one.connect(&["Work/Review"])?;
    let plan = one.settle()?;
    assert_eq!(plan["new"], true);
    assert_eq!(plan["incoming"], json!([]));
    assert_eq!(plan["held"], json!([]));
    assert_eq!(
        names(&plan["outgoing"]).len(),
        8,
        "{:?}",
        names(&plan["outgoing"])
    );
    assert_eq!(
        desks.files()?,
        [
            ".mcp.json",
            "agents/tester.md",
            "commands/ship.md",
            "hooks/format.json",
            "hooks/format/run.sh",
            "instructions/lazy.md",
            "rigrune.json",
            "skills/review/SKILL.md",
            "skills/review/scripts/run",
            "skills/review/shot.png",
        ]
    );
    let modes = git(&desks.remote, &["ls-tree", "-r", "main", "skills"])?;
    assert_eq!(modes.matches("100755").count(), 1, "{modes}");

    // The other computer gets all of it, and has nothing to send back.
    two.connect(&[])?;
    let plan = two.settle()?;
    assert_eq!(plan["outgoing"], json!([]));
    assert_eq!(names(&plan["incoming"]).len(), 8);
    let lazy = two.place("Work/Review", "lazy.md")?;
    assert!(lazy.ends_with("instructions/lazy.md"));
    assert_eq!(fs::read_to_string(lazy)?, "Write less");
    let there = two.place("Work/Review", "review")?;
    assert_eq!(fs::read(there.join("shot.png"))?, picture);
    let mode = fs::metadata(there.join("scripts/run"))?
        .permissions()
        .mode();
    assert_eq!(mode & 0o111, 0o111);
    let snap = two.lib.execute(Request::Scan)?;
    assert_eq!(snap["catalog"]["folder_colors"]["Work/Review"], "#335577");
    assert_eq!(
        snap["memberships"]["Work/Review"]
            .as_object()
            .unwrap()
            .len(),
        7
    );
    let tagged = snap["catalog"]["labels"].as_object().unwrap().values();
    assert_eq!(tagged.filter(|l| l["tags"] == json!(["team"])).count(), 6);

    // Edits there change the files here where they are.
    fs::write(there.join("SKILL.md"), "Review it well")?;
    fs::write(there.join("shot.png"), [0u8, 200])?;
    fs::write(there.join("scripts/run"), "#!/bin/sh\necho two\n")?;
    fs::write(there.join("extra.md"), "More")?;
    let servers = two.place("Work/Review", "docs")?;
    fs::write(&servers, fs::read_to_string(&servers)?.replace("-v", "-q"))?;
    let plan = two.settle()?;
    assert_eq!(
        names(&plan["outgoing"]),
        ["update MCP:docs", "update Skill:review"]
    );
    let plan = one.settle()?;
    assert_eq!(plan["outgoing"], json!([]));
    assert_eq!(plan["incoming"][1]["places"], json!([dir]));
    assert_eq!(fs::read_to_string(dir.join("SKILL.md"))?, "Review it well");
    assert_eq!(fs::read(dir.join("shot.png"))?, [0u8, 200]);
    assert_eq!(fs::read_to_string(dir.join("extra.md"))?, "More");
    let mode = fs::metadata(dir.join("scripts/run"))?.permissions().mode();
    assert_eq!(mode & 0o777, 0o755);
    let servers = fs::read_to_string(own.join(".mcp.json"))?;
    assert!(
        servers.contains("-q") && servers.contains("example.com"),
        "{servers}"
    );

    // History takes the files back, and the next review says so.
    let snap = one.lib.execute(Request::Scan)?;
    let id = snap["history"]["restore"]["id"].as_str().unwrap().into();
    one.lib.execute(Request::Restore { id })?;
    assert_eq!(fs::read_to_string(dir.join("SKILL.md"))?, "Review it");
    assert_eq!(fs::read(dir.join("shot.png"))?, picture);
    assert!(!dir.join("extra.md").exists());
    let plan = one.check(json!({}))?;
    assert_eq!(
        names(&plan["outgoing"]),
        ["update MCP:docs", "update Skill:review"]
    );
    assert_eq!(plan["incoming"], json!([]));
    Ok(())
}

#[test]
fn imports_keep_their_name_and_source_on_another_computer() -> Result<()> {
    let desks = Desks::new()?;
    let (one, two) = (desks.desk("one")?, desks.desk("two")?);
    let at = |repo: &str, commit: &str| format!("{repo}@{}", commit.repeat(40));
    let key = ["ghp", "a8Kd03mQz7La8Kd03mQz7La8Kd03mQz7L"].join("_");
    let acme = at("acme/tools", "1");
    let tools = [("skills/review", "Acme"), ("skills/plan", "Plan")];
    one.import("Team", &acme, &tools)?;
    one.import("Team", &at("zoo/kit", "1"), &[("review", "Zoo")])?;
    // Everyone can read an example in a public repository already.
    let example = [("skills/example", &*key)];
    one.import("Team", &at("public/docs", "1"), &example)?;
    let private = format!("Mine is {key}");
    one.import("Team", &at("acme/inside", "1"), &[("secret", &private)])?;
    one.connect(&["Team"])?;
    let plan = one.settle()?;
    assert_eq!(names(&plan["held"]), ["- Skill:secret"]);
    let skills = [
        "skills/example/SKILL.md",
        "skills/plan/SKILL.md",
        "skills/review--zoo-kit/SKILL.md",
        "skills/review/SKILL.md",
    ];
    assert_eq!(desks.files()?[1..], skills);
    let outgoing = plan["outgoing"].as_array().unwrap();
    assert!(outgoing.iter().any(|row| {
        row["key"] == "Skill:review--zoo-kit" && row["name"] == "review" && row["from"] == "zoo/kit"
    }));

    two.connect(&[])?;
    two.settle()?;
    let kit = two.imported(&at("zoo/kit", "1"))?;
    assert_eq!(fs::read_to_string(kit.join("review/SKILL.md"))?, "Zoo");
    let review = two.imported(&acme)?.join("review/SKILL.md");
    assert_eq!(fs::read_to_string(&review)?, "Acme");

    // An update there reaches this computer, which can get the next one.
    let (second, third) = (at("acme/tools", "2"), at("acme/tools", "3"));
    let tools = [("skills/review", "Acme 2"), ("skills/plan", "Plan")];
    one.update(&acme, &second, &tools)?;
    one.settle()?;
    let plan = two.settle()?;
    assert_eq!(names(&plan["incoming"]), ["update Skill:review"]);
    assert_eq!(fs::read_to_string(&review)?, "Acme 2");
    let tools = [("skills/review", "Acme 2"), ("skills/plan", "Plan 3")];
    two.update(&second, &third, &tools)?;
    // Someone's own version of the other one stays apart from it.
    fs::write(kit.join("review/SKILL.md"), "Zoo, but mine")?;
    let plan = two.settle()?;
    let sent = ["update Skill:plan", "update Skill:review--zoo-kit"];
    assert_eq!(names(&plan["outgoing"]), sent);
    one.settle()?;
    let place = one.imported(&third)?;
    assert_eq!(fs::read_to_string(place.join("plan/SKILL.md"))?, "Plan 3");
    let theirs = one.imported(&at("zoo/kit", "1"))?.join("review/SKILL.md");
    assert_eq!(fs::read_to_string(theirs)?, "Zoo, but mine");
    Ok(())
}

#[test]
fn a_large_skill_goes_both_ways() -> Result<()> {
    let desks = Desks::new()?;
    let (one, two) = (desks.desk("one")?, desks.desk("two")?);
    one.add("Team", "large", "Large")?;
    let dir = one.skill("large");
    let book = "One more line.\n".repeat(200_000);
    fs::write(dir.join("book.md"), &book)?;
    for part in 0..600 {
        fs::write(dir.join(format!("{part}.md")), part.to_string())?;
    }
    one.connect(&["Team"])?;
    assert_eq!(one.settle()?["held"], json!([]));
    two.connect(&[])?;
    two.settle()?;
    let there = two.place("Team", "large")?;
    assert_eq!(fs::read_dir(&there)?.count(), 602);
    fs::write(there.join("book.md"), format!("{book}The end.\n"))?;
    two.settle()?;
    // There is no room for the old version in History, so it stays as well.
    one.settle()?;
    let new = one.place("Team", "large")?;
    assert!(new != dir && dir.join("book.md").is_file());
    let text = fs::read_to_string(new.join("book.md"))?;
    assert!(text.ends_with("The end.\n"));
    // A review only counts the files of what goes away, until someone looks.
    let look = |desk: &Desk, plan: &Value, list: &str| {
        desk.sync(Sync::Files {
            url: desk.url(),
            review: plan["review"].as_str().unwrap().into(),
            list: list.into(),
            key: "Skill:large".into(),
        })
    };
    one.catalog(|c| c.labels.values_mut().for_each(|l| l.groups.clear()))?;
    for (desk, list) in [(&one, "outgoing"), (&two, "incoming")] {
        let plan = desk.check(json!({}))?;
        assert_eq!(names(&plan[list]), ["remove Skill:large"]);
        assert_eq!(plan[list][0]["omitted"], 602);
        assert!(look(desk, &json!({"review": "old"}), list).is_err());
        let found = look(desk, &plan, list)?;
        let files = found["files"].as_array().unwrap();
        assert!(files.contains(&json!({"path": "7.md", "before": "7"})));
        assert!(
            files
                .iter()
                .any(|f| f["path"] == "book.md" && f["note"].is_string())
        );
        desk.settle()?;
        assert!(look(desk, &plan, list).is_err());
    }
    Ok(())
}

#[test]
fn both_sides_change_and_nothing_is_lost() -> Result<()> {
    let desks = Desks::new()?;
    let (one, two) = (desks.desk("one")?, desks.desk("two")?);
    let text = |a: &str, b: &str| format!("{a}\n\nkeep\nkeep\nkeep\n\n{b}\n");
    one.add("Team", "notes", &text("top", "bottom"))?;
    one.add("Team", "other", "Other")?;
    one.connect(&["Team"])?;
    one.settle()?;
    two.connect(&[])?;
    two.settle()?;

    // Different lines of one file go together. New resources go both ways.
    fs::write(
        one.skill("notes").join("SKILL.md"),
        text("top one", "bottom"),
    )?;
    one.add("Team", "from-one", "One")?;
    let notes = two.place("Team", "notes")?.join("SKILL.md");
    fs::write(&notes, text("top", "bottom two"))?;
    two.add("Team", "from-two", "Two")?;
    one.settle()?;
    let plan = two.settle()?;
    assert_eq!(
        names(&plan["incoming"]),
        ["add Skill:from-one", "update Skill:notes"]
    );
    assert_eq!(
        names(&plan["outgoing"]),
        ["add Skill:from-two", "update Skill:notes"]
    );
    assert_eq!(fs::read_to_string(&notes)?, text("top one", "bottom two"));
    one.settle()?;
    let here = one.skill("notes").join("SKILL.md");
    assert_eq!(fs::read_to_string(&here)?, text("top one", "bottom two"));
    assert!(one.place("Team", "from-two").is_ok());

    // The same line needs a choice, and nothing changes until it's made.
    fs::write(&here, text("mine", "bottom two"))?;
    fs::write(&notes, text("yours", "bottom two"))?;
    one.settle()?;
    let plan = two.check(json!({}))?;
    assert_eq!(names(&plan["conflicts"]), ["- Skill:notes"]);
    assert!(two.apply(&plan, json!({})).is_err());
    assert_eq!(fs::read_to_string(&notes)?, text("yours", "bottom two"));
    let choice = json!({"Skill:notes": "repository"});
    let plan = two.check(choice.clone())?;
    assert_eq!(plan["conflicts"], json!([]));
    // A review holds only for what it showed.
    fs::write(&notes, text("yours again", "bottom two"))?;
    assert!(two.apply(&plan, choice).is_err());
    let choice = json!({"Skill:notes": "here"});
    let plan = two.check(choice.clone())?;
    assert_eq!(names(&plan["outgoing"]), ["update Skill:notes"]);
    two.apply(&plan, choice)?;
    one.settle()?;
    assert_eq!(
        fs::read_to_string(&here)?,
        text("yours again", "bottom two")
    );

    // One side took it out while the other changed it.
    fs::write(&here, text("newest", "bottom two"))?;
    one.settle()?;
    let id = two.place("Team", "notes")?.display().to_string();
    two.catalog(|c| _ = c.labels.get_mut(&id).unwrap().groups.remove("Team"))?;
    let plan = two.check(json!({}))?;
    assert_eq!(names(&plan["conflicts"]), ["- Skill:notes"]);
    assert_eq!(plan["conflicts"][0]["here"], false);
    let choice = json!({"Skill:notes": "here"});
    let plan = two.check(choice.clone())?;
    assert_eq!(names(&plan["outgoing"]), ["remove Skill:notes"]);
    two.apply(&plan, choice)?;
    let plan = one.settle()?;
    assert_eq!(names(&plan["incoming"]), ["remove Skill:notes"]);
    // It only leaves the collection.
    assert!(here.is_file() && one.place("Team", "notes").is_err());
    Ok(())
}

#[test]
fn what_cannot_be_sent_stays_and_is_never_deleted_there() -> Result<()> {
    let desks = Desks::new()?;
    let (one, two) = (desks.desk("one")?, desks.desk("two")?);
    let key = ["ghp", "a8Kd03mQz7La8Kd03mQz7La8Kd03mQz7L"].join("_");
    one.add("Team", "leaky", &format!("Use {key}"))?;
    one.add("Team", "notes", "First")?;
    one.add("Private", "diary", "Dear diary")?;
    one.connect(&["Team"])?;
    let plan = one.settle()?;
    assert_eq!(names(&plan["held"]), ["- Skill:leaky"]);
    assert!(
        plan["held"][0]["reason"]
            .as_str()
            .unwrap()
            .contains("GitHub token")
    );
    let history = git(&desks.remote, &["log", "-p", "--all"])?;
    assert!(
        !history.contains(&key) && !history.contains("diary"),
        "{history}"
    );
    assert!(!desks.show("rigrune.json")?.contains("leaky"));
    two.connect(&[])?;
    two.settle()?;

    // Its files are gone for now, as on a drive that isn't connected.
    let aside = one.lib.home.join("aside");
    fs::rename(one.skill("notes"), &aside)?;
    let plan = one.check(json!({}))?;
    assert_eq!(plan["outgoing"], json!([]), "{plan:#}");
    assert!(names(&plan["held"]).contains(&"- Skill:notes".to_owned()));
    // Meanwhile the other side moves on. That waits as well.
    fs::write(two.place("Team", "notes")?.join("SKILL.md"), "Second")?;
    two.settle()?;
    let plan = one.settle()?;
    assert_eq!(
        (&plan["incoming"], &plan["outgoing"]),
        (&json!([]), &json!([]))
    );
    // Back again, it gets the change instead of undoing it for everyone.
    fs::rename(&aside, one.skill("notes"))?;
    let plan = one.settle()?;
    assert_eq!(names(&plan["incoming"]), ["update Skill:notes"]);
    assert_eq!(plan["outgoing"], json!([]));
    assert_eq!(
        fs::read_to_string(one.skill("notes").join("SKILL.md"))?,
        "Second"
    );
    Ok(())
}

#[test]
fn an_older_version_does_not_lose_instructions() -> Result<()> {
    let desks = Desks::new()?;
    let (one, two) = (desks.desk("one")?, desks.desk("two")?);
    one.add("Team", "review", "Review it")?;
    one.add("Other", "notes", "Take notes")?;
    let own = one.lib.home.join("own");
    fs::create_dir_all(own.join("instructions"))?;
    fs::write(own.join("instructions/lazy.md"), "Write less")?;
    fs::write(own.join("instructions/web.instructions.md"), "Some files")?;
    // The harness's own file stays, also when a collection has it.
    let mine = one.lib.home.join(".claude/CLAUDE.md");
    fs::write(&mine, "Mine")?;
    one.catalog(|c| {
        c.sources.insert(own.clone());
        for path in [own.join("instructions/lazy.md"), mine] {
            let id = format!("native:{}", path.display());
            let labels = c.labels.entry(id).or_default();
            labels.groups.insert("Team".into());
        }
    })?;
    one.connect(&["Team", "Other"])?;
    let plan = one.settle()?;
    assert_eq!(names(&plan["held"]), ["- Instructions:CLAUDE.md"]);
    assert_eq!(desks.show("instructions/lazy.md")?, "Write less");

    // The other computer synced before it knew of instructions.
    two.connect(&[])?;
    two.settle()?;
    fs::remove_file(two.place("Team", "lazy.md")?)?;
    let saved = two.lib.root.join("library-v1.json");
    let mut state: Value = serde_json::from_slice(&fs::read(&saved)?)?;
    let repo = state["repositories"][desks.remote.to_str().unwrap()].as_object_mut();
    assert_eq!(repo.unwrap().remove("instructions"), Some(json!(true)));
    let labels = state["catalog"]["labels"].as_object_mut().unwrap();
    labels.retain(|id, _| !id.ends_with("lazy.md"));
    fs::write(&saved, state.to_string())?;
    // It dropped them from the lists too when it sent something.
    desks.commit(|dir| {
        let list = dir.join("rigrune.json");
        let mut all: Value = serde_json::from_slice(&fs::read(&list)?)?;
        let team = all["collections"]["Team"]["resources"].as_array_mut();
        team.unwrap().retain(|key| key != "Instructions:lazy.md");
        fs::write(list, all.to_string())?;
        Ok(())
    })?;

    let plan = one.settle()?;
    assert_eq!(names(&plan["outgoing"]), ["organize Instructions:lazy.md"]);
    assert_eq!(plan["incoming"], json!([]));
    let plan = two.settle()?;
    assert_eq!(names(&plan["incoming"])[0], "add Instructions:lazy.md");
    assert_eq!(plan["outgoing"], json!([]));
    let lazy = two.place("Team", "lazy.md")?;
    assert_eq!(fs::read_to_string(lazy)?, "Write less");

    // One that someone adds by hand has no list yet either.
    desks.commit(|dir| Ok(fs::write(dir.join("instructions/more.md"), "More")?))?;
    assert_eq!(
        names(&one.settle()?["incoming"]),
        ["add Collection:setup", "add Instructions:more.md"]
    );
    Ok(())
}

#[test]
fn a_server_that_is_turned_off_still_syncs_by_its_name() -> Result<()> {
    use crate::mcp::shared::{Mode, which};
    let desks = Desks::new()?;
    let program = which("git", &std::env::var("PATH")?).context("No git")?;
    for (name, share) in [("one", false), ("two", true)] {
        let desk = desks.desk(name)?;
        let file = desk.lib.home.join(".codex/config.toml");
        fs::create_dir_all(file.parent().unwrap())?;
        // Codex has its own way to name variables.
        fs::write(
            &file,
            format!(
                "[mcp_servers.{name}]\ncommand = {program:?}\nargs = [\"mcp\"]\nenv_vars = [\"DOCS_KEY\"]\nstartup_timeout_sec = 30\n"
            ),
        )?;
        let id = format!("mcp:{}#{name}", file.display());
        desk.catalog(|c| {
            c.add_group("Team");
            let labels = c.labels.entry(id.clone()).or_default();
            labels.groups.insert("Team".into());
        })?;
        let switch = |enable, review| {
            desk.lib.execute(Request::Switch {
                minutes: None,
                target: Target {
                    group: "Team".into(),
                    harness: "Codex".into(),
                    project: None,
                },
                enable,
                adopt: true,
                existing: Default::default(),
                exclude: Default::default(),
                review,
            })
        };
        let review = |plan: Value| Some(plan["review"].as_str().unwrap().to_owned());
        switch(true, review(switch(true, None)?))?;
        if share {
            let mode = |review| {
                desk.lib.execute(Request::McpMode {
                    id: id.clone(),
                    mode: Mode::Global,
                    idle: 300,
                    review,
                })
            };
            mode(review(mode(None)?))?;
        }
        switch(false, review(switch(false, None)?))?;
        assert!(!fs::read_to_string(&file)?.contains(name));
        let rows = desk.lib.execute(Request::McpList)?;
        assert_eq!(rows[0]["program"], json!(program));
        assert!(rows[0]["apart"].as_array().is_none_or(Vec::is_empty));

        desk.connect(&["Team"])?;
        assert_eq!(desk.settle()?["held"], json!([]));
        let servers: Value = serde_json::from_str(&desks.show(".mcp.json")?)?;
        let env = json!({"DOCS_KEY": "${DOCS_KEY}"});
        let server = json!({"command": "git", "args": ["mcp"], "env": env});
        assert_eq!(servers["mcpServers"][name], server);
        switch(true, review(switch(true, None)?))?;
        assert!(fs::read_to_string(&file)?.contains(name));
    }
    Ok(())
}

#[test]
fn a_server_starts_from_the_home_folder_of_each_computer() -> Result<()> {
    let desks = Desks::new()?;
    let (one, two) = (desks.desk("one")?, desks.desk("two")?);
    let program = |desk: &Desk| desk.lib.home.join(".studio/studio-mcp");
    fs::create_dir_all(program(&one).parent().unwrap())?;
    fs::write(program(&one), "")?;
    let own = one.lib.home.join("own/.mcp.json");
    fs::create_dir_all(own.parent().unwrap())?;
    let home = one.lib.home.to_str().unwrap();
    let args = json!([
        format!("--data={home}/data"),
        "/opt/plugins",
        format!("{home}2")
    ]);
    let servers = json!({"mcpServers": {
        "studio": {"command": program(&one), "args": args},
        "tools": {"command": "/opt/no-such-folder/tools"},
    }});
    fs::write(&own, servers.to_string())?;
    one.catalog(|c| {
        c.add_group("Team");
        c.sources.insert(own.parent().unwrap().into());
        for name in ["studio", "tools"] {
            let id = format!("mcp:{}#{name}", own.display());
            let labels = c.labels.entry(id).or_default();
            labels.groups.insert("Team".into());
        }
    })?;
    one.connect(&["Team"])?;
    assert_eq!(one.settle()?["held"], json!([]));
    let there = || -> Result<Value> {
        let all: Value = serde_json::from_str(&desks.show(".mcp.json")?)?;
        Ok(all["mcpServers"].clone())
    };
    let args = json!(["--data=${HOME}/data", "/opt/plugins", format!("{home}2")]);
    let studio = json!({"command": "${HOME}/.studio/studio-mcp", "args": args});
    let tools = json!({"command": "/opt/no-such-folder/tools"});
    assert_eq!(there()?, json!({"studio": studio, "tools": tools}));

    two.connect(&[])?;
    let plan = two.settle()?;
    let rows = plan["incoming"].as_array().unwrap();
    let row = rows.iter().find(|row| row["name"] == "studio");
    assert_eq!(row.unwrap()["missing"], json!(program(&two)));
    let place = two.place("Team", "studio")?;
    let server = |path: &Path| -> Result<Value> {
        let all: Value = serde_json::from_slice(&fs::read(path)?)?;
        Ok(all["mcpServers"]["studio"].clone())
    };
    assert_eq!(server(&place)?["command"], json!(program(&two)));
    let data = format!("--data={}/data", two.lib.home.display());
    assert_eq!(server(&place)?["args"][0], json!(data));
    assert_eq!(one.settle()?["upToDate"], true);

    // An edit there arrives with this computer's own folder.
    let text = fs::read_to_string(&place)?;
    fs::write(&place, text.replace("/opt/plugins", "/opt/more"))?;
    assert_eq!(names(&two.settle()?["outgoing"]), ["update MCP:studio"]);
    assert_eq!(names(&one.settle()?["incoming"]), ["update MCP:studio"]);
    assert_eq!(server(&own)?["command"], json!(program(&one)));
    assert_eq!(server(&own)?["args"][1], "/opt/more");

    // Someone's PATH finds it by name. The full path stays where it works.
    desks.commit(|dir| {
        let file = dir.join(".mcp.json");
        let text = fs::read_to_string(&file)?;
        Ok(fs::write(file, text.replace("${HOME}/.studio/", ""))?)
    })?;
    one.settle()?;
    two.settle()?;
    assert_eq!(server(&own)?["command"], json!(program(&one)));
    assert_eq!(server(&place)?["command"], "studio-mcp");
    fs::remove_file(program(&one))?;
    assert_eq!(one.settle()?["upToDate"], true);
    assert_eq!(there()?["studio"]["command"], "studio-mcp");
    Ok(())
}

#[test]
fn collections_follow_a_rename_and_stay_while_deployed() -> Result<()> {
    let desks = Desks::new()?;
    let (one, two) = (desks.desk("one")?, desks.desk("two")?);
    one.add("Work", "notes", "Notes")?;
    one.add("Old", "stale", "Stale")?;
    one.connect(&["Work", "Old"])?;
    one.settle()?;
    // The other computer hears where they are used. It deploys nothing.
    two.connect(&[])?;
    let plan = two.settle()?;
    let suggested = plan["suggested"].as_array().unwrap();
    assert_eq!(suggested.len(), 2, "{suggested:?}");
    let snap = two.lib.execute(Request::Scan)?;
    assert_eq!(snap["assignments"], json!([]));
    let deploy = |desk: &Desk, group: &str| {
        let switch = |review| {
            desk.lib.execute(Request::Switch {
                minutes: None,
                adopt: false,
                existing: Default::default(),
                exclude: Default::default(),
                target: Target {
                    group: group.into(),
                    project: None,
                    harness: "Claude Code".into(),
                },
                enable: true,
                review,
            })
        };
        let plan = switch(None)?;
        switch(Some(plan["review"].as_str().unwrap().into()))
    };
    deploy(&two, "Work")?;
    deploy(&two, "Old")?;
    two.settle()?;
    assert!(desks.show("rigrune.json")?.contains("Claude Code"));

    let snap = one.lib.execute(Request::Scan)?;
    one.lib.execute(Request::Rename {
        version: snap["version"].as_u64().unwrap(),
        from: "Work".into(),
        to: "Team/Work".into(),
    })?;
    one.catalog(|c| {
        c.groups.remove("Old");
        for labels in c.labels.values_mut() {
            labels.groups.remove("Old");
        }
    })?;
    one.settle()?;
    two.settle()?;
    let snap = two.lib.execute(Request::Scan)?;
    let groups = snap["assignments"].as_array().unwrap().iter();
    let groups = groups.map(|a| a["target"]["group"].as_str().unwrap());
    assert_eq!(groups.collect::<BTreeSet<_>>(), ["Old", "Team/Work"].into());
    assert!(snap["memberships"]["Work"].is_null());
    assert_eq!(snap["memberships"]["Old"].as_object().unwrap().len(), 1);
    // It stayed here, and doesn't go back to everyone else.
    let plan = one.check(json!({}))?;
    assert_eq!(plan["upToDate"], true, "{plan:#}");
    Ok(())
}

#[test]
fn a_change_on_hold_stays_out_until_someone_lets_it_go() -> Result<()> {
    let desks = Desks::new()?;
    let (one, two) = (desks.desk("one")?, desks.desk("two")?);
    let read = |desk: &Desk, name: &str| fs::read_to_string(desk.skill(name).join("SKILL.md"));
    for name in ["first", "second", "third"] {
        one.add("Work", name, "One")?;
    }
    one.connect(&["Work"])?;
    one.settle()?;
    two.connect(&[])?;
    two.settle()?;

    // On its way out. The other computer doesn't hear of it.
    one.add("New", "draft", "Draft")?;
    one.connect(&["New"])?;
    fs::write(one.skill("first").join("SKILL.md"), "Better")?;
    let done = one.hold(&[], &["Collection:New"])?;
    // What is only in there waits as well.
    assert_eq!(
        done["hold"],
        json!({"outgoing": ["Collection:New", "Skill:draft"]})
    );
    assert_eq!(names(&two.settle()?["incoming"]), ["update Skill:first"]);
    assert!(!desks.show("rigrune.json")?.contains("New"));

    // On its way in. It's no edit of this computer's, so nothing goes back.
    let theirs = two.place("Work", "second")?;
    fs::write(theirs.join("SKILL.md"), "Two")?;
    let third = two.place("Work", "third")?;
    two.catalog(|c| {
        let labels = c.labels.get_mut(third.to_str().unwrap());
        labels.unwrap().groups.clear();
    })?;
    two.settle()?;
    let plan = one.check(json!({}))?;
    let incoming = names(&plan["incoming"]);
    assert_eq!(incoming, ["update Skill:second", "remove Skill:third"]);
    assert_eq!(plan["hold"]["incoming"], json!([]));
    assert_eq!(
        plan["hold"]["outgoing"],
        json!(["Collection:New", "Skill:draft"])
    );
    one.hold(
        &["Skill:second", "Skill:third"],
        &["Collection:New", "Skill:draft"],
    )?;
    assert_eq!(read(&one, "second")?, "One");
    assert_eq!(two.settle()?["upToDate"], true);

    // They wait through later syncs without anyone saying so again.
    fs::write(one.skill("first").join("SKILL.md"), "Best")?;
    let plan = one.check(json!({}))?;
    assert_eq!(names(&plan["incoming"]), incoming);
    assert_eq!(
        plan["hold"]["incoming"],
        json!(["Skill:second", "Skill:third"])
    );
    one.apply(&plan, json!({}))?;
    assert_eq!(read(&one, "second")?, "One");
    assert_eq!(names(&two.settle()?["incoming"]), ["update Skill:first"]);
    assert_eq!(fs::read_to_string(theirs.join("SKILL.md"))?, "Two");
    assert!(two.place("Work", "third").is_err());

    one.hold(&[], &[])?;
    assert_eq!(read(&one, "second")?, "Two");
    assert!(one.place("Work", "third").is_err());
    assert_eq!(one.check(json!({}))?["upToDate"], true);
    two.settle()?;
    assert!(two.place("New", "draft").is_ok());
    assert_eq!(one.check(json!({}))?["upToDate"], true);
    Ok(())
}

#[test]
fn a_race_and_a_refused_push_keep_the_changes_here() -> Result<()> {
    let desks = Desks::new()?;
    let (one, two) = (desks.desk("one")?, desks.desk("two")?);
    one.add("Team", "notes", "Notes")?;
    one.connect(&["Team"])?;
    one.settle()?;
    two.connect(&[])?;
    two.settle()?;
    // Someone else sends theirs between this review and its push.
    one.add("Team", "mine", "Mine")?;
    let plan = one.check(json!({}))?;
    two.add("Team", "theirs", "Theirs")?;
    two.settle()?;
    let done = one.apply(&plan, json!({}))?;
    assert_eq!(done["sent"], false);
    assert!(
        done["problem"].as_str().unwrap().contains("Sync again"),
        "{done:#}"
    );
    let plan = one.settle()?;
    assert_eq!(names(&plan["incoming"]), ["add Skill:theirs"]);
    assert_eq!(names(&plan["outgoing"]), ["add Skill:mine"]);
    assert_eq!(names(&two.settle()?["incoming"]), ["add Skill:mine"]);

    // A repository that takes nothing.
    let hook = desks.remote.join("hooks/pre-receive");
    fs::create_dir_all(hook.parent().unwrap())?;
    fs::write(&hook, "#!/bin/sh\necho closed >&2\nexit 1\n")?;
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755))?;
    fs::write(one.skill("mine").join("SKILL.md"), "Mine too")?;
    let plan = one.check(json!({}))?;
    let done = one.apply(&plan, json!({}))?;
    assert_eq!(done["sent"], false);
    let plan = one.check(json!({}))?;
    assert_eq!(names(&plan["outgoing"]), ["update Skill:mine"]);
    // Someone who only receives has nothing left to do.
    one.sync(Sync::Connect {
        url: one.url(),
        all: false,
        collections: Default::default(),
        send: false,
        deployments: true,
        memory: None,
        config: None,
    })?;
    assert_eq!(one.check(json!({}))?["upToDate"], true);
    Ok(())
}

#[test]
fn the_config_syncs_where_someone_chose_it() -> Result<()> {
    let desks = Desks::new()?;
    let (one, two) = (desks.desk("one")?, desks.desk("two")?);
    let file = |desk: &Desk| desk.lib.root.join("config.toml");
    let choose = |desk: &Desk, config: bool| {
        desk.sync(Sync::Connect {
            url: desk.url(),
            all: false,
            collections: Default::default(),
            send: true,
            deployments: true,
            memory: None,
            config: Some(config),
        })
    };
    fs::create_dir_all(&one.lib.root)?;
    fs::write(file(&one), "effort = \"high\"\n")?;
    choose(&one, true)?;
    one.settle()?;
    assert_eq!(desks.show("rigrune.toml")?, "effort = \"high\"\n");

    // Without it, nothing comes and nothing is taken away there.
    choose(&two, false)?;
    two.settle()?;
    two.add("Work", "mine", "Mine")?;
    two.connect(&["Work"])?;
    two.settle()?;
    assert!(!file(&two).exists());
    // Turned on later, the missing file isn't one that was deleted here.
    choose(&two, true)?;
    assert_eq!(
        names(&two.settle()?["incoming"]),
        ["add Config:config.toml"]
    );
    assert_eq!(fs::read(file(&two))?, fs::read(file(&one))?);

    // Different settings go together. The same one needs a choice.
    one.settle()?;
    fs::write(file(&one), "effort = \"high\"\nvim = true\n")?;
    fs::write(file(&two), "effort = \"high\"\ntips = false\n")?;
    one.settle()?;
    two.settle()?;
    one.settle()?;
    let both = "effort = \"high\"\ntips = false\nvim = true\n";
    assert_eq!(fs::read_to_string(file(&one))?, both);
    assert_eq!(fs::read_to_string(file(&two))?, both);
    fs::write(file(&one), both.replace("high", "low"))?;
    fs::write(file(&two), both.replace("high", "max"))?;
    one.settle()?;
    let plan = two.check(json!({}))?;
    assert_eq!(names(&plan["conflicts"]), ["- Config:config.toml"]);

    // One that can't be read waits, and off means that both keep theirs.
    fs::write(file(&two), "effort = \"lots\"\n")?;
    let plan = two.check(json!({}))?;
    assert_eq!(names(&plan["held"]), ["- Config:config.toml"]);
    choose(&two, false)?;
    fs::remove_file(file(&two))?;
    two.settle()?;
    assert!(desks.show("rigrune.toml")?.contains("low"));
    Ok(())
}

#[test]
fn a_repository_someone_else_made_is_read_with_care() -> Result<()> {
    let desks = Desks::new()?;
    let desk = desks.desk("one")?;
    desks.commit(|dir| {
        for (path, text) in [
            ("README.md", "Mine"),
            ("skills/good/SKILL.md", "Good"),
            ("skills/good/.gitignore", "tmp"),
            ("skills/linked/SKILL.md", "Linked"),
            ("skills/hidden/SKILL.md", "Hidden"),
            ("skills/hidden/.env", "A=1"),
            ("skills/empty/notes.md", "No SKILL.md"),
            ("skills/hooks/SKILL.md", "A folder's name"),
            ("skills/binary/SKILL.md", "Not\0text"),
            ("agents/broken.md", "---\nname: [\n---\n"),
            (".mcp.json", r#"{"note":"keep","mcpServers":{"ok":{"command":"ok"},"bad":{"command":"./run"}}}"#),
            ("rigrune.json", r##"{"format":1,"collections":{"Team":{"color":"red","resources":["Skill:good","Skill:hidden","Skill:gone"],"harnesses":["Claude Code","Unknown"]},"../x":{"resources":["Skill:good"]},"a//b":{"resources":[]}}}"##),
        ] {
            let file = dir.join(path);
            fs::create_dir_all(file.parent().unwrap())?;
            fs::write(file, text)?;
        }
        symlink("/etc/passwd", dir.join("skills/linked/secret"))?;
        Ok(())
    })?;
    desk.connect(&[])?;
    let plan = desk.settle()?;
    let skipped = names(&plan["skipped"]);
    for name in [
        "Skill:linked",
        "Skill:hidden",
        "Skill:empty",
        "Skill:binary",
        "MCP:bad",
    ] {
        assert!(
            skipped.contains(&format!("- {name}")),
            "{name}: {skipped:?}"
        );
    }
    let incoming = names(&plan["incoming"]);
    for name in ["Skill:good", "Skill:hooks", "MCP:ok"] {
        assert!(incoming.contains(&format!("add {name}")), "{incoming:?}");
    }
    let snap = desk.lib.execute(Request::Scan)?;
    assert!(snap["memberships"]["a//b"].is_null());
    assert_eq!(snap["catalog"]["folder_colors"], Value::Null);
    let good = desk.place("Team", "good")?;
    assert!(good.starts_with(&desk.lib.root) && !good.join("secret").exists());

    // Sending something back leaves alone what RigRune didn't read.
    fs::write(good.join("SKILL.md"), "Better")?;
    desk.settle()?;
    assert_eq!(desks.show("README.md")?, "Mine");
    assert_eq!(desks.show("skills/good/.gitignore")?, "tmp");
    assert_eq!(desks.show("skills/hidden/.env")?, "A=1");
    desk.add("Team", "new", "New")?;
    let servers = desk.place("setup", "ok")?;
    fs::write(
        &servers,
        fs::read_to_string(&servers)?.replace("\"ok\"\n", "\"fine\"\n"),
    )?;
    desk.settle()?;
    let text = desks.show(".mcp.json")?;
    assert!(
        text.contains("keep") && text.contains("./run") && text.contains("fine"),
        "{text}"
    );
    assert!(desks.show("rigrune.json")?.contains("Skill:hidden"));
    assert!(desks.files()?.contains(&"skills/linked/secret".into()));

    // A file that breaks later isn't a deleted one.
    desks.commit(|dir| {
        fs::write(dir.join("skills/good/.env"), "B=2")?;
        fs::write(dir.join("rigrune.json"), "{")?;
        Ok(())
    })?;
    assert!(
        desk.check(json!({}))
            .unwrap_err()
            .to_string()
            .contains("rigrune.json")
    );
    desks.commit(|dir| Ok(fs::remove_file(dir.join("rigrune.json"))?))?;
    let plan = desk.check(json!({}))?;
    assert!(names(&plan["skipped"]).contains(&"- Skill:good".into()));
    assert!(!format!("{}{}", plan["incoming"], plan["outgoing"]).contains("Skill:good"));
    Ok(())
}

#[test]
fn addresses_hold_no_password() -> Result<()> {
    let desks = Desks::new()?;
    let desk = desks.desk("one")?;
    for url in [
        "https://me:secret@example.com/me/setup.git",
        "--upload-pack=touch x",
        "ext::sh -c x",
        "git://example.com/a/b",
        "http://example.com/a/b",
        "",
    ] {
        let connected = desk.sync(Sync::Connect {
            url: url.into(),
            all: false,
            collections: Default::default(),
            send: true,
            deployments: true,
            memory: None,
            config: None,
        });
        assert!(connected.is_err(), "{url}");
    }
    // Names in the address of a repository that isn't there stay readable.
    let missing = desk.sync(Sync::Connect {
        url: desks.tmp.path().join("nowhere").to_str().unwrap().into(),
        all: false,
        collections: Default::default(),
        send: true,
        deployments: true,
        memory: None,
        config: None,
    });
    assert!(missing.unwrap_err().to_string().contains("no repository"));
    assert_eq!(desk.sync(Sync::List)?["repositories"], json!([]));
    Ok(())
}
