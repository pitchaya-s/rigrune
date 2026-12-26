//! The shared file. Settings for every harness come first, and a table with
//! the name of a harness holds the ones that differ there.
use super::{
    docs::{remove_toml, set_toml},
    table::{DEFAULT, FOREVER, HOSTS, Kind, Setting, settings},
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::collections::BTreeMap;

type Values = BTreeMap<&'static str, String>;

#[derive(Clone, Default, PartialEq)]
pub(super) struct Shared {
    /// What every harness gets, by setting.
    pub all: Values,
    /// What one harness gets instead, by its name.
    pub own: BTreeMap<&'static str, Values>,
}

const HEADER: &str =
    "# One configuration for every coding agent. RigRune writes it into the settings
# of each harness, in Deploy & sync > Config or with rigrune config apply.
# A table such as [codex] holds what is different there.
# https://pitchaya-s.github.io/rigrune/config/
";

pub(super) fn template() -> String {
    let mut text = HEADER.to_owned();
    for (name, settings) in super::table::GROUPS {
        text += &format!("\n# {name}\n");
        for setting in *settings {
            let choices = setting.choices().iter().map(|(id, _)| *id);
            let choices = choices.collect::<Vec<_>>().join(", ");
            text += &match setting.kind {
                Kind::Choice(all) => format!("# {} = \"{}\" # {choices}\n", setting.id, all[1].0),
                Kind::Switch => format!("# {} = true\n", setting.id),
                Kind::Days => format!("# {} = 90 # days, or \"forever\"\n", setting.id),
                // Every harness has its own.
                Kind::Text => continue,
            };
        }
    }
    text + "\n# What is different in one harness, such as its model.\n# [codex]\n# model = \"gpt-6-sol\"\n"
}

fn named(id: &str) -> Result<&'static Setting> {
    Setting::find(id).with_context(|| {
        let known = settings().map(|setting| setting.id).collect::<Vec<_>>();
        format!("There is no setting {id}. Use one of {}", known.join(", "))
    })
}

/// A value as someone writes it, checked against what the setting takes.
pub(super) fn value(setting: &Setting, value: &str) -> Result<String> {
    let value = value.trim();
    if value == DEFAULT {
        return Ok(value.into());
    }
    let id = setting.id;
    match setting.kind {
        Kind::Switch => match value {
            "on" | "true" | "yes" => Ok("on".into()),
            "off" | "false" | "no" => Ok("off".into()),
            _ => bail!("{id} is on, off or default"),
        },
        Kind::Choice(choices) => {
            let known = choices.iter().map(|(id, _)| *id).collect::<Vec<_>>();
            ensure!(
                known.contains(&value),
                "{id} is one of {}, or default",
                known.join(", ")
            );
            Ok(value.into())
        }
        Kind::Days => {
            let days = value.trim_end_matches(" days").trim_end_matches('d');
            let right = days
                .parse::<u32>()
                .is_ok_and(|days| (1..=36_499).contains(&days));
            ensure!(
                right || value == FOREVER,
                "{id} is a number of days, forever or default"
            );
            Ok(if right { days.into() } else { value.into() })
        }
        Kind::Text => {
            ensure!(
                !value.is_empty() && value.len() <= 200 && !value.contains(char::is_control),
                "{id} is the name that the harness uses for it"
            );
            Ok(value.into())
        }
    }
}

fn read(setting: &Setting, found: &toml::Value) -> Result<String> {
    let text = match found {
        toml::Value::String(text) => text.clone(),
        toml::Value::Boolean(on) => if *on { "on" } else { "off" }.into(),
        toml::Value::Integer(number) => number.to_string(),
        _ => bail!("{} takes a single value", setting.id),
    };
    value(setting, &text)
}

/// How a value is written in the file.
fn written(setting: &Setting, value: &str) -> Value {
    match (&setting.kind, value) {
        (Kind::Switch, "on") => json!(true),
        (Kind::Switch, "off") => json!(false),
        (Kind::Days, days) => days.parse::<u32>().map_or(json!(days), |days| json!(days)),
        (_, value) => json!(value),
    }
}

impl Shared {
    pub(super) fn parse(text: &str) -> Result<Self> {
        let mut shared = Self::default();
        for (key, found) in crate::mcp::toml_table(text)? {
            let Some(table) = found.as_table() else {
                let setting = named(&key)?;
                ensure!(
                    !matches!(setting.kind, Kind::Text),
                    "Each harness has models of its own, so put {key} in a table such as [codex]"
                );
                shared.all.insert(setting.id, read(setting, &found)?);
                continue;
            };
            let host = HOSTS.iter().find(|host| host.id == key);
            let host = host.with_context(|| {
                let known = HOSTS.iter().map(|host| host.id).collect::<Vec<_>>();
                format!(
                    "There is no harness [{key}]. Use one of {}",
                    known.join(", ")
                )
            })?;
            let own = shared.own.entry(host.harness).or_default();
            for (key, found) in table {
                let setting = named(key)?;
                let value = read(setting, found).with_context(|| format!("In [{}]", host.id))?;
                own.insert(setting.id, value);
            }
        }
        Ok(shared)
    }

    /// What a harness should have.
    pub(super) fn wanted(&self, harness: &str, setting: &str) -> Option<&str> {
        let own = self.own.get(harness).and_then(|own| own.get(setting));
        own.or_else(|| self.all.get(setting)).map(String::as_str)
    }
}

/// Change one value in the file and leave the rest as someone wrote it.
pub(super) fn edit(
    text: &str,
    setting: &Setting,
    harness: Option<&str>,
    value: Option<&str>,
) -> Result<String> {
    let mut path = vec![setting.id.to_owned()];
    if let Some(harness) = harness {
        let host = HOSTS.iter().find(|host| host.harness == harness);
        path.insert(0, host.context("Unknown harness")?.id.into());
    }
    let Some(value) = value else {
        let table = crate::mcp::toml_table(text)?;
        let mut inner = Some(&table);
        for key in &path[..path.len() - 1] {
            inner = inner.and_then(|table| table.get(key)?.as_table());
        }
        return match inner.is_some_and(|table| table.contains_key(setting.id)) {
            true => remove_toml(text, &path),
            false => Ok(text.into()),
        };
    };
    let next = set_toml(text, &path, &written(setting, value))?;
    Ok(match text.trim().is_empty() {
        true => format!("{HEADER}\n{}", next.trim_start()),
        false => next,
    })
}

/// Bring two versions together, one setting at a time. None if both changed
/// the same one, or if it can't be told what a version says.
pub(super) fn merge(base: &str, ours: &str, theirs: &str) -> Option<String> {
    let [base, mine, other] = [base, ours, theirs].map(|text| Shared::parse(text).ok());
    let (base, mine, other) = (base?, mine?, other?);
    let mut text = ours.to_owned();
    let places = HOSTS.iter().map(|host| Some(host.harness));
    for harness in std::iter::once(None).chain(places) {
        for setting in settings() {
            let of = |shared: &Shared| {
                let values = match harness {
                    Some(harness) => shared.own.get(harness),
                    None => Some(&shared.all),
                };
                values.and_then(|values| values.get(setting.id)).cloned()
            };
            let (was, here, there) = (of(&base), of(&mine), of(&other));
            if here == there || there == was {
                continue;
            }
            if here != was {
                return None;
            }
            text = edit(&text, setting, harness, there.as_deref()).ok()?;
        }
    }
    Some(text)
}

#[test]
fn the_file_takes_what_it_says_and_names_what_it_does_not() -> Result<()> {
    let text = "effort = \"high\" # mostly\ntelemetry = false\nkeep = 90\n\n[codex]\neffort = \"xhigh\"\nmodel = \"gpt-6-sol\"\n";
    let shared = Shared::parse(text)?;
    assert_eq!(shared.wanted("Codex", "effort"), Some("xhigh"));
    assert_eq!(shared.wanted("Claude Code", "effort"), Some("high"));
    assert_eq!(shared.wanted("Grok", "telemetry"), Some("off"));
    assert_eq!(shared.wanted("Grok", "keep"), Some("90"));
    assert_eq!(shared.wanted("Grok", "model"), None);

    let effort = Setting::find("effort").context("Missing")?;
    let next = edit(text, effort, None, Some("low"))?;
    assert_eq!(next, text.replace("\"high\" #", "\"low\" #"));
    let next = edit(text, effort, Some("Codex"), None)?;
    assert_eq!(next, text.replace("effort = \"xhigh\"\n", ""));
    // Every line of a new file is right once someone takes its # away.
    let lines = template().replace("\n# [codex]", "\n[codex]");
    let lines = lines.lines().map(|line| match line.strip_prefix("# ") {
        Some(rest) if rest.contains(" = ") => format!("{rest}\n"),
        _ => format!("{line}\n"),
    });
    let all = Shared::parse(&lines.collect::<String>())?;
    assert_eq!(all.all.len() + 1, settings().count());
    assert_eq!(all.wanted("Codex", "model"), Some("gpt-6-sol"));

    // Two computers can change different settings, but not the same one.
    let mine = text.replace("90", "30");
    let other = text.replace("[codex]\neffort = \"xhigh\"", "vim = true\n\n[codex]");
    let both = merge(text, &mine, &other).context("Expected no conflict")?;
    let both = Shared::parse(&both)?;
    assert_eq!(both.wanted("Codex", "keep"), Some("30"));
    assert_eq!(both.wanted("Codex", "vim"), Some("on"));
    assert_eq!(both.wanted("Codex", "effort"), Some("high"));
    assert!(merge(text, &mine, &text.replace("90", "60")).is_none());

    let new = edit("", effort, Some("Grok"), Some("max"))?;
    assert!(
        new.starts_with("# One") && new.ends_with("[grok]\neffort = \"max\"\n"),
        "{new}"
    );

    for (text, says) in [
        ("efort = 1", "There is no setting efort"),
        ("[cdex]\neffort = \"low\"", "There is no harness [cdex]"),
        ("effort = \"lots\"", "low, medium, high"),
        ("model = \"gpt\"", "in a table such as [codex]"),
        ("[grok]\nvim = 3", "In [grok]"),
    ] {
        let error = Shared::parse(text).err().context("Expected an error")?;
        assert!(format!("{error:#}").contains(says), "{error:#}");
    }
    Ok(())
}
