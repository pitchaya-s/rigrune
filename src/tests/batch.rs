use super::*;
fn batch(
    f: &Fixture,
    hosts: &[&str],
    action: &str,
    version: u64,
    review: Option<&str>,
) -> Result<Value> {
    let rows=hosts.iter().map(|h|json!({"target":{"group":"Shared","harness":h,"project":f.project},"action":action})).collect::<Vec<_>>();
    f.lib.execute(serde_json::from_value(
        json!({"action":"batch","version":version,"rows":rows,"review":review}),
    )?)
}

#[test]
fn shared_paths_across_harnesses_use_one_transaction_and_one_outcome() -> Result<()> {
    let f = Fixture::new()?;
    let hosts = ["Codex", "Antigravity", "Claude Code"];
    let plan = batch(&f, &hosts, "enable", 1, None)?;
    assert_eq!(plan["blocked"], json!([]));
    let id = plan["review"].as_str().unwrap();
    let snap = batch(&f, &hosts, "enable", 1, Some(id))?;
    assert_eq!(
        snap["history"]["restore"]["paths"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(snap["assignments"].as_array().unwrap().len(), 3);
    assert!(batch(&f, &hosts, "enable", 1, Some(id)).is_err());
    let outcome = || f.lib.execute(Request::Outcome { id: id.into() });
    assert_eq!(outcome()?["status"], "Applied");
    let version = snap["version"].as_u64().unwrap();
    let off = batch(&f, &hosts, "disable", version, None)?;
    let off_id = off["review"].as_str().unwrap();
    batch(&f, &hosts, "disable", version, Some(off_id))?;
    let shared = f.project.join(".agents/skills/review");
    assert!(!shared.is_symlink());
    f.lib.execute(Request::Restore { id: off_id.into() })?;
    assert!(shared.is_symlink());
    f.lib.execute(Request::Restore { id: id.into() })?;
    assert_eq!(outcome()?["status"], "Restored");
    Ok(())
}

#[test]
fn a_blocked_batch_never_applies_the_other_rows() -> Result<()> {
    let f = Fixture::new()?;
    let hosts = ["Codex", "Claude Code"];
    fs::create_dir_all(f.project.join(".claude/skills/review"))?;
    let plan = batch(&f, &hosts, "enable", 1, None)?;
    assert_ne!(plan["blocked"], json!([]));
    assert!(batch(&f, &hosts, "enable", 1, plan["review"].as_str()).is_err());
    assert!(!f.project.join(".agents").exists());
    Ok(())
}

#[test]
fn copies_are_shared_until_the_last_assignment_is_disabled() -> Result<()> {
    let f = Fixture::new()?;
    f.change_catalog(|c| c.copy_deployments = true)?;
    let hosts = ["Codex", "Antigravity"];
    let plan = batch(&f, &hosts, "enable", 2, None)?;
    let snap = batch(&f, &hosts, "enable", 2, plan["review"].as_str())?;
    let version = snap["version"].as_u64().unwrap();
    let path = f.project.join(".agents/skills/review");
    assert!(path.is_dir() && !path.is_symlink());
    let off = batch(&f, &hosts, "disable", version, None)?;
    batch(&f, &hosts, "disable", version, off["review"].as_str())?;
    assert!(!path.exists());
    f.lib.execute(Request::Restore {
        id: off["review"].as_str().unwrap().into(),
    })?;
    assert!(path.is_dir() && !path.is_symlink());
    Ok(())
}
