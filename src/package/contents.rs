//! One resource on its own, as the files it is made of. A skill has its files
//! by path. Everything else has one file with an empty path, and a hook has
//! its scripts beside that.
use super::{Files, Package, visit_files};
use crate::{
    Catalog,
    inventory::{Inventory, Resource, read_bytes},
    native::instructions,
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub(crate) type Contents = BTreeMap<String, Vec<u8>>;

pub(crate) const KINDS: [&str; 6] = [
    "Skill",
    "MCP",
    "Agent",
    "Command",
    instructions::KIND,
    "Hook",
];

/// JSON that means the same reads the same, whoever wrote it.
pub(crate) fn tidy(value: &Value) -> String {
    fn sorted(value: &Value) -> Value {
        match value {
            Value::Object(map) => {
                let map = map.iter().collect::<BTreeMap<_, _>>();
                Value::Object(
                    map.into_iter()
                        .map(|(k, v)| (k.clone(), sorted(v)))
                        .collect(),
                )
            }
            Value::Array(list) => Value::Array(list.iter().map(sorted).collect()),
            value => value.clone(),
        }
    }
    serde_json::to_string_pretty(&sorted(value)).unwrap_or_default() + "\n"
}

/// Read a resource in the form other computers can use, or say why not.
pub(crate) fn contents(item: &Resource, catalog: &Catalog) -> Result<Contents> {
    if item.kind == "Skill" {
        let mut files = Contents::new();
        let mut left = 32usize * 1024 * 1024;
        visit_files(&item.path, Path::new(""), &mut |key, path| {
            ensure!(files.len() < 512, "It has more than 512 files");
            let bytes = read_bytes(path).with_context(|| format!("Can't read {key}"))?;
            left = left
                .checked_sub(bytes.len())
                .context("It is larger than 32 MB")?;
            files.insert(key.into(), bytes);
            Ok(())
        })?;
        ensure!(files.contains_key("SKILL.md"), "It has no SKILL.md");
        return Ok(files);
    }
    let one = Inventory::single(item.clone());
    let pack = Package::export(&BTreeSet::from([item.id.clone()]), &one, catalog)?;
    let only = |files: &BTreeMap<String, String>| {
        let text = files.values().next().cloned().unwrap_or_default();
        Contents::from([(String::new(), text.into_bytes())])
    };
    Ok(match item.kind {
        "MCP" => server(pack.servers.values().next().context("No server")?),
        "Agent" => only(&pack.agents),
        "Command" => only(&pack.commands),
        instructions::KIND => only(&pack.instructions),
        "Hook" => {
            let text = pack.hooks.values().next().context("No hook")?;
            let scripts = pack.hook_files.iter().filter_map(|(path, text)| {
                Some((
                    path.split_once('/')?.1.to_owned(),
                    text.clone().into_bytes(),
                ))
            });
            let mut files = scripts.collect::<Contents>();
            files.insert(String::new(), hook(text)?);
            files
        }
        kind => bail!("{kind} files stay on each computer"),
    })
}

/// How long a text is in a package, which is JSON.
fn written(text: &[u8]) -> usize {
    let more = |byte: &u8| match byte {
        b'"' | b'\\' | b'\n' | b'\r' | b'\t' => 2,
        0..=31 => 6,
        _ => 1,
    };
    text.iter().map(more).sum()
}

pub(crate) fn server(definition: &Value) -> Contents {
    Contents::from([(String::new(), tidy(definition).into_bytes())])
}

pub(crate) fn hook(text: &str) -> Result<Vec<u8>> {
    let value: Value = serde_json::from_str(text).context("Invalid hook file")?;
    Ok(tidy(&value).into_bytes())
}

impl Package {
    /// An empty package for resources that arrive one by one.
    pub(crate) fn empty() -> Self {
        Self {
            format: 1,
            ..Default::default()
        }
    }

    /// Take in a resource. Returns about how much text that adds.
    pub(crate) fn add(&mut self, kind: &str, name: &str, contents: &Contents) -> Result<usize> {
        let text = |path: &str| {
            let bytes = contents.get(path).context("It has no content")?;
            Ok::<_, anyhow::Error>(
                std::str::from_utf8(bytes)
                    .context("Not a text file")?
                    .into(),
            )
        };
        match kind {
            "Skill" => {
                let mut files = Files::new();
                let mut size = contents.get("SKILL.md").map_or(0, |bytes| written(bytes));
                for (path, bytes) in contents {
                    let text = std::str::from_utf8(bytes).ok();
                    let text = text.filter(|text| !text.contains('\0'));
                    // A package has room for this much text. Other files are
                    // kept beside it, like images.
                    let fits = path == "SKILL.md"
                        || bytes.len() <= 2_000_000
                            && files.len() < 511
                            && size + written(bytes) <= 6_000_000;
                    match text.filter(|_| fits) {
                        Some(text) => {
                            if path != "SKILL.md" {
                                size += written(bytes);
                            }
                            files.insert(path.clone(), text.into());
                        }
                        None => {
                            self.assets.insert(format!("{name}/{path}"), bytes.clone());
                        }
                    }
                }
                self.skills.insert(name.into(), files);
                return Ok(size);
            }
            "MCP" => {
                let definition: String = text("")?;
                self.servers
                    .insert(name.into(), serde_json::from_str(&definition)?);
            }
            "Agent" => {
                self.agents.insert(name.into(), text("")?);
            }
            "Command" => {
                self.commands.insert(name.into(), text("")?);
            }
            instructions::KIND => {
                self.instructions.insert(name.into(), text("")?);
            }
            "Hook" => {
                self.hooks.insert(format!("{name}.json"), text("")?);
                for path in contents.keys().filter(|path| !path.is_empty()) {
                    self.hook_files
                        .insert(format!("{name}/{path}"), text(path)?);
                }
            }
            kind => bail!("Unknown kind {kind}"),
        }
        Ok(contents.values().map(|bytes| written(bytes)).sum())
    }

    /// The files of a package's only resource.
    pub(crate) fn only(&self) -> Result<Contents> {
        let entries = self.entries();
        let [(kind, name)] = entries.as_slice() else {
            bail!("Expected one resource");
        };
        let inside = |path: &str| {
            path.strip_prefix(name)?
                .strip_prefix('/')
                .map(str::to_owned)
        };
        let one = |text: &String| Contents::from([(String::new(), text.clone().into_bytes())]);
        Ok(match *kind {
            "Skill" => {
                let texts = self.skills[name].iter();
                let texts = texts.map(|(path, text)| (path.clone(), text.clone().into_bytes()));
                let assets = self.assets.iter();
                let assets = assets.filter_map(|(path, data)| Some((inside(path)?, data.clone())));
                texts.chain(assets).collect()
            }
            "MCP" => server(&self.servers[name]),
            "Agent" => one(&self.agents[name]),
            "Command" => one(&self.commands[name]),
            instructions::KIND => one(&self.instructions[name]),
            _ => {
                let scripts = self.hook_files.iter();
                let scripts = scripts
                    .filter_map(|(path, text)| Some((inside(path)?, text.clone().into_bytes())));
                let mut files = scripts.collect::<Contents>();
                files.insert(String::new(), hook(&self.hooks[&format!("{name}.json")])?);
                files
            }
        })
    }

    /// Every resource in it, as a kind and a name.
    pub(crate) fn entries(&self) -> Vec<(&'static str, String)> {
        let named = |kind, names: Vec<&String>| {
            names
                .into_iter()
                .map(move |name| (kind, name.clone()))
                .collect::<Vec<_>>()
        };
        let mut all = named("Skill", self.skills.keys().collect());
        all.extend(named("MCP", self.servers.keys().collect()));
        all.extend(named("Agent", self.agents.keys().collect()));
        all.extend(named("Command", self.commands.keys().collect()));
        let instructions = self.instructions.keys().collect();
        all.extend(named(instructions::KIND, instructions));
        all.extend(
            self.hooks
                .keys()
                .map(|file| ("Hook", file.trim_end_matches(".json").to_owned())),
        );
        all
    }
}

/// The ID a resource gets once it's installed in the folder `dest`.
pub(crate) fn installed_id(dest: &Path, kind: &str, name: &str) -> String {
    let dest = dest.display();
    match kind {
        "MCP" => format!("mcp:{dest}/.mcp.json#{name}"),
        "Agent" => format!("native:{dest}/agents/{name}"),
        "Command" => format!("native:{dest}/commands/{name}"),
        instructions::KIND => format!("native:{dest}/instructions/{name}"),
        "Hook" => format!("hook:{dest}/hooks/{name}.json#{name}"),
        _ => format!("{dest}/{name}"),
    }
}
