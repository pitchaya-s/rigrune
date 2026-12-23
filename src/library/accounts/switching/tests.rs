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
    assert_eq!(
        report,
        json!({"savedAccounts":[{"name":B,"plan":"test","storage":"file"}]})
    );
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
        sealed: None,
    };
    s.index.pending = Some(Change {
        outgoing: Some(outgoing.clone()),
        incoming: Some(incoming.clone()),
    });
    s.index.save(&s.dir)?;
    s.store.move_login(&s.dir, &id(B), true, &outgoing.stamp)?;
    s.store.move_login(&s.dir, &id(A), false, &incoming.stamp)?;
    // A process that another thread starts holds a copy of the lock for a moment.
    let _copy = s.lock.try_clone()?;
    drop(s);
    let mut s = Session::open(root, "codex", file(&live))?;
    s.recover()?;
    s.recover()?;
    assert_eq!(read(&live)?, Some(login(B)));
    assert_eq!(read(&s.dir.join(id(A)))?, Some(login(A)));
    Ok(())
}

#[test]
#[cfg_attr(target_os = "macos", ignore = "Claude Code uses the Keychain")]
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

#[test]
fn saved_sign_ins_move_into_the_keyring_and_back() -> Result<()> {
    *vault::MEMORY.lock().unwrap() = Some(Default::default());
    let keyring = || vault::MEMORY.lock().unwrap().as_ref().map(|m| m.len());
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let live = root.join("auth.json");
    let mut s = Session::open(root, "codex", file(&live))?;
    let read_live = || -> Result<Value> {
        Ok(signed(
            read(&live)?.unwrap()["tokens"]["placeholder"]
                .as_str()
                .unwrap(),
        ))
    };
    write(&live, &login(A))?;
    s.change(None, || Ok(signed(A)))?;
    let slot_a = s.dir.join(id(A));
    assert!(slot_a.exists());
    s.seal();
    assert!(!slot_a.exists());
    assert_eq!(keyring(), Some(1));
    let mut report = json!({});
    s.index.attach(&mut report);
    assert_eq!(report["savedAccounts"][0]["storage"], "keyring");
    assert!(!fs::read_to_string(s.dir.join("index.json"))?.contains("placeholder"));

    // Activating A brings it back for the switch, then B is sealed in turn.
    write(&live, &login(B))?;
    s.unseal(A)?;
    assert!(slot_a.exists() && keyring() == Some(0));
    s.change(Some(A), read_live)?;
    s.seal();
    assert_eq!(read(&live)?, Some(login(A)));
    assert!(!s.dir.join(id(B)).exists());
    assert_eq!(keyring(), Some(1));

    // An interrupted unseal leaves an identical file. Sealing removes it.
    let secret = vault::Vault::Memory.load("codex", &id(B))?.unwrap();
    fs::write(s.dir.join(id(B)), &*secret)?;
    fs::set_permissions(
        s.dir.join(id(B)),
        std::os::unix::fs::PermissionsExt::from_mode(0o600),
    )?;
    s.seal();
    assert!(!s.dir.join(id(B)).exists());

    // Without a keyring the saved sign-in cannot be reached, and nothing moves.
    *vault::MEMORY.lock().unwrap() = None;
    let error = s.unseal(B).unwrap_err().to_string();
    assert!(error.contains("keyring"), "{error}");
    assert_eq!(read(&live)?, Some(login(A)));
    // Parking still works, and the sign-in stays in its private file.
    s.change(None, || Ok(signed(A)))?;
    s.seal();
    assert!(slot_a.exists());
    let mut report = json!({});
    s.index.attach(&mut report);
    let saved = report["savedAccounts"].as_array().unwrap();
    assert!(
        saved
            .iter()
            .any(|a| a["name"] == A && a["storage"] == "file")
    );
    Ok(())
}
