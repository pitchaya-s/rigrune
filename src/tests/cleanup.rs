use super::*;
use std::collections::BTreeMap;

/// Everything under a folder: links with where they lead, files with text.
fn tree(root: &Path) -> Result<BTreeMap<PathBuf, String>> {
    let mut found = BTreeMap::new();
    let mut pending = vec![root.to_owned()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir)? {
            let path = entry?.path();
            let meta = fs::symlink_metadata(&path)?;
            if meta.is_symlink() {
                let to = fs::read_link(&path)?;
                found.insert(path, format!("→ {}", to.display()));
            } else if meta.is_dir() {
                pending.push(path);
            } else {
                found.insert(path.clone(), fs::read_to_string(&path)?);
            }
        }
    }
    Ok(found)
}

#[test]
fn skills_move_out_of_the_shared_folder_and_back() -> Result<()> {
    for copies in [false, true] {
        let f = Fixture::new()?;
        let home = &f.lib.home;
        let shared = home.join(".agents/skills");
        for name in ["kept", "linked", "unused", "other"] {
            fs::create_dir_all(shared.join(name).join("scripts"))?;
            let text = format!("---\nname: {name}\ndescription: About {name}\n---\n");
            fs::write(shared.join(name).join("SKILL.md"), text)?;
            fs::write(shared.join(name).join("scripts/run.sh"), "echo")?;
        }
        let claude = home.join(".claude/skills");
        fs::create_dir_all(&claude)?;
        symlink("../../.agents/skills/kept", claude.join("kept"))?;
        symlink(shared.join("unused"), claude.join("unused"))?;
        let lock = home.join(".agents/.skill-lock.json");
        fs::write(
            &lock,
            r#"{"version": 3, "skills": {"Kept": {"source": "a/b"}, "other": {"source": "a/b"}}}"#,
        )?;
        let id = |name: &str| shared.join(name).display().to_string();
        f.change_catalog(|catalog| {
            catalog.copy_deployments = copies;
            catalog.groups.insert("Writing".into());
            let labels = catalog.labels.entry(id("linked")).or_default();
            labels.groups.insert("Writing".into());
        })?;
        let version = || -> Result<Value> { Ok(f.lib.execute(Request::Scan)?["version"].take()) };
        // Claude Code gets a link or copy. Codex reads the shared folder.
        let rows = ["Claude Code", "Codex"].map(
            |harness| json!({"target":{"group":"Writing","harness":harness,"project":null},"action":"enable"}),
        );
        let deploy = |review: Value| -> Result<Value> {
            f.lib.execute(serde_json::from_value(
                json!({"action":"batch","version":version()?,"rows":rows,"review":review}),
            )?)
        };
        deploy(deploy(Value::Null)?["review"].take())?;

        let before = tree(home)?;
        let catalog = f.lib.execute(Request::Scan)?["catalog"].take();
        let clean = |review: Value| -> Result<Value> {
            f.lib.execute(serde_json::from_value(json!({
                "action": "cleanup", "version": version()?, "group": "Shared skills", "review": review,
                "keep": {
                    id("kept"): ["Claude Code", "Gemini CLI"],
                    id("linked"): [],
                    id("unused"): [],
                },
            }))?)
        };
        let plan = clean(Value::Null)?;
        assert_eq!(plan["blocked"], json!([]), "{plan:#}");
        let snap = clean(plan["review"].clone())?;
        let there = |path: &str| fs::read_to_string(home.join(path).join("SKILL.md")).is_ok();
        assert!(there(".agents/skills/other") && !shared.join("kept").exists());
        assert!(there(".claude/skills/kept") && there(".gemini/skills/kept"));
        assert!(fs::symlink_metadata(claude.join("unused")).is_err());
        // The other collection keeps working in both.
        assert!(there(".claude/skills/linked") && there(".codex/skills/linked"));
        let tracked = fs::read_to_string(&lock)?;
        assert!(!tracked.contains("Kept") && tracked.contains("other"));
        let items = snap["inventory"]["items"].as_array().unwrap();
        for name in ["kept", "linked", "unused"] {
            let same = items.iter().filter(|item| item["name"] == name);
            assert_eq!(same.count(), 1, "{name}");
        }
        for path in tree(home)?.values().filter_map(|t| t.strip_prefix("→ ")) {
            assert!(Path::new(path).exists(), "{path}");
        }

        // `npx skills update` writes the same file.
        fs::write(&lock, tracked.replace("a/b", "c/d"))?;
        let id = plan["review"].as_str().unwrap().to_owned();
        let after = f.lib.execute(Request::Restore { id })?;
        let mut now = tree(home)?;
        let both = serde_json::from_str::<Value>(&now[&lock])?;
        assert_eq!(both["skills"]["Kept"]["source"], "a/b");
        assert_eq!(both["skills"]["other"]["source"], "c/d");
        now.insert(lock.clone(), before[&lock].clone());
        assert_eq!(now, before);
        assert_eq!(after["catalog"], catalog);
        assert_eq!(after["assignments"].as_array().unwrap().len(), 2);
    }
    Ok(())
}
