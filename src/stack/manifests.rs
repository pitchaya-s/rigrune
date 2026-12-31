//! What the files of a project say it uses.
use serde_json::Value;

/// Something a project uses, by the name its package manager knows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Use {
    pub system: &'static str,
    /// In lowercase.
    pub name: String,
    /// Only to develop it, or only for some people.
    pub dev: bool,
}

impl Use {
    /// The ID of the language its package manager is for.
    pub fn language(&self) -> &'static str {
        match self.system {
            "npm" => "javascript",
            "dotnet" => "csharp",
            "go" => "golang",
            other => other,
        }
    }
}

/// Where to look for the text of a file, by its name in lowercase.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Format {
    Npm,
    Cargo,
    Python,
    Requirements,
    Go,
    Gem,
    Composer,
    Pub,
    Java,
    Dotnet,
    Mix,
    Image,
    Workflow,
    Terraform,
    Extension,
}

pub(super) fn format(name: &str, folder: &str) -> Option<Format> {
    let (stem, ending) = name.rsplit_once('.').unwrap_or((name, ""));
    Some(match name {
        "package.json" => Format::Npm,
        "cargo.toml" => Format::Cargo,
        "pyproject.toml" => Format::Python,
        "go.mod" => Format::Go,
        "gemfile" => Format::Gem,
        "composer.json" => Format::Composer,
        "pubspec.yaml" => Format::Pub,
        "build.gradle" | "build.gradle.kts" | "pom.xml" | "libs.versions.toml" => Format::Java,
        "mix.exs" => Format::Mix,
        "manifest.json" => Format::Extension,
        "directory.packages.props" => Format::Dotnet,
        _ if stem.starts_with("requirements") && matches!(ending, "txt" | "in") => {
            Format::Requirements
        }
        _ if matches!(ending, "csproj" | "fsproj") => Format::Dotnet,
        _ if ending == "tf" => Format::Terraform,
        _ if name.starts_with("dockerfile") || ending == "dockerfile" => Format::Image,
        _ if matches!(ending, "yml" | "yaml") => {
            if folder.ends_with(".github/workflows") {
                Format::Workflow
            } else if stem.starts_with("compose") || stem.starts_with("docker-compose") {
                Format::Image
            } else {
                return None;
            }
        }
        _ => return None,
    })
}

/// What stands between the first two quotes.
fn quoted(line: &str) -> Option<&str> {
    let start = line.find(['"', '\''])?;
    let quote = line[start..].chars().next()?;
    line[start + 1..].split(quote).next()
}

/// The name of a Python package, without its version and extras.
fn python(text: &str) -> Option<String> {
    let plain = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
    let text = text.trim_start();
    let name = &text[..text.find(|c| !plain(c)).unwrap_or(text.len())];
    (!name.is_empty() && !name.starts_with('-')).then(|| name.replace(['_', '.'], "-"))
}

fn keys(value: &Value) -> impl Iterator<Item = &String> {
    value.as_object().into_iter().flatten().map(|(key, _)| key)
}

fn cargo(table: &Value, found: &mut Vec<(String, bool)>) {
    for (key, value) in table.as_object().into_iter().flatten() {
        match key.as_str() {
            "dependencies" | "dev-dependencies" | "build-dependencies" => {
                for (name, how) in value.as_object().into_iter().flatten() {
                    // A crate can go by another name here.
                    let name = how["package"].as_str().unwrap_or(name);
                    found.push((name.into(), key != "dependencies"));
                }
            }
            "workspace" | "target" => cargo(value, found),
            _ if key.starts_with("cfg(") => cargo(value, found),
            _ => {}
        }
    }
}

fn pyproject(doc: &Value, found: &mut Vec<(String, bool)>) {
    let mut add = |list: &Value, dev| {
        let texts = list.as_array().into_iter().flatten();
        let names = texts.filter_map(|text| python(text.as_str()?));
        found.extend(names.map(|name| (name, dev)));
    };
    let project = &doc["project"];
    add(&project["dependencies"], false);
    for more in [&project["optional-dependencies"], &doc["dependency-groups"]] {
        for (_, list) in more.as_object().into_iter().flatten() {
            add(list, true);
        }
    }
    let poetry = &doc["tool"]["poetry"];
    found.extend(keys(&poetry["dependencies"]).map(|name| (name.clone(), false)));
    for (_, group) in poetry["group"].as_object().into_iter().flatten() {
        found.extend(keys(&group["dependencies"]).map(|name| (name.clone(), true)));
    }
    // The settings of a tool, such as [tool.ruff], say that it's used.
    found.extend(keys(&doc["tool"]).map(|name| (name.clone(), true)));
}

/// Read what a file asks for. One that can't be read asks for nothing.
pub(super) fn uses(format: Format, text: &str) -> Vec<Use> {
    let mut found: Vec<(String, bool)> = vec![];
    let system = match format {
        Format::Npm => {
            let doc: Value = serde_json::from_str(text).unwrap_or_default();
            for (key, dev) in [
                ("dependencies", false),
                ("optionalDependencies", false),
                ("devDependencies", true),
                ("peerDependencies", true),
            ] {
                found.extend(keys(&doc[key]).map(|name| (name.clone(), dev)));
            }
            "npm"
        }
        Format::Cargo => {
            cargo(&toml::from_str(text).unwrap_or_default(), &mut found);
            "rust"
        }
        Format::Python => {
            pyproject(&toml::from_str(text).unwrap_or_default(), &mut found);
            "python"
        }
        Format::Requirements => {
            let lines = text.lines().filter(|l| !l.trim_start().starts_with('#'));
            found.extend(lines.filter_map(python).map(|name| (name, false)));
            "python"
        }
        Format::Go => {
            for line in text.lines().filter(|line| !line.contains("// indirect")) {
                let line = line.trim().trim_start_matches("require ").trim_start();
                let Some((name, version)) = line.split_once(' ') else {
                    continue;
                };
                if version.starts_with('v') && name.contains('/') {
                    found.push((name.into(), false));
                }
            }
            "go"
        }
        Format::Gem => {
            let gems = text.lines().filter_map(|l| l.trim().strip_prefix("gem "));
            found.extend(gems.filter_map(quoted).map(|name| (name.into(), false)));
            "ruby"
        }
        Format::Composer => {
            let doc: Value = serde_json::from_str(text).unwrap_or_default();
            for (key, dev) in [("require", false), ("require-dev", true)] {
                found.extend(keys(&doc[key]).map(|name| (name.clone(), dev)));
            }
            "php"
        }
        Format::Pub => {
            let doc: Value = serde_saphyr::from_str(text).unwrap_or_default();
            for (key, dev) in [("dependencies", false), ("dev_dependencies", true)] {
                found.extend(keys(&doc[key]).map(|name| (name.clone(), dev)));
            }
            "dart"
        }
        Format::Java => {
            let names = text.split(['"', '\'', '<', '>']).map(str::trim);
            let plain = |c: char| c.is_ascii_alphanumeric() || "._:-".contains(c);
            let names = names.filter(|s| s.contains(['.', '-']) && s.chars().all(plain));
            found.extend(names.map(|name| (name.into(), false)));
            "java"
        }
        Format::Dotnet => {
            for part in text.split(['<', ' ', '\n', '\t']) {
                if part.starts_with("Sdk=") || part.starts_with("Include=") {
                    found.extend(quoted(part).map(|name| (name.into(), false)));
                }
            }
            "dotnet"
        }
        Format::Mix => {
            for line in text.lines() {
                let name = line.trim().strip_prefix("{:").unwrap_or_default();
                if let Some((name, _)) = name.split_once(',') {
                    found.push((name.into(), line.contains("only:")));
                }
            }
            "elixir"
        }
        Format::Image => {
            for line in text.lines() {
                let mut words = line.split_whitespace();
                let first = words.next().unwrap_or_default();
                if !first.eq_ignore_ascii_case("from") && first != "image:" {
                    continue;
                }
                let Some(image) = words.find(|word| !word.starts_with("--")) else {
                    continue;
                };
                let image = image.trim_matches(['"', '\'']);
                let image = image.split('@').next().unwrap_or(image);
                // A port can come before the name, and a tag after it.
                let end = match image.rsplit_once(':') {
                    Some((name, tag)) if !tag.contains('/') => name.len(),
                    _ => image.len(),
                };
                found.push((image[..end].into(), false));
            }
            "docker"
        }
        Format::Workflow => {
            for line in text.lines() {
                let line = line.trim().trim_start_matches("- ").trim_start();
                let Some(action) = line.strip_prefix("uses:") else {
                    continue;
                };
                let action = action.trim().trim_matches(['"', '\'']);
                let name = action.split(['@', ' ']).next().unwrap_or(action);
                found.push((name.into(), true));
            }
            "action"
        }
        Format::Extension => {
            // Web apps have a file with this name too.
            let doc: Value = serde_json::from_str(text).unwrap_or_default();
            if doc["manifest_version"].is_number() {
                found.push(("extension".into(), false));
            }
            "browser"
        }
        Format::Terraform => {
            for line in text.lines() {
                let mut words = line.split_whitespace();
                let (kind, rest) = (words.next(), words.next());
                let Some(name) = rest.and_then(quoted) else {
                    // source = "hashicorp/aws"
                    if kind == Some("source")
                        && let Some(name) = quoted(line)
                        && name.matches('/').count() == 1
                    {
                        found.push((format!("registry.terraform.io/{name}"), false));
                    }
                    continue;
                };
                match kind {
                    Some("resource") => found.push((name.into(), false)),
                    Some("provider") => {
                        let name = format!("registry.terraform.io/hashicorp/{name}");
                        found.push((name, false));
                    }
                    _ => {}
                }
            }
            // The two have names of their own.
            let resources = found.iter().filter(|(name, _)| !name.contains('/'));
            let resources = resources.map(|(name, dev)| Use {
                system: "resource",
                name: name.to_lowercase(),
                dev: *dev,
            });
            let mut all = resources.collect::<Vec<_>>();
            let providers = found.iter().filter(|(name, _)| name.contains('/'));
            all.extend(providers.map(|(name, dev)| Use {
                system: "terraform",
                name: name.to_lowercase(),
                dev: *dev,
            }));
            return all;
        }
    };
    let found = found.into_iter().map(|(name, dev)| Use {
        system,
        name: name.to_lowercase(),
        dev,
    });
    found.collect()
}
