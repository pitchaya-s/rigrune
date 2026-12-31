//! The models that a harness offers, as its own command line lists them.
use crate::{
    config,
    library::{Library, accounts, storage::LockedLibrary},
    system,
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};

/// Claude Code has no list, but it knows the newest of each by these names.
const CLAUDE: [&str; 4] = ["fable", "opus", "sonnet", "haiku"];

/// How to ask each harness.
fn question(harness: &str) -> &'static [&'static str] {
    match harness {
        "Codex" => &["debug", "models"],
        "Gemini CLI" => &["--list-models"],
        "GitHub Copilot" => &["help", "config"],
        "Kiro" => &["chat", "--list-models", "-f", "json"],
        _ => &["models"],
    }
}

impl Library {
    pub(crate) fn models(&self, harness: &str) -> Result<Value> {
        let (name, program) = accounts::TOOLS
            .iter()
            .find(|(name, _)| *name == harness)
            .context("Unknown harness")?;
        if harness == "Claude Code" {
            let models = CLAUDE.map(|id| json!({"id": id}));
            return Ok(json!({ "models": models }));
        }
        let program = accounts::binary(&self.home, program)
            .with_context(|| format!("{name} isn't installed here. There is no {program}"))?;
        let answer = accounts::timed(&program, &self.home, 25)
            .args(question(harness))
            .output()?;
        let models = read(harness, &String::from_utf8_lossy(&answer.stdout));
        ensure!(!models.is_empty(), "{name} didn't say which models it has");
        let models = models.into_iter().map(|(id, name)| {
            // Most names only write the same in another way.
            let name = name.filter(|name| plain(name) != plain(&id));
            json!({"id": id, "name": name})
        });
        Ok(json!({ "models": models.collect::<Vec<_>>() }))
    }

    /// The installed harnesses, with the model that each one has in its
    /// settings.
    pub(super) fn harnesses(&self) -> Result<Vec<(&'static str, Option<String>)>> {
        let catalog = LockedLibrary::open(&self.root)?.state.catalog;
        let all = accounts::TOOLS.iter();
        let here = all.filter(|(_, program)| accounts::binary(&self.home, program).is_some());
        let here = here.map(|(name, _)| (*name, config::model(&self.home, &catalog, name)));
        Ok(here.collect())
    }
}

fn plain(name: &str) -> String {
    let letters = name.chars().filter(char::is_ascii_alphanumeric);
    letters.collect::<String>().to_lowercase()
}

/// Every model in what a harness prints: what to call it by, and its name.
fn read(harness: &str, text: &str) -> Vec<(String, Option<String>)> {
    let found = |id: &str, name: Option<&str>| (id.to_owned(), name.map(str::to_owned));
    let json = || serde_json::from_str::<Value>(text).unwrap_or_default();
    let all = |models: &Value, id: &str, name: &str| {
        let models = models["models"].as_array().into_iter().flatten();
        let shown = models.filter(|model| model["visibility"] != "hide");
        shown
            .filter_map(|model| Some(found(model[id].as_str()?, model[name].as_str())))
            .collect()
    };
    match harness {
        "Codex" => all(&json(), "slug", "display_name"),
        "Kiro" => all(&json(), "model_id", "model_name"),
        "GitHub Copilot" => {
            // The values of one setting among all the others.
            let lines = text.lines().map(str::trim);
            let lines = lines.skip_while(|line| !line.starts_with("`model`"));
            let values = lines.skip(1).take_while(|line| !line.starts_with('`'));
            let ids = values.filter_map(|line| line.strip_prefix("- \"")?.strip_suffix('"'));
            std::iter::once("auto")
                .chain(ids)
                .map(|id| found(id, None))
                .collect()
        }
        _ => {
            let text = system::uncolored(text);
            let lines = text.lines().filter_map(line);
            lines.map(|(id, name)| found(id, name)).collect()
        }
    }
}

/// `id`, `id<TAB>Name`, `id (Name)` or `id - Name (default)`.
fn line(line: &str) -> Option<(&str, Option<&str>)> {
    // Details of a model are further in than its name.
    let bullet = line.trim_start().strip_prefix(['*', '-', '•']);
    let line = bullet.unwrap_or(line);
    if bullet.is_none() && line.starts_with(' ') {
        return None;
    }
    let mut line = line.trim();
    let mut marked = false;
    for mark in ["(default)", "(current)", "(current, default)"] {
        if let Some(rest) = line.strip_suffix(mark) {
            (line, marked) = (rest.trim_end(), true);
        }
    }
    let inside = || line.strip_suffix(')')?.split_once(" (");
    let parts = line.split_once('\t').or_else(|| line.split_once(" - "));
    let (id, name) = match parts.or_else(inside) {
        Some((id, name)) => (id.trim(), Some(name.trim())),
        // A single word can also be a title.
        None if bullet.is_some() || marked || line.contains('/') => (line, None),
        None => return None,
    };
    let fits = |c: char| c.is_ascii_alphanumeric() || "-_.:/@~+[]=,".contains(c);
    (!id.is_empty() && id.chars().all(fits)).then_some((id, name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_every_list() {
        let config = "  `mergeStrategy`: strategy\n    - \"rebase\"\n\n  `model`: AI model to \
            use; set to \"auto\" to pick.\n    - \"claude-sonnet-5\"\n    - \"gpt-6\"\n\n  \
            `mouse`: whether\n    - \"no\"\n";
        for (harness, text, expected) in [
            (
                "Codex",
                r#"{"models":[{"slug":"gpt-6","display_name":"GPT-6","visibility":"list"},{"slug":"old","visibility":"hide"}]}"#,
                "gpt-6=GPT-6",
            ),
            (
                "Kiro",
                r#"{"models":[{"model_name":"auto","model_id":"auto"}],"default_model":"auto"}"#,
                "auto=auto",
            ),
            ("GitHub Copilot", config, "auto claude-sonnet-5 gpt-6"),
            (
                "Kilo Code",
                "kilo/~x-ai/grok-latest:free\nkilo/auto\n",
                "kilo/~x-ai/grok-latest:free kilo/auto",
            ),
            (
                "Gemini CLI",
                "Available Gemini Models:\n\nauto (Auto)\n  Description: Let it - decide (now)\n\
                 gemini-4 (Gemini 4)\n",
                "auto=Auto gemini-4=Gemini 4",
            ),
            (
                "Antigravity",
                "gemini-4-high\tGemini 4 (High)\n",
                "gemini-4-high=Gemini 4 (High)",
            ),
            (
                "Grok",
                "You are not authenticated.\n\nDefault model: a\n\nAvailable models:\n  * a \
                 (default)\n  - b\n",
                "a b",
            ),
            (
                "Cursor",
                "Available models\n\nauto - Auto (current, default)\ngpt-6[effort=high] - GPT 6\n\n\
                 Tip: use --model <id> (or /model <id> in interactive mode) to switch.\n",
                "auto=Auto gpt-6[effort=high]=GPT 6",
            ),
            ("Cursor", "Sign in first - or set a key\n", ""),
        ] {
            let found = read(harness, text)
                .into_iter()
                .map(|(id, name)| match name {
                    Some(name) => format!("{id}={name}"),
                    None => id,
                });
            let found = found.collect::<Vec<_>>().join(" ");
            assert_eq!(found, expected, "{harness}");
        }
    }
}
