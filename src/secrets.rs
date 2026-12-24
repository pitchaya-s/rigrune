//! Finds secrets in text: values RigRune knows are secret, the token formats
//! of common services, `name=value` pairs and strings that look random.
//! `Filter` takes them out of what a program wrote. `take_out` does it for files
//! someone shares, where it leaves alone what only might be a secret.
use crate::mcp::names_secret;
use std::{collections::BTreeSet, ops::Range};

pub const HIDDEN: &str = "[hidden]";
const KEY: &str = "private key";
const VALUE: &str = "a password, key or token";
const RANDOM: &str = "a random string";

/// Prefixes of tokens, with the fewest characters that follow one. After
/// the rules of gitleaks.
const TOKENS: [(&str, usize, &str); 36] = [
    ("sk-", 20, "API key"),
    ("sk_live_", 16, "Stripe key"),
    ("sk_test_", 16, "Stripe key"),
    ("rk_live_", 16, "Stripe key"),
    ("whsec_", 24, "webhook secret"),
    ("ghp_", 30, "GitHub token"),
    ("gho_", 30, "GitHub token"),
    ("ghu_", 30, "GitHub token"),
    ("ghs_", 30, "GitHub token"),
    ("ghr_", 30, "GitHub token"),
    ("github_pat_", 30, "GitHub token"),
    ("glpat-", 16, "GitLab token"),
    ("xoxb-", 16, "Slack token"),
    ("xoxp-", 16, "Slack token"),
    ("xoxa-", 16, "Slack token"),
    ("xoxr-", 16, "Slack token"),
    ("xoxs-", 16, "Slack token"),
    ("xapp-", 16, "Slack token"),
    ("AIza", 30, "Google API key"),
    ("ya29.", 20, "Google token"),
    ("npm_", 30, "npm token"),
    ("pypi-", 40, "PyPI token"),
    ("hf_", 30, "Hugging Face token"),
    ("gsk_", 30, "Groq key"),
    ("xai-", 30, "xAI key"),
    ("tvly-", 20, "Tavily key"),
    ("ctx7sk-", 16, "Context7 key"),
    ("lin_api_", 30, "Linear key"),
    ("ntn_", 30, "Notion token"),
    ("figd_", 30, "Figma token"),
    ("dop_v1_", 40, "DigitalOcean token"),
    ("sbp_", 30, "Supabase token"),
    ("shpat_", 30, "Shopify token"),
    ("SG.", 40, "SendGrid key"),
    ("AGE-SECRET-KEY-1", 40, "age key"),
    ("eyJ", 40, "signed token"),
];

type Found = (Range<usize>, &'static str);

/// Text without secrets, for showing what a program wrote.
#[derive(Default)]
pub struct Filter {
    known: BTreeSet<String>,
}

impl Filter {
    /// Always hide this value, unless it's plainly not a secret.
    pub fn learn(&mut self, name: &str, value: &str) {
        let value = value.trim();
        let place = value.starts_with(['/', '~', '.']) || value.starts_with("http://localhost");
        let open = crate::mcp::harmless(name, value) || place && !private(name);
        if value.len() >= 4 && !open {
            self.known.insert(value.to_owned());
            // As it reads in an address.
            let part = percent_encoding::NON_ALPHANUMERIC;
            self.known
                .insert(percent_encoding::utf8_percent_encode(value, part).to_string());
            // A header holds a scheme before its token.
            if let Some((_, token)) = value.split_once(' ')
                && token.len() >= 8
            {
                self.known.insert(token.to_owned());
            }
        }
    }

    pub fn hide(&self, text: &str) -> String {
        let mut found = vec![];
        for value in &self.known {
            found.extend(
                text.match_indices(value)
                    .map(|(at, _)| at..at + value.len()),
            );
        }
        found.extend(scan(text, true).into_iter().map(|(range, _)| range));
        cover(text, found.into_iter())
    }
}

/// Take what looks like a secret out of a file someone shares. Says on which
/// lines, and what each one looks like.
pub fn take_out(text: &str) -> (String, Vec<(usize, &'static str)>) {
    let mut lines: Vec<(usize, &'static str)> = vec![];
    let found = scan(text, false);
    for (range, what) in &found {
        let line = 1 + text[..range.start].matches('\n').count();
        if !lines.iter().any(|(at, _)| *at == line) {
            lines.push((line, what));
        }
    }
    lines.sort_unstable();
    (
        cover(text, found.into_iter().map(|(range, _)| range)),
        lines,
    )
}

fn cover(text: &str, found: impl Iterator<Item = Range<usize>>) -> String {
    let mut found = found.collect::<Vec<_>>();
    found.sort_by_key(|range| (range.start, range.end));
    let (mut out, mut at) = (String::new(), 0);
    for range in found {
        if range.end <= at {
            continue;
        }
        if range.start >= at {
            out += &text[at..range.start];
            out += HIDDEN;
        }
        at = range.end;
    }
    out + &text[at..]
}

fn private(name: &str) -> bool {
    let name = name.to_lowercase().replace('-', "_");
    names_secret(&name)
        || ["apikey", "passwd", "credential", "cookie", "private_key"]
            .iter()
            .any(|word| name.contains(word))
        || name.ends_with("_key")
        || ["pwd", "auth", "bearer", "dsn"].contains(&&*name)
}

/// `all` also takes what only might be a secret.
fn scan(text: &str, all: bool) -> Vec<Found> {
    let mut found = vec![];
    keys(text, &mut found);
    sites(text, all, &mut found);
    named(text, all, &mut found);
    schemes(text, all, &mut found);
    tokens(text, all, &mut found);
    if all {
        random(text, &mut found);
    }
    found
}

/// Whole private keys, or as much of one as there is.
fn keys(text: &str, found: &mut Vec<Found>) {
    let mut at = 0;
    while let Some(start) = text[at..].find("-----BEGIN ").map(|i| at + i) {
        let head = text[start..].lines().next().unwrap_or_default();
        at = start + head.len();
        if !head.contains("PRIVATE KEY") {
            continue;
        }
        let rest = &text[at..];
        let end = rest.find("-----END ").map_or(rest.len(), |i| {
            i + rest[i..].find('\n').unwrap_or(rest.len() - i)
        });
        at += end;
        // A document can name the header without a key after it.
        let body = |b: u8| b.is_ascii_alphanumeric() || b"+/=".contains(&b);
        if runs(&rest[..end], body)
            .iter()
            .any(|(_, run)| run.len() >= 40)
        {
            found.push((start..at, KEY));
        }
    }
}

/// `https://user:password@host`
fn sites(text: &str, all: bool, found: &mut Vec<Found>) {
    for (i, _) in text.match_indices("://") {
        let start = i + 3;
        let rest = &text[start..];
        let end = rest
            .find(|c: char| c.is_whitespace() || "/\"'`<>?#".contains(c))
            .unwrap_or(rest.len());
        let Some(at) = rest[..end].rfind('@') else {
            continue;
        };
        let password = rest[..at].split_once(':').map_or("", |(_, p)| p);
        if all || password.len() >= 8 && !sample(password) && !reference(password) {
            found.push((start..start + at, "a password in an address"));
        }
    }
}

/// Values with a name that says they are secret, as in `API_KEY=…`,
/// `"token": "…"` and `--token …`.
fn named(text: &str, all: bool, found: &mut Vec<Found>) {
    let bytes = text.as_bytes();
    let part = |b: &u8| b.is_ascii_alphanumeric() || b"_-".contains(b);
    for (i, separator) in bytes.iter().enumerate() {
        if !b"=: ".contains(separator) {
            continue;
        }
        let mut end = i;
        while end > 0 && bytes[end - 1] == b' ' && *separator != b' ' {
            end -= 1;
        }
        if end > 0 && b"\"'`".contains(&bytes[end - 1]) && *separator != b' ' {
            end -= 1;
        }
        let length = bytes[..end].iter().rev().take_while(|b| part(b)).count();
        let name = &text[end - length..end];
        // Only an option has its value after a space.
        if !private(name) || *separator == b' ' && !name.starts_with("--") {
            continue;
        }
        let mut start = i + 1;
        while matches!(bytes.get(start), Some(b' ' | b'\t')) {
            start += 1;
        }
        let quote = bytes.get(start).copied().filter(|b| b"\"'`".contains(b));
        start += usize::from(quote.is_some());
        let rest = &text[start.min(text.len())..];
        let end = rest.find(|c: char| match quote {
            Some(quote) => c == quote as char || c == '\n',
            None => c.is_whitespace() || ",;&\"'`)}]>".contains(c),
        });
        let value = &rest[..end.unwrap_or(rest.len())];
        let assigned = quote.is_some() || *separator == b'=';
        if secret(name, value, assigned, all) {
            found.push((start..start + value.len(), VALUE));
        }
    }
}

/// `Bearer …` and `Basic …`, with or without a header before them.
fn schemes(text: &str, all: bool, found: &mut Vec<Found>) {
    for scheme in ["Bearer ", "bearer ", "Basic ", "basic "] {
        for (i, _) in text.match_indices(scheme) {
            let start = i + scheme.len();
            let rest = &text[start..];
            let end = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || "-._~+/=".contains(c)))
                .unwrap_or(rest.len());
            let value = &rest[..end];
            let digit = value.bytes().any(|b| b.is_ascii_digit());
            let takes = if all {
                value.len() >= 20 || value.len() >= 8 && digit
            } else {
                mixed(value) && value.len() >= 20 && !sample(value)
            };
            if takes {
                found.push((start..start + end, VALUE));
            }
        }
    }
}

fn tokens(text: &str, all: bool, found: &mut Vec<Found>) {
    for (range, run) in runs(text, |b| b.is_ascii_alphanumeric() || b"_-.".contains(&b)) {
        let run = run.trim_end_matches('.');
        let known = TOKENS.iter().find(|(prefix, least, _)| {
            run.strip_prefix(prefix)
                .is_some_and(|rest| rest.len() >= *least && (all || mixed(rest)))
        });
        let what = match known {
            Some(("eyJ", ..)) if run.matches('.').count() != 2 => continue,
            Some((.., what)) => what,
            None if ["AKIA", "ASIA"].iter().any(|id| run.starts_with(id))
                && run.len() == 20
                && run
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()) =>
            {
                "AWS key"
            }
            None => continue,
        };
        if all || !sample(run) {
            found.push((range.start..range.start + run.len(), what));
        }
    }
    for hook in ["hooks.slack.com/services/", "discord.com/api/webhooks/"] {
        for (i, _) in text.match_indices(hook) {
            let start = i + hook.len();
            let rest = &text[start..];
            let end = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || "_-/".contains(c)))
                .unwrap_or(rest.len());
            if end >= 20 && (all || !sample(&rest[..end])) {
                found.push((start..start + end, "webhook address"));
            }
        }
    }
}

/// Long strings of letters and digits, except in the paths of files.
fn random(text: &str, found: &mut Vec<Found>) {
    let part = |b: u8| b.is_ascii_alphanumeric() || b"_-+/=".contains(&b);
    let long = |run: &str, least| {
        let mut words = run.split(['-', '_', '+', '=']);
        uuid(run) || words.any(|word| word.len() >= least && mixed(word))
    };
    for (range, run) in runs(text, part) {
        let start = text[..range.start]
            .rfind(|c: char| c.is_whitespace() || "\"'`(<=,".contains(c))
            .map_or(0, |i| i + 1);
        let word = &text[start..range.end];
        if FILES.iter().any(|root| word.starts_with(root)) {
            continue;
        }
        if !word.contains("://") && !word.starts_with(['/', '@']) {
            if run.split('/').any(|part| long(part, 16)) {
                found.push((range, RANDOM));
            }
            continue;
        }
        // The rest of an address says what went wrong.
        let mut at = range.start;
        for folder in run.split('/') {
            if long(folder, 20) {
                found.push((at..at + folder.len(), RANDOM));
            }
            at += folder.len() + 1;
        }
    }
}

/// How the path of a file starts. `/hooks/…` could be part of an address.
const FILES: [&str; 17] = [
    "~/",
    "./",
    "../",
    "file:///",
    "/home/",
    "/Users/",
    "/tmp/",
    "/private/",
    "/usr/",
    "/opt/",
    "/var/",
    "/etc/",
    "/nix/",
    "/mnt/",
    "/root/",
    "/app/",
    "/run/",
];

fn runs(text: &str, part: impl Fn(u8) -> bool) -> Vec<(Range<usize>, &str)> {
    let mut found = vec![];
    let mut start = None;
    for (i, b) in text.bytes().chain(*b"\n").enumerate() {
        match (start, part(b)) {
            (None, true) => start = Some(i),
            (Some(from), false) => {
                found.push((from..i, &text[from..i]));
                start = None;
            }
            _ => {}
        }
    }
    found
}

fn mixed(s: &str) -> bool {
    s.bytes().any(|b| b.is_ascii_digit()) && s.bytes().any(|b| b.is_ascii_alphabetic())
}

fn uuid(s: &str) -> bool {
    s.split('-').map(str::len).eq([8, 4, 4, 4, 12])
        && s.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

fn secret(name: &str, value: &str, assigned: bool, all: bool) -> bool {
    if value.is_empty() || reference(value) {
        return false;
    }
    let sure = ["pass", "secret"]
        .iter()
        .any(|w| name.to_lowercase().contains(w));
    if !all {
        let part = |b: u8| b.is_ascii_alphanumeric() || b"_-+/=.~".contains(&b);
        let chosen = |b: u8| b.is_ascii_graphic() && !b"([{<$.".contains(&b);
        // `config.database1` is code.
        let code = value.contains('.') && value.split('.').all(|word| word.len() < 16);
        let long = value.len() >= 16 && value.bytes().all(part) && !code;
        let password = sure && assigned && value.len() >= 10 && value.bytes().all(chosen);
        return (long || password) && mixed(value) && !sample(value);
    }
    // `max_tokens: 4096` and `invalid token: expected a string`
    let count = value.len() <= 9 && value.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    let word = value.bytes().all(|b| b.is_ascii_alphabetic());
    let state = ["true", "false", "null", "none", "undefined", "missing"];
    !(state.contains(&&*value.to_lowercase())
        || count && !sure
        || word && value.len() < 20 && !assigned)
}

/// The name of a variable, or a blank to fill in.
fn reference(value: &str) -> bool {
    let code = [
        "$",
        "<",
        "{",
        "%",
        "[",
        "(",
        "process.env",
        "os.environ",
        "env.",
    ];
    code.iter().any(|start| value.starts_with(start))
        || value.contains('_')
            && value.starts_with(|c: char| c.is_ascii_uppercase())
            && value
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}

/// Whether a value is made up for a guide, such as `sk-xxxxxxxx`.
fn sample(value: &str) -> bool {
    let value = value.to_lowercase();
    let words = [
        "example",
        "your",
        "xxx",
        "placeholder",
        "dummy",
        "fake",
        "changeme",
        "123456",
        "abcdef",
        "redacted",
        "...",
    ];
    words.iter().any(|word| value.contains(word))
        || value.chars().collect::<BTreeSet<_>>().len() < 8
}

#[cfg(test)]
mod tests {
    use super::*;

    // Put together here, so that no scanner takes this file for a leak.
    fn token(prefix: &str) -> String {
        format!("{prefix}{}", "a8Kd03mQz7Lw".repeat(4))
    }

    #[test]
    fn hides_secrets_and_keeps_the_reason() {
        let mut filter = Filter::default();
        filter.learn("WEATHER_PASS", "correct horse battery");
        filter.learn("Authorization", "Bearer hunter2hunter2");
        filter.learn("DB_PASSWORD", "p/w d");
        filter.learn("NOTES_DIR", "/home/me/notes");
        filter.learn("REGION", "us-east");
        let opaque = "Zx81kPq02LmNw77bTr4e";
        for (text, shown) in [
            ("no key: correct horse battery!", "no key: [hidden]!"),
            ("sent hunter2hunter2", "sent [hidden]"),
            ("GET /login/p%2Fw%20d/x", "GET /login/[hidden]/x"),
            ("no folder /home/me/notes", "no folder /home/me/notes"),
            ("region us-east is down", "region us-east is down"),
            (&format!("401 for {}.", token("ghp_")), "401 for [hidden]."),
            (&format!("key {opaque} expired"), "key [hidden] expired"),
            ("API_KEY=short1 is wrong", "API_KEY=[hidden] is wrong"),
            (
                r#"{"api_key": "a b", "port": 80}"#,
                r#"{"api_key": "[hidden]", "port": 80}"#,
            ),
            (
                "run --token abc1 --port 80",
                "run --token [hidden] --port 80",
            ),
            (
                "GET /v1?api_key=abc&page=2",
                "GET /v1?api_key=[hidden]&page=2",
            ),
            ("postgres://me:pw@db/x", "postgres://[hidden]@db/x"),
            (
                "Authorization: Bearer abc.def9",
                "Authorization: Bearer [hidden]",
            ),
            (
                "a\n-----BEGIN RSA PRIVATE KEY-----\nMIIEowIBAAKCAQEAyUtc0Pp3rTq8Zk1xVb6NfGh2Jm5Lw9Sd\n-----END RSA PRIVATE KEY-----\nb",
                "a\n[hidden]\nb",
            ),
            // What says what went wrong stays.
            (
                "Error: GITHUB_TOKEN is not set",
                "Error: GITHUB_TOKEN is not set",
            ),
            ("token: ${GITHUB_TOKEN}", "token: ${GITHUB_TOKEN}"),
            ("max_tokens: 4096", "max_tokens: 4096"),
            (
                "Unexpected token: expected string",
                "Unexpected token: expected string",
            ),
            (
                "Error: Cannot find module '/home/me/.npm/_npx/15b07286cbcc3329/node_modules/x.js'\n    at node:internal/modules/cjs/loader:1228:15",
                "Error: Cannot find module '/home/me/.npm/_npx/15b07286cbcc3329/node_modules/x.js'\n    at node:internal/modules/cjs/loader:1228:15",
            ),
            (
                "npm error 404 '@acme/server-notes@1.2.3' is not in this registry.",
                "npm error 404 '@acme/server-notes@1.2.3' is not in this registry.",
            ),
            (
                "no file (/tmp/0b1c2d3e-1111-4222-8333-444455556666/a.db)",
                "no file (/tmp/0b1c2d3e-1111-4222-8333-444455556666/a.db)",
            ),
            (
                "404 https://hooks.example.com/v1/a8Kd03mQz7Lwa8Kd03mQz7Lw/run",
                "404 https://hooks.example.com/v1/[hidden]/run",
            ),
        ] {
            assert_eq!(filter.hide(text), shown);
        }
    }

    #[test]
    fn finds_secrets_in_shared_files_without_crying_wolf() {
        let text = format!(
            "# Deploy\nUse the key below.\nexport API={}\n\nTOKEN: \"{}\"\nhttps://bot:s3cr3tpassw0rd@db.internal\nDB_PASSWORD=sunny-Day-9\n",
            token("glpat-"),
            token("")
        );
        assert_eq!(
            take_out(&text).1,
            [
                (3, "GitLab token"),
                (5, VALUE),
                (6, "a password in an address"),
                (7, VALUE)
            ]
        );
        let guide = "Set `GITHUB_TOKEN` to a token.\nAuthorization: Bearer ${TOKEN}\n\
            export OPENAI_API_KEY=sk-xxxxxxxxxxxxxxxxxxxxxxxx\napi_key = os.environ[\"KEY\"]\n\
            password: hunter2\npassword=config.database1\npostgres://user:password@localhost/db\n\
            uses: actions/checkout@9c091bb21b7c1c1d1991bb908d89e4e9dddfe3e0\n\
            -----BEGIN PRIVATE KEY-----\nghp_yourTokenGoesHere0123456789012345\n\
            token_type=bearer_token_env_var\nmax_tokens=4096\n";
        assert_eq!(take_out(guide), (guide.to_owned(), vec![]));
    }
}
