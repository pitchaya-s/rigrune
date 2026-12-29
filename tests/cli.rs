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
fn deploying_with_yes_never_replaces_a_version_without_being_told() {
    let r = Rig::new();
    let write = |folder: &str, text: &str| {
        let skill = r.0.path().join(folder);
        fs::create_dir_all(&skill).unwrap();
        let head = "---\nname: panel\ndescription: Panels\n---\n";
        fs::write(skill.join("SKILL.md"), format!("{head}{text}")).unwrap();
    };
    let theirs = r.0.path().join(".codex/skills/panel");
    let read = || fs::read_to_string(theirs.join("SKILL.md")).unwrap();
    write(".claude/skills/panel", "new");
    write(".codex/skills/panel", "old");
    r.run(&["collection", "create", "Core"]);
    // The name alone could be either one.
    let both = r.call(&["collection", "add", "Core", "panel"], "");
    assert!(!both.status.success());
    r.run(&["collection", "add", "Core", "~/.claude/skills/panel"]);

    let deploy = ["deploy", "core", "codex", "--yes"];
    let refused = r.call(&deploy, "");
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("--replace"));
    assert!(read().ends_with("old") && !theirs.is_symlink());

    let done = r.run(&[&deploy[..], &["--replace", "panel"]].concat());
    assert_eq!(done["title"], "Deploy Core to Codex in Home");
    assert!(read().ends_with("new"));
    // Undo asks first, and nobody is there to answer.
    assert!(!r.call(&["undo"], "").status.success());
    assert!(read().ends_with("new"));
    r.run(&["undo", "--yes"]);
    assert!(read().ends_with("old") && !theirs.is_symlink());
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
    r.run(&[
        "collection",
        "create",
        "Dev/Frontend",
        id,
        "--icon",
        "palette",
    ]);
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
#[cfg_attr(target_os = "macos", ignore = "Claude Code uses the Keychain")]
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

#[test]
fn shared_mcp_routes_concurrent_clients_and_reaps_idle_servers() {
    use std::{
        io::{BufRead, BufReader},
        sync::mpsc,
        thread,
        time::Duration,
    };
    use wait_timeout::ChildExt;
    let r = Rig::new();
    let home = r.0.path();
    r.bin("fixture-mcp",r#"
test -z "$PERSONAL_TOKEN" || exit 7
echo "$$" >> "$HOME/starts"
while IFS= read -r line; do
 case "$line" in
  *'"method":"initialize"'*)
    echo '{"jsonrpc":"2.0","id":0,"result":{"protocolVersion":"2025-11-25","serverInfo":{"name":"demo","version":"1"},"capabilities":{"tools":{},"resources":{}}}}';;
  *'"method":"tools/call"'*)
    id=$(echo "$line" | /usr/bin/sed 's/.*"id":\([0-9]*\).*/\1/')
    case "$line" in
      *first*) first=$id;;
      *second*) echo "{\"jsonrpc\":\"2.0\",\"id\":$id,\"result\":{\"text\":\"second\"}}"
                echo "{\"jsonrpc\":\"2.0\",\"id\":$first,\"result\":{\"text\":\"first\"}}";;
      *crash*) exit 3;;
    esac;;
  *'"method":"tools/list"'*)
    id=$(echo "$line" | /usr/bin/sed 's/.*"id":\([0-9]*\).*/\1/')
    echo "{\"jsonrpc\":\"2.0\",\"id\":$id,\"result\":{\"tools\":[]}}";;
 esac
done"#);
    fs::write(
        home.join(".claude.json"),
        r#"{"mcpServers":{"demo":{"command":"fixture-mcp"}}}"#,
    )
    .unwrap();
    let items = r.run(&["mcp", "list"]);
    let id = items[0]["id"].as_str().unwrap();
    r.run(&["collection", "create", "Dev"]);
    r.run(&["collection", "add", "Dev", id]);
    let apply = |args: &[&str]| {
        let plan = r.run(args);
        assert_eq!(plan["blocked"], json!([]));
        r.run(&[args, &["--apply", plan["review"].as_str().unwrap()]].concat());
    };
    apply(&["switch", "Dev", "--harness", "Gemini CLI"]);
    apply(&["mcp", "mode", id, "global", "--idle", "2"]);
    apply(&["switch", "Dev", "--harness", "Cursor"]);
    let config = |file: &str| {
        serde_json::from_slice::<Value>(&fs::read(home.join(file)).unwrap()).unwrap()["mcpServers"]
            ["demo"]
            .clone()
    };
    let gemini = config(".gemini/settings.json");
    let cursor = config(".cursor/mcp.json");
    assert_eq!(gemini["args"][2], cursor["args"][2]);
    let launch = |definition: &Value, cwd: &std::path::Path| {
        let mut p = Command::new(definition["command"].as_str().unwrap())
            .args(
                definition["args"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_str().unwrap()),
            )
            .env_clear()
            .env("HOME", home)
            // Codex adds a folder of its own. The program is still the same.
            .env(
                "PATH",
                std::env::join_paths([cwd.join("own"), home.join(".local/bin")]).unwrap(),
            )
            .current_dir(cwd)
            .env("PERSONAL_TOKEN", "must-stay-private")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (tx, rx) = mpsc::channel();
        let stdout = p.stdout.take().unwrap();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                tx.send(serde_json::from_str::<Value>(&line.unwrap()).unwrap())
                    .unwrap();
            }
        });
        let mut input = p.stdin.take().unwrap();
        let send = move |msg: Value| writeln!(input, "{msg}").unwrap();
        let read = move || rx.recv_timeout(Duration::from_secs(8)).unwrap();
        (p, send, read)
    };
    let (mut a, mut send_a, read_a) = launch(&gemini, home);
    let (mut b, mut send_b, read_b) = launch(&cursor, &home.join(".cursor"));
    let init = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}});
    let ready = json!({"jsonrpc":"2.0","method":"notifications/initialized"});
    send_a(init.clone());
    send_b(init.clone());
    for hello in [read_a(), read_b()] {
        assert_eq!(hello["id"], 1);
        assert_eq!(hello["result"]["capabilities"], json!({"tools":{}}));
    }
    send_a(ready.clone());
    send_b(ready.clone());
    let call = |name: &str| json!({"jsonrpc":"2.0","method":"tools/call","id":"same","params":{"name":name}});
    send_a(call("first"));
    send_a(json!({"jsonrpc":"2.0","method":"tools/list","id":3}));
    assert_eq!(read_a()["id"], 3);
    send_b(call("second"));
    for (reply, text) in [(read_a(), "first"), (read_b(), "second")] {
        assert_eq!(reply["id"], "same");
        assert_eq!(reply["result"]["text"], text);
    }
    let status = r.run(&["mcp", "status"]);
    assert_eq!(status.as_array().unwrap().len(), 1);
    assert_eq!(status[0]["clients"].as_array().unwrap().len(), 2);
    assert_eq!(
        fs::read_to_string(home.join("starts"))
            .unwrap()
            .lines()
            .count(),
        1
    );
    drop(send_a);
    assert!(a.wait().unwrap().success());
    send_b(json!({"jsonrpc":"2.0","method":"tools/list","id":4}));
    assert_eq!(read_b()["id"], 4);
    send_b(call("crash"));
    assert!(b.wait_timeout(Duration::from_secs(5)).unwrap().is_some());
    drop(send_b);
    for _ in 0..30 {
        if r.run(&["mcp", "status"])[0]["error"].is_string() {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    assert!(r.run(&["mcp", "status"])[0]["error"].is_string());
    let (mut c, mut send_c, read_c) = launch(&cursor, home);
    send_c(init.clone());
    assert_eq!(read_c()["id"], 1);
    let status = r.run(&["mcp", "status"]);
    let instance = status[0]["instance"].as_str().unwrap();
    assert_eq!(r.run(&["mcp", "restart", instance])["restarting"], true);
    assert!(c.wait_timeout(Duration::from_secs(5)).unwrap().is_some());
    drop(send_c);
    assert_ne!(r.run(&["mcp", "status"])[0]["pid"], status[0]["pid"]);

    let project = home.join("project");
    let nested = project.join("nested");
    let sub = project.join("src");
    for dir in [&nested, &sub] {
        fs::create_dir_all(dir).unwrap();
    }
    for dir in [&project, &nested] {
        r.run(&["path", "project", dir.to_str().unwrap()]);
    }
    apply(&["mcp", "mode", id, "project", "--idle", "2"]);
    assert!(
        !r.call(&["mcp", "connect", cursor["args"][2].as_str().unwrap()], "")
            .status
            .success()
    );
    let updated = config(".cursor/mcp.json");
    let mut active = vec![];
    for dir in [&sub, &nested, &project] {
        let (p, mut send, read) = launch(&updated, dir);
        send(init.clone());
        assert_eq!(read()["id"], 1);
        active.push((p, send));
    }
    let status = r.run(&["mcp", "status"]);
    for (p, count) in [(&project, 2), (&nested, 1)] {
        let found = status
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["cwd"] == p.to_str().unwrap())
            .unwrap();
        assert_eq!(found["clients"].as_array().unwrap().len(), count);
    }
    for (mut p, send) in active {
        drop(send);
        assert!(p.wait_timeout(Duration::from_secs(5)).unwrap().is_some());
    }
    for _ in 0..50 {
        if r.run(&["mcp", "status"]) == json!([]) {
            return;
        }
        thread::sleep(Duration::from_millis(80));
    }
    panic!("idle worker was not reaped");
}

#[test]
fn consolidate_native_mcp_entries_preserves_names_and_original_files() {
    let r = Rig::new();
    let home = r.0.path();
    let files = [
        (
            ".codex/config.toml",
            "# leave this comment\n[mcp_servers.search]\ncommand = 'lookup'\nargs = ['docs']\n",
        ),
        (
            ".cursor/mcp.json",
            r#"{ "mcpServers": { "alternate": { "command": "lookup", "args": ["docs"] } }, "keep": true }"#,
        ),
        (
            ".gemini/settings.json",
            r#"{"mcpServers":{"search":{"command":"lookup","env":{"TOKEN":"hidden-value"}}}}"#,
        ),
    ];
    for (path, text) in files {
        let file = home.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    let rows = r.run(&["mcp", "list"]);
    assert!(!rows.to_string().contains("hidden-value"));
    let primary = rows
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == "search" && v["program"] == "lookup")
        .unwrap();
    assert_eq!(primary["matches"].as_array().unwrap().len(), 1, "{rows}");
    let id = primary["id"].as_str().unwrap();
    let other = primary["matches"][0].as_str().unwrap();
    let incompatible = primary["conflicts"][0]["id"].as_str().unwrap();
    assert!(
        !r.call(&["mcp", "consolidate", id, incompatible], "")
            .status
            .success()
    );
    let plan = r.run(&["mcp", "consolidate", id, other]);
    assert_eq!(plan["blocked"], json!([]), "{plan}");
    let apply = [
        "mcp",
        "consolidate",
        id,
        other,
        "--apply",
        plan["review"].as_str().unwrap(),
    ];
    let cursor = home.join(files[1].0);
    fs::write(&cursor, files[1].1.replace("docs", "other")).unwrap();
    assert!(!r.call(&apply, "").status.success());
    assert_eq!(
        fs::read_to_string(home.join(files[0].0)).unwrap(),
        files[0].1
    );
    fs::write(&cursor, files[1].1).unwrap();
    r.run(&apply);
    let config = fs::read_to_string(home.join(files[0].0)).unwrap();
    let cursor: Value = serde_json::from_slice(&fs::read(cursor).unwrap()).unwrap();
    let key = cursor["mcpServers"]["alternate"]["args"][2]
        .as_str()
        .unwrap();
    assert!(config.contains(key) && config.contains("connect") && config.contains("search"));
    assert_eq!(cursor["keep"], true);
    let after = r.run(&["mcp", "list"]);
    assert_eq!(after.as_array().unwrap().len(), 2, "{after}");
    let shared = after
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .unwrap();
    assert_eq!(shared["members"].as_object().unwrap().len(), 2);
    assert_eq!(shared["program"], "lookup", "{after}");
    let restore = r.run(&["mcp", "mode", id, "dedicated"]);
    r.run(&[
        "mcp",
        "mode",
        id,
        "dedicated",
        "--apply",
        restore["review"].as_str().unwrap(),
    ]);
    for (path, text) in files {
        assert_eq!(fs::read_to_string(home.join(path)).unwrap(), text);
    }
    assert_eq!(r.run(&["mcp", "list"]), rows);
}

#[test]
fn doctor_requires_a_current_review_and_only_lists_tools() {
    let r = Rig::new();
    let home = r.0.path();
    let path = home.join(".claude.json");
    fs::write(&path, r#"{"mcpServers":{"docs":{"command":"lookup"}}}"#).unwrap();
    let id = format!("mcp:{}#docs", path.display());
    let check = ["mcp", "doctor", &id];
    assert!(r.run(&check)["reason"].as_str().unwrap().contains("PATH"));
    r.bin("lookup",r#"
while read -r request; do
    echo "$request" >> "$HOME/log"
    case "$request" in
        *initialize\"*) echo '{"jsonrpc":"2.0","id":0,"result":{"protocolVersion":"2025-11-25","serverInfo":{},"capabilities":{"tools":{}}}}';;
        *cursor*) echo '{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"read"}]}}';;
        *tools/list*) echo '{"jsonrpc":"2.0","id":1,"result":{"tools":[{"name":"search"}],"nextCursor":"second"}}';;
    esac
done"#);
    let preview = r.run(&check);
    let run = [
        "mcp",
        "doctor",
        &id,
        "--test",
        preview["review"].as_str().unwrap(),
    ];
    let log = home.join("log");
    assert!(!log.exists());
    assert_eq!(r.run(&run)["tools"], json!(["read", "search"]));
    let messages = fs::read_to_string(&log).unwrap();
    assert_eq!(messages.lines().count(), 4);
    assert!(!messages.contains("tools/call"));
    // What it wrote says why it failed, without its secrets.
    let key = ["ghp", "a8Kd03mQz7La8Kd03mQz7La8Kd03mQz7L"].join("_");
    r.bin(
        "lookup",
        &format!("echo 'cannot open notes.db' >&2; echo 'sent {key}' >&2; exit 4"),
    );
    assert!(!r.call(&run, "").status.success());
    let second = r.run(&check);
    let failed = r.call(
        &[
            "mcp",
            "doctor",
            &id,
            "--test",
            second["review"].as_str().unwrap(),
        ],
        "",
    );
    assert!(!failed.status.success());
    let error = String::from_utf8_lossy(&failed.stderr);
    assert!(
        error.contains("exit code 4 while it was starting") && !error.contains(&key),
        "{error}"
    );
    assert!(
        error.contains("cannot open notes.db\nsent [hidden]"),
        "{error}"
    );
    // Deploying it warns first, and a server that's already there isn't tried.
    r.run(&["collection", "create", "Tools"]);
    r.run(&["collection", "add", "Tools", &id]);
    let deploy = |harness, more| {
        let out = r.call(&["deploy", "Tools", harness, more, "--yes"], "");
        let told = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(out.status.success(), "{told}");
        told
    };
    let told = deploy("codex", "--replace=all");
    assert!(told.contains("cannot open notes.db"), "{told}");
    assert!(
        fs::read_to_string(home.join(".codex/config.toml"))
            .unwrap()
            .contains("lookup")
    );
    assert_eq!(deploy("codex", "--update"), "");
    assert_eq!(deploy("cursor", "--no-test"), "");
}

#[cfg(feature = "desktop")]
#[test]
fn launcher_is_idempotent_and_respects_custom_entries() {
    let r = Rig::new();
    let root = r.0.path().join(".local/share");
    let file = root.join("applications/rigrune.desktop");
    let icons = root.join("rigrune/icons");
    // From an earlier version. Desktops would keep showing it.
    fs::create_dir_all(&icons).unwrap();
    fs::write(icons.join("rigrune.png"), "old").unwrap();
    let args = ["install-launcher"];
    let result = r.run(&args);
    assert_eq!(result["launcher"], json!(file));
    let text = fs::read_to_string(&file).unwrap();
    let icon = text.lines().find_map(|l| l.strip_prefix("Icon=")).unwrap();
    let left = fs::read_dir(&icons).unwrap().map(|f| f.unwrap().path());
    assert_eq!(left.collect::<Vec<_>>(), [std::path::Path::new(icon)]);
    assert_ne!(icon, icons.join("rigrune.png").to_str().unwrap());
    let modified = fs::metadata(&file).unwrap().modified().unwrap();
    assert_eq!(r.run(&args), result);
    assert_eq!(fs::metadata(&file).unwrap().modified().unwrap(), modified);

    let custom = "[Desktop Entry]\nName=Custom\n";
    fs::write(&file, custom).unwrap();
    assert!(!r.call(&args, "").status.success());
    assert_eq!(fs::read_to_string(file).unwrap(), custom);
}

#[test]
fn collection_icons_follow_renames_and_reset_independently() {
    let r = Rig::new();
    r.run(&["collection", "create", "Work/Docs"]);
    r.run(&["collection", "icon", "Work/Docs", "lucide:telescope"]);
    r.run(&["collection", "color", "Work/Docs", "#335577"]);
    r.run(&["collection", "rename", "Work", "Team"]);
    let report = r.run(&["catalog"]);
    assert_eq!(
        report["catalog"]["folder_icons"],
        json!({"Team/Docs":"lucide:telescope"})
    );
    r.run(&["collection", "icon", "Team/Docs"]);
    let report = r.run(&["catalog"]);
    assert!(report["catalog"].get("folder_icons").is_none());
    assert_eq!(report["catalog"]["folder_colors"]["Team/Docs"], "#335577");
    r.run(&["collection", "icon", "Team/Docs", "react"]);
    r.run(&["collection", "delete", "Team/Docs"]);
    assert!(r.run(&["catalog"])["catalog"].get("folder_icons").is_none());
}

#[test]
fn collections_keep_their_pin_and_place_in_a_folder() {
    let r = Rig::new();
    for name in ["Rust", "Python", "Notes"] {
        r.run(&["collection", "create", name]);
    }
    r.run(&["collection", "pin", "Rust", "Notes"]);
    r.run(&["collection", "move", "Rust", "Python", "--to", "Code"]);
    let catalog = &r.run(&["catalog"])["catalog"];
    assert_eq!(
        catalog["groups"],
        json!(["Code", "Code/Python", "Code/Rust", "Notes"])
    );
    assert_eq!(catalog["pinned"], json!(["Code/Rust", "Notes"]));
    // One in a folder also goes by its own name.
    r.run(&["collection", "move", "rust"]);
    r.run(&["collection", "unpin", "Notes"]);
    assert_eq!(r.run(&["catalog"])["catalog"]["pinned"], json!(["Rust"]));
    r.run(&["collection", "delete", "Rust"]);
    let catalog = &r.run(&["catalog"])["catalog"];
    assert!(catalog.get("pinned").is_none());
    let into_itself = ["collection", "move", "Code", "--to", "Code/Python"];
    assert!(!r.call(&into_itself, "").status.success());
}

#[test]
fn time_limit_stops_a_command_and_what_it_started() {
    use std::time::{Duration, Instant};
    let r = Rig::new();
    let limit = |script: &str| {
        let out = r.call(&["limit", "1", "1", "--", "/bin/sh", "-c", script], "hello");
        (out.status.code(), String::from_utf8(out.stdout).unwrap())
    };
    assert_eq!(
        limit("read -r x; echo $x; exit 3"),
        (Some(3), "hello\n".into())
    );
    // Reading the output ends only when every process that holds it has.
    let start = Instant::now();
    assert_eq!(limit("/bin/sleep 30 & /bin/sleep 30").0, Some(124));
    assert_eq!(limit("trap '' TERM; /bin/sleep 30 & wait").0, None);
    assert!(start.elapsed() < Duration::from_secs(10));
}
