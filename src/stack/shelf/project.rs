//! What a project uses, by the names that the library may have for it.
use super::super::{
    reader::Stack,
    words::{common, named},
};
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};

/// A technology that a project uses, with the word that says so and the file
/// it's in.
#[derive(Clone, Serialize, PartialEq, Debug)]
pub(crate) struct Reason {
    pub name: String,
    pub what: String,
    pub file: String,
    #[serde(skip)]
    pub(super) weight: f32,
}

/// Something a project uses, as the library may call it.
pub(super) struct Present {
    pub name: String,
    pub id: Option<&'static str>,
    pub system: &'static str,
    pub weight: f32,
    pub what: String,
    pub file: String,
}

pub(super) struct Project {
    pub techs: BTreeMap<String, Present>,
    pub packages: BTreeMap<String, Present>,
    /// What comes with one of those, by its name.
    pub along: BTreeMap<String, String>,
    /// Families that it only uses one product of, like TanStack.
    pub wide: HashSet<String>,
    /// Those its packages are for, also when hardly any code is in them.
    pub languages: HashSet<&'static str>,
}

/// What a resource about a package of this system would mention.
pub(super) fn system(name: &str) -> &'static [&'static str] {
    match name {
        "npm" => &[
            "javascript",
            "typescript",
            "nodejs",
            "react",
            "nextjs",
            "vue",
        ],
        "python" => &["python"],
        "rust" => &["rust", "cargo"],
        "go" => &["go"],
        "ruby" => &["ruby", "rails"],
        "php" => &["php", "laravel"],
        "dart" => &["dart", "flutter"],
        "elixir" => &["elixir", "phoenix"],
        // Images, actions and the like have rules, or say little.
        _ => &[],
    }
}

impl Project {
    pub fn new(stack: &Stack) -> Self {
        let mut techs = BTreeMap::new();
        // The heaviest comes first, and keeps its place.
        for tech in &stack.techs {
            techs.entry(named(tech.name)).or_insert_with(|| Present {
                name: tech.name.into(),
                id: Some(tech.id),
                system: "",
                weight: tech.weight,
                what: tech.what.clone(),
                file: tech.file.clone(),
            });
        }
        let mut packages: BTreeMap<String, Present> = BTreeMap::new();
        for (used, file) in &stack.uses {
            if system(used.system).is_empty() || used.name.starts_with("@types/") {
                continue;
            }
            let plain = used.name.trim_start_matches('@');
            let mut names = vec![plain];
            match used.system {
                // @codemirror/view is a part of CodeMirror.
                "npm" if plain != used.name => names.extend(plain.split('/').next()),
                "go" => {
                    let parts = plain.rsplit('/');
                    let version = |part: &&str| part[1..].bytes().all(|b| b.is_ascii_digit());
                    names = parts
                        .skip_while(|p| p.starts_with('v') && version(p))
                        .take(1)
                        .collect();
                }
                "php" => names.extend(plain.split('/').nth(1)),
                _ => {}
            }
            for name in names {
                let term = named(name);
                if term.len() < 3 || techs.contains_key(&term) || common(&term) {
                    continue;
                }
                let weight = if used.dev { 0.4 } else { 0.55 };
                let known = packages.get(&term);
                if known.is_none_or(|known| known.weight < weight) {
                    let present = Present {
                        name: used.name.clone(),
                        id: None,
                        system: used.system,
                        weight,
                        what: used.name.clone(),
                        file: file.clone(),
                    };
                    packages.insert(term, present);
                }
            }
        }
        let mut along = BTreeMap::new();
        for (name, other) in [
            ("supabase", "postgresql"),
            ("neon", "postgresql"),
            ("typescript", "javascript"),
            ("react", "javascript"),
            ("nodejs", "javascript"),
            // What is about both goes for either, and their pages have styles.
            ("javascript", "typescript"),
            ("javascript", "css"),
            ("typescript", "css"),
            ("fastapi", "pydantic"),
        ] {
            if techs.contains_key(name) {
                along.entry(other.into()).or_insert_with(|| name.into());
            }
        }
        let languages = stack.uses.iter().map(|(used, _)| used.language());
        let wide = techs.iter().filter(|(name, tech)| {
            techs.iter().any(|(other, part)| {
                let same = (&part.what, &part.file) == (&tech.what, &tech.file);
                same && other.len() > name.len() && other.starts_with(*name)
            })
        });
        let wide = wide.map(|(name, _)| name.clone()).collect();
        Self {
            wide,
            techs,
            packages,
            along,
            languages: languages.collect(),
        }
    }

    pub fn has(&self, name: &str) -> bool {
        let known = self.techs.contains_key(name) || self.packages.contains_key(name);
        known || self.along.contains_key(name)
    }

    pub fn reason(&self, name: &str) -> Option<Reason> {
        let along = || self.techs.get(self.along.get(name)?);
        let found = self.techs.get(name).or(self.packages.get(name));
        let found = found.or_else(along)?;
        Some(Reason {
            name: found.name.clone(),
            what: found.what.clone(),
            file: found.file.clone(),
            weight: found.weight,
        })
    }
}
