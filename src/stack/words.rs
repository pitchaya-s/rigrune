//! Names of technologies as people write them. "Next.js", "nextjs" and "next"
//! are one thing, and "React Native" isn't about React.
use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

type Set = LazyLock<HashSet<&'static str>>;

/// Words that say what kind of guide something is, and not what it's about.
static GENERAL: Set = LazyLock::new(|| {
    "best practice practices expert pro engineer engineering developer \
    development dev patterns pattern guide guides guideline guidelines skill skills core style \
    standards modern principles fundamentals essentials basics conventions coding code use using \
    write writing build building builder programming lang language latest the a an and for with \
    of in how v1 v2 v3 v4 v5 v6 v7 v8 v9"
        .split_whitespace()
        .collect()
});
/// Words that make it about a part of that, but only a little.
static SOFT: Set = LazyLock::new(|| {
    "app apps application applications web framework library server servers \
    toolkit specialist full comprehensive project ui cli"
        .split_whitespace()
        .collect()
});
/// Names that are also plain words. These count only where a collection or the
/// project says so.
static COMMON: Set = LazyLock::new(|| {
    "time url git path http diff tar query tool tools data test tests api client \
    link less make ghost box bun express request requests hydra notion open base storage event \
    events segment rest c r d v process job jobs plain buffer front close loop loops linear raw \
    render height view views state states tracing future futures packaging command commands text \
    file files image images email mail chat search cache log logs logging config env error errors \
    store types utils node clean input output table form forms color colors icon icons animation \
    chart charts editor player scheduler queue parser router agent agents model models scale \
    range match signal signals rand pipe random regex uuid square crisp drift frame plaid fathom \
    monday statistics pulse zoom hex sigma replicate modal railway remote mercury beam prefect \
    temporal flow stream streams note notes docs auth design session sessions split orb lago \
    miro kong consul nix unity go spark dash bottle click rich attrs six packages release debug \
    media ai refine bootstrap page pages network security monitoring review next motion ink near \
    circle steel cube rivet hypothesis shiny encore axiom restate fingerprint backstage runway uv \
    agora alchemy vespa rapids superset reveal"
        .split_whitespace()
        .collect()
});
/// What people write, and the name it goes by here.
static ALIASES: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| {
    [
        ("next", "nextjs"),
        ("nextjs", "nextjs"),
        ("nodejs", "nodejs"),
        ("three", "threejs"),
        ("threejs", "threejs"),
        ("postgres", "postgresql"),
        ("k8s", "kubernetes"),
        ("golang", "go"),
        ("sklearn", "scikitlearn"),
        ("tailwindcss", "tailwind"),
        ("cplusplus", "cpp"),
        ("mcp", "mcpservers"),
        ("mcpserver", "mcpservers"),
        ("modelcontextprotocol", "mcpservers"),
        ("rubyonrails", "rails"),
        ("githubaction", "githubactions"),
        ("ghactions", "githubactions"),
        ("aspnetcore", "aspnet"),
        ("dotnet", "csharp"),
        ("drizzleorm", "drizzle"),
        ("neondb", "neon"),
        ("convexdb", "convex"),
        ("shadcnui", "shadcn"),
        ("aisdk", "vercelaisdk"),
        ("anthropic", "claudeapi"),
        ("expodev", "expo"),
        ("denodeploy", "deno"),
        ("mongodbatlas", "mongodb"),
        ("torch", "pytorch"),
        ("luau", "roblox"),
        ("jupyternotebook", "jupyter"),
        ("jupyternotebooks", "jupyter"),
        ("honojs", "hono"),
        ("py", "python"),
        ("adk", "googleadk"),
        ("agentdevelopmentkit", "googleadk"),
        ("tanstackreactquery", "tanstackquery"),
        ("mcpapp", "mcpapps"),
        ("sagemaker", "awssagemaker"),
        ("dockersandbox", "dockersandboxes"),
        ("systemverilog", "verilog"),
        ("chromeextension", "browserextensions"),
        ("chromeextensions", "browserextensions"),
        ("browserextension", "browserextensions"),
    ]
    .into()
});

pub(super) fn general(word: &str) -> bool {
    GENERAL.contains(word) || word.bytes().all(|b| b.is_ascii_digit())
}
pub(super) fn soft(word: &str) -> bool {
    SOFT.contains(word)
}
pub(super) fn stand_in(word: &str) -> bool {
    [
        "emulate",
        "emulated",
        "emulator",
        "mock",
        "mocks",
        "fake",
        "simulated",
    ]
    .contains(&word)
}
pub(super) fn common(term: &str) -> bool {
    COMMON.contains(term)
}

/// Whether a text has the word as a name: with a capital inside a sentence.
pub(super) fn proper(text: &str, name: &str) -> bool {
    let mut first = true;
    text.split_whitespace().any(|part| {
        let word = part.trim_matches(|c: char| !c.is_alphanumeric());
        let found = !first && word.starts_with(char::is_uppercase) && word.to_lowercase() == name;
        first = part.ends_with(['.', '!', '?', ':']);
        found
    })
}

pub(super) fn words(text: &str) -> Vec<String> {
    let text = text.to_lowercase();
    let text = text
        .replace("c++", "cpp")
        .replace("c#", "csharp")
        .replace("f#", "fsharp")
        .replace("asp.net", "aspnet")
        .replace(".net", "dotnet")
        .replace(".js", "js");
    let words = text.split(|c: char| !c.is_alphanumeric());
    let words = words.filter(|word| !word.is_empty());
    words.map(str::to_owned).collect()
}

fn alias(term: &str) -> Option<&'static str> {
    ALIASES.get(term).copied()
}

/// The name that these words together go by.
pub(super) fn term(words: &[String]) -> String {
    let joined = words.concat();
    if let Some(term) = alias(&joined) {
        return term.into();
    }
    let short = joined.strip_suffix("js").filter(|rest| rest.len() > 2);
    let short = short.or(joined.strip_prefix("apache").filter(|rest| rest.len() > 3));
    match short {
        Some(short) => alias(short).unwrap_or(short).into(),
        None => joined,
    }
}
pub(super) fn named(text: &str) -> String {
    term(&words(text))
}

/// Every name that a text could be about.
#[derive(Default)]
pub(super) struct Vocabulary {
    terms: HashSet<String>,
    /// The first words of names with more than one.
    starts: HashSet<String>,
}

impl Vocabulary {
    pub fn add(&mut self, name: &str) {
        let words = words(name);
        let plain = |word: &String| general(word) || soft(word);
        if words.len() <= 4 && !words.iter().all(plain) {
            self.terms.insert(term(&words));
            if words.len() > 1 {
                self.starts.insert(words[0].clone());
            }
        }
    }

    /// The names in a text, the longest first where several fit, with the
    /// words each one takes.
    pub fn find(&self, words: &[String]) -> Vec<(String, std::ops::Range<usize>)> {
        let mut found = vec![];
        let mut at = 0;
        while at < words.len() {
            let most = if self.starts.contains(&words[at]) {
                4
            } else {
                1
            };
            let longest = (1..=most).rev().find_map(|n| {
                let some = words.get(at..at + n)?;
                if n == 1 && (general(&some[0]) || soft(&some[0])) {
                    return None;
                }
                let term = term(some);
                self.terms.contains(&term).then_some((term, n))
            });
            let Some((term, n)) = longest else {
                at += 1;
                continue;
            };
            found.push((term, at..at + n));
            at += n;
        }
        found
    }
}
