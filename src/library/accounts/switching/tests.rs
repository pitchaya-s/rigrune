use super::*;
use std::os::unix::fs::symlink;

const A: &str = "one@example.test";
const B: &str = "two@example.test";
fn signed(name: &str) -> Value {
    json!({"connected":true,"name":name,"plan":"test"})
}
fn login(name: &str) -> Value {
    json!({"tokens":{"placeholder":name},"auth_mode":"chatgpt"})
}
fn file(live: &Path) -> Storage {
    Storage::File {
        live: live.into(),
        profile: None,
    }
}

#[test]
fn switch_back_preserves_new_login_and_rejects_wrong_identity() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let live = root.join("auth.json");
    let mut s = Session::open(root, "codex", file(&live))?;
    write(&live, &login(A))?;
    s.change(None, || Ok(signed(A)))?;
    assert!(!live.exists());
    write(&live, &login(B))?;
    let read_live = || -> Result<Value> {
        Ok(signed(
            read(&live)?.unwrap()["tokens"]["placeholder"]
                .as_str()
                .unwrap(),
        ))
    };
    assert!(s.change(Some(A), || Ok(signed(B))).is_err());
    assert_eq!(read_live()?, signed(B));
    assert!(s.index.pending.is_none());
    s.change(Some(A), read_live)?;
    assert_eq!(read_live()?, signed(A));
    let mut report = json!({});
    s.index.attach(&mut report);
    assert_eq!(report, json!({"savedAccounts":[{"name":B,"plan":"test"}]}));
    assert!(!fs::read_to_string(s.dir.join("index.json"))?.contains("placeholder"));
    s.change(Some(B), read_live)?;
    assert_eq!(read_live()?, signed(B));
    assert!(Session::open(root, "codex", file(&live)).is_err());
    Ok(())
}

#[test]
fn interrupted_switch_recovers_after_reopening() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let live = root.join("auth.json");
    let mut s = Session::open(root, "codex", file(&live))?;
    write(&live, &login(A))?;
    s.change(None, || Ok(signed(A)))?;
    write(&live, &login(B))?;
    let incoming = s.index.saved[0].clone();
    let outgoing = Entry {
        name: B.into(),
        stamp: s.store.stamp(&s.dir, None)?.unwrap(),
        plan: None,
        profile: Value::Null,
    };
    s.index.pending = Some(Change {
        outgoing: Some(outgoing.clone()),
        incoming: Some(incoming.clone()),
    });
    s.index.save(&s.dir)?;
    s.store.move_login(&s.dir, &id(B), true, &outgoing.stamp)?;
    s.store.move_login(&s.dir, &id(A), false, &incoming.stamp)?;
    drop(s);
    let mut s = Session::open(root, "codex", file(&live))?;
    s.recover()?;
    s.recover()?;
    assert_eq!(read(&live)?, Some(login(B)));
    assert_eq!(read(&s.dir.join(id(A)))?, Some(login(A)));
    Ok(())
}

#[test]
fn claude_profile_tracks_selection_and_keeps_project_settings() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let live = root.join("login");
    let path = root.join("settings");
    let mut s = Session::open(
        root,
        "claude",
        Storage::File {
            live: live.clone(),
            profile: Some(path.clone()),
        },
    )?;
    let setup = |who: &str| -> Result<()> {
        write(
            &path,
            &json!({"oauthAccount":{"emailAddress":who},"projects":{"keep":true},"cachedUsageUtilization":41}),
        )?;
        write(&live, &json!({"claudeAiOauth":{"test":who}}))
    };
    setup(A)?;
    s.change(None, || Ok(signed(A)))?;
    setup(B)?;
    s.change(Some(A), || {
        Ok(signed(
            read(&path)?.unwrap()["oauthAccount"]["emailAddress"]
                .as_str()
                .unwrap(),
        ))
    })?;
    assert_eq!(
        read(&path)?.unwrap(),
        json!({"oauthAccount":{"emailAddress":A},"projects":{"keep":true}})
    );
    assert_eq!(read(&live)?.unwrap()["claudeAiOauth"]["test"], A);
    write(&live, &json!({"claudeAiOauth":{},"mcpOAuth":{"keep":true}}))?;
    assert!(s.change(Some(B), || Ok(signed(A))).is_err());
    assert_eq!(read(&live)?.unwrap()["mcpOAuth"]["keep"], true);
    s.change(Some(B), || {
        Ok(signed(
            read(&path)?.unwrap()["oauthAccount"]["emailAddress"]
                .as_str()
                .unwrap(),
        ))
    })?;
    assert_eq!(read(&live)?.unwrap()["mcpOAuth"]["keep"], true);
    assert_eq!(read(&live)?.unwrap()["claudeAiOauth"]["test"], B);
    assert!(read(&s.dir.join(id(A)))?.unwrap().get("mcpOAuth").is_none());
    Ok(())
}

#[test]
fn rejects_linked_files_and_unknown_logins() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("file");
    let link = tmp.path().join("link");
    write(&path, &login(A))?;
    symlink(&path, &link)?;
    assert!(file(&link).stamp(tmp.path(), None).is_err());
    write(&path, &json!({"OPENAI_API_KEY":"placeholder"}))?;
    assert!(file(&path).stamp(tmp.path(), None).is_err());
    Ok(())
}

#[test]
#[ignore = "requires an isolated Secret Service containing a synthetic rigrune-test-only entry"]
fn isolated_keyring() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let store = Storage::Keyring(keyring::Keyring::new(tmp.path()));
    let mut s = Session::open(tmp.path(), "agy", store)?;
    let original = s.store.stamp(&s.dir, None)?.unwrap();
    s.change(None, || Ok(signed(A)))?;
    assert!(s.store.stamp(&s.dir, None)?.is_none());
    s.change(Some(A), || Ok(signed(A)))?;
    assert_eq!(s.store.stamp(&s.dir, None)?, Some(original));
    Ok(())
}
