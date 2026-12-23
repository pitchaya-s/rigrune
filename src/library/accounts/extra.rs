use super::*;

const SETTINGS: &str = if crate::system::MACOS {
    "Library/Application Support/Cursor/User/globalStorage"
} else {
    ".config/Cursor/User/globalStorage"
};

// Never forward CLI output, arbitrary config values, labels, or secrets.
fn cursor(home: &Path) -> Result<Value> {
    let path = home.join(SETTINGS).join("state.vscdb");
    ensure!(
        path.is_file() && !path.is_symlink(),
        "No local editor state"
    );
    let db =
        rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let email: String = db.query_row(
        "SELECT value FROM ItemTable WHERE key='cursorAuth/cachedEmail'",
        [],
        |r| r.get(0),
    )?;
    ensure!(email.contains('@') && email.len() <= 254, "No saved email");
    Ok(json!({"name":email,"method":"Saved editor account"}))
}

pub(super) fn status(home: &Path, name: &str) -> Result<Value> {
    match name {
        "cursor-agent" => cursor(home),
        "grok" => Ok(json!({"saved":home.join(".grok/auth.json").is_file()})),
        _ => bail!("No adapter"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editor_metadata_only_returns_saved_email() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path().join(SETTINGS);
        std::fs::create_dir_all(&dir)?;
        let db = rusqlite::Connection::open(dir.join("state.vscdb"))?;
        db.execute_batch("CREATE TABLE ItemTable(key,value)")?;
        db.execute(
            "INSERT INTO ItemTable VALUES(?1,?2)",
            ["cursorAuth/cachedEmail", "demo@example.test"],
        )?;
        assert_eq!(
            status(tmp.path(), "cursor-agent")?,
            json!({"name":"demo@example.test","method":"Saved editor account"})
        );
        Ok(())
    }
    #[test]
    fn grok_reports_only_whether_a_sign_in_is_saved() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        assert_eq!(status(tmp.path(), "grok")?, json!({"saved":false}));
        std::fs::create_dir(tmp.path().join(".grok"))?;
        std::fs::write(tmp.path().join(".grok/auth.json"), r#"{"token":"hidden"}"#)?;
        assert_eq!(status(tmp.path(), "grok")?, json!({"saved":true}));
        Ok(())
    }
}
