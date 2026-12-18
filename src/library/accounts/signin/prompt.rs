use super::*;

// Only expose a provider's authorization page and, for device flows, the
// human-readable challenge. Never forward transcripts, redirects or tokens.
pub(crate) fn allowed(tool: &str, url: &str) -> bool {
    let base = url.split(['?', '#']).next().unwrap_or("");
    match tool {
        "claude" => matches!(
            base,
            "https://claude.ai/oauth/authorize"
                | "https://console.anthropic.com/oauth/authorize"
                | "https://platform.claude.com/oauth/authorize"
        ),
        "agy" => matches!(
            base,
            "https://accounts.google.com/o/oauth2/auth"
                | "https://accounts.google.com/o/oauth2/v2/auth"
        ),
        "codex" => base == "https://auth.openai.com/codex/device",
        "copilot" => base == "https://github.com/login/device",
        "kiro-cli" => matches!(
            base.trim_end_matches('/'),
            "https://view.awsapps.com/start"
                | "https://device.sso.us-east-1.amazonaws.com"
                | "https://kiro.dev/signin"
        ),
        _ => false,
    }
}
pub(super) fn manual(tool: &str) -> bool {
    matches!(tool, "agy" | "claude")
}

fn device_code(s: &str) -> bool {
    s.split_once('-').is_some_and(|(a, b)| {
        a.len() == 4
            && (4..=5).contains(&b.len())
            && a.bytes()
                .chain(b.bytes())
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
    })
}

pub(super) fn parse(tool: &str, bytes: &[u8]) -> Option<Value> {
    let raw = std::str::from_utf8(bytes).ok()?;
    // Some CLIs emit SGR and cursor escapes even in a pipe.
    let mut chars = raw.chars();
    let mut clean = String::new();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.next() == Some('[') {
            chars.find(|c| ('@'..='~').contains(c))?;
        } else {
            clean.push(c);
        }
    }
    // A URL can span several pipe reads. Wait for the line terminator.
    let (lines, _) = clean.rsplit_once(['\r', '\n'])?;
    let url = lines
        .split_whitespace()
        .find(|s| s.len() <= 8192 && allowed(tool, s))?;
    if manual(tool) {
        return Some(json!({"state":"prompt","url":url,"manual":true}));
    }
    let code = lines
        .split_whitespace()
        .map(|s| s.trim_end_matches(['.', ',']))
        .find(|s| device_code(s))?;
    Some(json!({"state":"prompt","url":url,"deviceCode":code}))
}

#[test]
fn only_known_prompts_cross_the_boundary() {
    assert!(parse("agy", b"https://accounts.google.com.evil/o/oauth2/auth\n").is_none());
    assert!(parse("claude", b"https://claude.ai/oauth/authorize?partial").is_none());
    assert!(parse("copilot", b"https://github.com/login/device\nsecret\n").is_none());
    let p = parse(
        "codex",
        b"\x1b[94mhttps://auth.openai.com/codex/device\x1b[0m\nAB12-345CD\nprivate text\n",
    )
    .unwrap();
    assert_eq!(p["deviceCode"], "AB12-345CD");
    assert!(!p.to_string().contains("private"));
    assert_eq!(parse("kiro-cli",b"Code: ABCD-1234\nOpen this URL: https://view.awsapps.com/start/#/device?user_code=ABCD-1234\n").unwrap()["deviceCode"],"ABCD-1234");
}
