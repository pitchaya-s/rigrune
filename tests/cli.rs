use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    os::unix::fs::PermissionsExt,
    process::{Command, Output, Stdio},
};

struct Rig(tempfile::TempDir);
impl Rig {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }
    fn bin(&self, name: &str, script: &str) {
        let path = self.0.path().join(".local/bin").join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    fn call(&self, args: &[&str], input: &str) -> Output {
        let mut p = Command::new(env!("CARGO_BIN_EXE_rigrune"))
            .env_clear()
            .env("HOME", self.0.path())
            .env("PATH", self.0.path().join(".local/bin"))
            .args(args)
            .arg("--json")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        p.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        p.wait_with_output().unwrap()
    }
    fn send(&self, args: &[&str], input: &str) -> Value {
        let out = self.call(args, input);
        assert!(
            out.status.success(),
            "{args:?} {}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    }
    fn run(&self, args: &[&str]) -> Value {
        self.send(args, "")
    }
}

#[test]
fn cli_login_and_terminal_actions() {
    let r = Rig::new();
    r.bin("claude",r#"
case "$*" in
  "auth login") echo https://claude.ai/oauth/authorize?fixture; read -r code; [ "$code" = 'fixture#state' ] || exit 2; echo ok > "$HOME/login";;
  "auth logout") echo ok > "$HOME/logout";;
  *) exit 3;;
esac"#);
    let result = r.call(&["account", "login", "claude"], "fixture#state\n");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(!String::from_utf8_lossy(&result.stderr).contains("fixture#state"));
    assert!(!String::from_utf8_lossy(&result.stdout).contains("fixture#state"));
    assert!(r.0.path().join("login").exists());
    assert!(
        r.call(&["account", "logout", "Claude Code"], "")
            .status
            .success()
    );
    assert!(r.0.path().join("logout").exists());
    r.bin("opencode", r#"[ "$*" = 'auth login --provider google' ]"#);
    assert!(
        r.call(
            &["account", "login", "opencode", "--provider", "google"],
            ""
        )
        .status
        .success()
    );
    assert!(
        !r.call(
            &["account", "login", "opencode", "--provider", "--other"],
            ""
        )
        .status
        .success()
    );
}
#[test]
fn detached_device_code_can_be_cancelled() {
    let r = Rig::new();
    r.bin(
        "codex",
        r#"[ "$*" = "login --device-auth" ] || exit 1
echo https://auth.openai.com/codex/device >&2
echo ABCD-12345 >&2
read -r wait"#,
    );
    let start = r.run(&["account", "login", "codex", "--detach"]);
    let id = start["session"].as_str().unwrap();
    for _ in 0..10 {
        let step = r.run(&["account", "poll", "codex", id]);
        if step["state"] == "starting" {
            continue;
        }
        assert_eq!(step["deviceCode"], "ABCD-12345");
        assert_eq!(
            r.run(&["account", "cancel", "codex", id])["state"],
            "cancelled"
        );
        return;
    }
    panic!("No login prompt");
}

#[test]
fn cli_uses_gui_preferences_and_requires_upgrade_confirmation() {
    let r = Rig::new();
    r.bin(
        "kiro-cli",
        r#"case "$*" in
    --version) if [ -e "$HOME/upgraded" ];then echo 2.0.0;else echo 1.2.0;fi;;
    "update --check") echo 'Update available: 1.2.0 → 2.0.0';;
    update) echo ok > "$HOME/upgraded";;
    *) exit 1;;
    esac"#,
    );
    r.run(&["harness", "disable", "kiro"]);
    assert_eq!(r.run(&["versions"])["versions"], json!([]));
    assert_eq!(
        r.send(&["request"], r#"{"action":"preferences"}"#)["deploy:hidden-harnesses"],
        json!(["Kiro"])
    );
    r.send(
        &["request"],
        r#"{"action":"setpreferences","changes":{"deploy:hidden-harnesses":[]}}"#,
    );
    assert_eq!(
        r.run(&["versions", "--check"])["versions"][0]["latest"],
        "2.0.0"
    );
    assert!(!r.call(&["upgrade", "kiro"], "").status.success());
    assert!(!r.0.path().join("upgraded").exists());
    assert_eq!(r.run(&["upgrade", "kiro", "--yes"])["version"], "2.0.0");
    r.run(&["budget", "set", "100", "--threshold", "70"]);
    let usage = r.run(&["usage", "kiro", "--month", "--by", "model"]);
    assert_eq!(usage["budget"], 100.0);
    assert_eq!(usage["threshold"], 70.0);
    assert!(
        !r.call(&["budget", "set", "10", "--threshold", "101"], "")
            .status
            .success()
    );
    assert_eq!(r.run(&["budget", "show"])["budget"], 100.0);
}

#[test]
fn resources_catalog_and_reviewed_mutations() {
    let r = Rig::new();
    let skill = r.0.path().join(".kiro/skills/panel");
    fs::create_dir_all(&skill).unwrap();
    fs::write(
        skill.join("SKILL.md"),
        "---\nname: panel\ndescription: react testing\n---\nTest",
    )
    .unwrap();
    let items = r.run(&["list", "panel"]);
    let id = items["items"][0]["id"].as_str().unwrap();
    r.run(&["collection", "create", "Dev/Frontend"]);
    r.run(&["collection", "add", "Dev/Frontend", id]);
    r.run(&["label", id, "--tag", "ui", "--favorite", "true"]);
    let matches = r.run(&["list", "#ui", "--group", "Dev", "--favorites"]);
    assert_eq!(matches["items"][0]["id"], id);
    let commands = r.0.path().join(".claude/commands");
    fs::create_dir_all(&commands).unwrap();
    fs::write(commands.join("fix.md"), "Fix the failing test.").unwrap();
    r.run(&["filter", "Mixed", "--kind", "Skill,Command"]);
    let kinds = |args: &[&str]| -> Vec<String> {
        let list = r.run(args);
        let items = list["items"].as_array().unwrap();
        let mut kinds: Vec<_> = items.iter().map(|i| i["kind"].to_string()).collect();
        kinds.sort();
        kinds
    };
    assert_eq!(
        kinds(&["list", "--filter", "Mixed"]),
        ["\"Command\"", "\"Skill\""]
    );
    assert_eq!(kinds(&["list", "--kind", "command"]), ["\"Command\""]);
    let package = r.run(&["export", id]);
    assert!(package["skills"]["panel"].is_object());
    assert!(
        !r.call(
            &["save", "--version", "0"],
            &r.run(&["catalog"])["catalog"].to_string()
        )
        .status
        .success()
    );
    let review = r.run(&["switch", "Dev", "--harness", "Claude Code"]);
    assert!(review["review"].is_string());
    assert!(!r.0.path().join(".claude/skills/panel").exists());
    assert!(
        !r.call(
            &[
                "switch",
                "Dev",
                "--harness",
                "Claude Code",
                "--apply",
                "stale"
            ],
            ""
        )
        .status
        .success()
    );
}

#[test]
fn saved_account_switch_is_shared_with_the_gui_dispatcher() {
    let r = Rig::new();
    let dir = r.0.path().join(".claude");
    fs::create_dir_all(&dir).unwrap();
    let creds = dir.join(".credentials.json");
    let profile = r.0.path().join(".claude.json");
    fs::write(&creds, r#"{"claudeAiOauth":{"fixture":"first"}}"#).unwrap();
    fs::set_permissions(&creds, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(
        &profile,
        r#"{"oauthAccount":{"emailAddress":"first@example.test"}}"#,
    )
    .unwrap();
    r.bin(
        "claude",
        r#"
case "$*" in
 "auth status --json")
  case "$(/bin/cat "$HOME/.claude.json")" in
   *first@example.test*) echo '{"loggedIn":true,"email":"first@example.test"}';;
   *second@example.test*) echo '{"loggedIn":true,"email":"second@example.test"}';;
   *) echo '{"loggedIn":false}';;
  esac;;
 "auth login")
  echo https://claude.ai/oauth/authorize?demo
  read -r code
  [ "$code" = "accept" ] || exit 3
  umask 077
  echo '{"claudeAiOauth":{"fixture":"second"}}' > "$HOME/.claude/.credentials.json"
  echo '{"oauthAccount":{"emailAddress":"second@example.test"}}' > "$HOME/.claude.json";;
 *) exit 1;;
esac"#,
    );
    r.send(
        &["account", "login", "claude", "--save-current"],
        "accept\n",
    );
    assert!(
        fs::read_to_string(&profile)
            .unwrap()
            .contains("second@example.test")
    );
    r.run(&["account", "switch", "claude", "first@example.test"]);
    assert!(fs::read_to_string(&creds).unwrap().contains("first"));
    let active = r.send(
        &["request"],
        r#"{"action":"accountaction","operation":"identity","provider":"Claude Code"}"#,
    );
    assert_eq!(active["name"], "first@example.test");
    r.run(&["account", "label", "claude", "first@example.test", "Work"]);
    let report = r.run(&["accounts", "claude", "--identities", "--search", "Work"]);
    assert_eq!(report["accounts"][0]["label"], "Work");
    let saved = r.run(&["accounts", "claude", "--status", "saved"]);
    assert_eq!(saved["accounts"][0]["name"], "second@example.test");
}

#[test]
fn pairing_codes_and_addresses_are_checked_before_connecting() {
    let r = Rig::new();
    assert_eq!(r.run(&["pair", "--list"]), json!([]));
    for (args, message) in [
        (
            &["machine", "pair", "RR1-nonsense"][..],
            "isn't a complete pairing code",
        ),
        (
            &["machine", "pair", "ssh dev@lab"][..],
            "isn't a complete pairing code",
        ),
        (
            &["machine", "add", "dev@-oProxyCommand=x"][..],
            "Enter an address like",
        ),
        (
            &["machine", "add", "dev@lab:http"][..],
            "Enter an address like",
        ),
        (
            &["pair", "--revoke", "0123456789abcdef"][..],
            "No pairing with ID",
        ),
    ] {
        let out = r.call(args, "");
        assert!(!out.status.success(), "{args:?}");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains(message), "{args:?}: {stderr}");
    }
    assert_eq!(r.run(&["machines"]), json!([]));
    assert!(!r.0.path().join(".ssh").exists());
}

#[test]
fn hook_run_translates_between_dialects() {
    let r = Rig::new();
    let hook = |from: &str, input: &str, script: &str| {
        let mut p = Command::new(env!("CARGO_BIN_EXE_rigrune"))
            .env_clear()
            .env("HOME", r.0.path())
            .args([
                "hook", "run", "--from", from, "--to", "claude", "--", script,
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        p.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        p.wait_with_output().unwrap()
    };
    // A Claude Code script sees Claude Code's names from Gemini CLI, and
    // Gemini CLI reads its answer.
    let script = r#"cat >&2; printf '%s' '{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"No deletes"}}'"#;
    let input = json!({"session_id":"s","cwd":r.0.path(),"hook_event_name":"BeforeTool","tool_name":"run_shell_command","tool_input":{"command":"rm -rf build"}});
    let out = hook("gemini", &input.to_string(), script);
    assert!(out.status.success());
    let seen: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(
        (seen["hook_event_name"].as_str(), seen["tool_name"].as_str()),
        (Some("PreToolUse"), Some("Bash"))
    );
    let answer: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(answer, json!({"decision":"deny","reason":"No deletes"}));
    // Antigravity has no blocking exit code, so exit 2 becomes a decision.
    let input = json!({"conversationId":"c","hookEventName":"PreToolUse","toolCall":{"name":"run_command","args":{"command":"ls"}}});
    let out = hook(
        "antigravity",
        &input.to_string(),
        "echo 'Not here' >&2; exit 2",
    );
    assert!(out.status.success());
    let answer: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(answer, json!({"decision":"deny","reason":"Not here"}));
    // Claude Code's project folder is set for scripts that expect it.
    let input = json!({"hook_event_name":"Stop","cwd":r.0.path()});
    let out = hook(
        "grok",
        &input.to_string(),
        "printf %s \"$CLAUDE_PROJECT_DIR\"",
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        r.0.path().to_string_lossy()
    );
}
