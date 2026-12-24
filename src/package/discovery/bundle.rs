//! The packages a project file asks for: which skills, agents, commands and
//! hooks they have, from GitHub or from the project's own folders.
use super::*;
use crate::package::project::{Left, MANIFEST, OWN, Piece, Source, needs_packages};

/// Folders of a project that hold no resources of its own.
const SKIPPED: [&str; 5] = [".git", "node_modules", "apm_modules", "target", "vendor"];

/// What several packages from one place have.
#[derive(Clone, Default)]
pub(in crate::package) struct Bundle {
    pub pieces: Vec<Piece>,
    pub left: Vec<Left>,
    /// Something in it couldn't be read.
    pub partial: bool,
}

/// Everything that `sources` ask for in one repository at one commit.
pub(in crate::package) fn github(
    repo: &str,
    reference: Option<&str>,
    sources: &[&Source],
    locked: bool,
) -> Result<Bundle> {
    let commit = reference.map(|name| commit(repo, name)).transpose()?;
    let rev = commit.as_deref().unwrap_or("HEAD");
    let tree = repository(repo, rev, true).or_else(|error| match sources {
        // One folder of a repository that is too large to download.
        [one] if one.path != "." => {
            Repository::tree(repo, rev, Some(index_folder(&one.path))).map(Arc::new)
        }
        _ => Err(error),
    })?;
    Ok(tree.bundle(sources, locked))
}

/// What a project keeps in its own folders. It has no revisions to follow.
pub(in crate::package) fn local(
    project: &Path,
    sources: &[&Source],
    locked: bool,
) -> Result<Bundle> {
    let name = project.file_name().and_then(|name| name.to_str());
    let mut tree = Repository {
        repo: format!("project/{}", name.unwrap_or("project")),
        ..Default::default()
    };
    let mut limit = 32 * 1024 * 1024;
    for source in sources {
        // Its own resources are all in one folder.
        let base = if source.path == "." {
            OWN
        } else {
            &source.path
        };
        tree.gather(project, base, 0, &mut limit)?;
    }
    let mut bundle = tree.bundle(sources, locked);
    for piece in &mut bundle.pieces {
        piece.package.origin = None;
        piece.package.paths.clear();
        piece.from = None;
    }
    Ok(bundle)
}

/// The commit that a branch, a tag or a short hash stands for.
fn commit(repo: &str, reference: &str) -> Result<String> {
    if valid_revision(reference) {
        return Ok(reference.into());
    }
    ensure!(
        valid_repo(repo) && valid_folder(reference) && !reference.starts_with('-'),
        "Invalid Git reference {reference}"
    );
    let reference = encode_path(reference);
    let url = format!("https://api.github.com/repos/{repo}/commits/{reference}");
    let doc: Value = serde_json::from_slice(&fetch(&url, 3_000_000)?)?;
    let sha = doc["sha"].as_str().filter(|sha| valid_revision(sha));
    Ok(sha.context("Missing commit")?.to_owned())
}

impl Repository {
    /// Read a folder of a project. Links stay out, as in a repository.
    fn gather(&mut self, root: &Path, path: &str, depth: usize, limit: &mut usize) -> Result<()> {
        let place = root.join(path);
        let Ok(meta) = std::fs::symlink_metadata(&place) else {
            return Ok(());
        };
        if self.files.contains_key(path) {
            return Ok(());
        }
        if meta.is_dir() {
            ensure!(depth < 16, "{path} has too many folders inside each other");
            for entry in std::fs::read_dir(&place)? {
                let name = entry?.file_name();
                let name = name.to_str().context("Unsupported file name")?;
                if !SKIPPED.contains(&name) && name != ".DS_Store" {
                    self.gather(root, &within(path, name), depth + 1, limit)?;
                }
            }
            return Ok(());
        }
        let size = meta.is_file().then_some(meta.len());
        self.add(path.into(), size)?;
        if size.is_some_and(|size| size <= 2_000_000) {
            let bytes = crate::inventory::read_bytes(&place)?;
            *limit = limit
                .checked_sub(bytes.len())
                .context("The project's own packages exceed 32 MB")?;
            use std::os::unix::fs::PermissionsExt;
            if meta.permissions().mode() & 0o111 != 0 {
                self.executables.insert(path.into());
            }
            self.contents.insert(path.into(), bytes);
        }
        Ok(())
    }

    fn bundle(&self, sources: &[&Source], locked: bool) -> Bundle {
        let mut bundle = Bundle::default();
        let mut paths = BTreeSet::new();
        for source in sources {
            paths.extend(self.chosen(source, &mut bundle.left));
            if !locked {
                let file = within(&source.path, MANIFEST);
                let read = |file: &String| self.files.get(file)?.is_some().then_some(());
                let own = source.repo.is_none() && source.path == ".";
                if !own
                    && read(&file).is_some()
                    && self
                        .read(".", &file)
                        .is_ok_and(|text| needs_packages(&text))
                {
                    bundle.left.push(Left::new(
                        format!("What {} needs", source.title()),
                        "It names other packages. Run apm install once, so that apm.lock.yaml lists them",
                    ));
                }
            }
            for server in self.servers(&source.path) {
                bundle.left.push(Left::new(
                    server["name"].as_str().unwrap_or_default(),
                    format!(
                        "This MCP server comes with {}. Add it with rigrune mcp add if you want it",
                        source.title()
                    ),
                ));
            }
        }
        for path in paths {
            let one = BTreeSet::from([path.clone()]);
            let made = self.package(one.clone()).and_then(|package| {
                package.check()?;
                Ok((package, self.abilities(&one)?))
            });
            match made {
                Ok((package, abilities)) => bundle.pieces.push(Piece {
                    package,
                    abilities,
                    from: Some(self.repo.clone()),
                }),
                Err(error) => {
                    bundle.partial = true;
                    bundle.left.push(Left::new(path, format!("{error:#}")));
                }
            }
        }
        bundle
    }

    /// The resources that a package has for harnesses, as APM finds them.
    fn chosen(&self, source: &Source, left: &mut Vec<Left>) -> BTreeSet<String> {
        let base = &*source.path;
        let mut miss = |name: String, why: &str| left.push(Left::new(name, why));
        const INSTRUCTIONS: &str = "RigRune doesn't install instructions. apm compile adds them to AGENTS.md and CLAUDE.md";
        if matches!(self.files.get(base), Some(Some(_))) {
            if self.document(base).is_some() {
                return BTreeSet::from([base.into()]);
            }
            let why = match base.ends_with(".instructions.md") {
                true => INSTRUCTIONS,
                false => "RigRune can't install a single file of this kind",
            };
            miss(source.title(), why);
            return BTreeSet::new();
        }
        let own = within(base, OWN) + "/";
        let mut found = if source.skills.is_none() && self.paths.contains(base) {
            BTreeSet::from([base.to_owned()])
        } else if self.files.keys().any(|file| file.starts_with(&own)) {
            for file in self.files.keys() {
                let rest = file.strip_prefix(&own).unwrap_or_default();
                if rest.starts_with("instructions/") && rest.ends_with(".md") {
                    let name = file.rsplit('/').next().unwrap_or(file);
                    miss(name.into(), INSTRUCTIONS);
                }
            }
            let documents = self.documents();
            let all = self.paths.iter().map(String::as_str);
            let all = all.chain(documents.into_keys());
            let hooks = within(base, "hooks") + "/";
            all.filter(|path| path.starts_with(&own) || path.starts_with(&hooks))
                .map(str::to_owned)
                .collect()
        } else {
            self.usual(base).into_iter().map(str::to_owned).collect()
        };
        if let Some(names) = &source.skills {
            let ends = |path: &str, name: &str| {
                path == name || path.strip_suffix(name).is_some_and(|p| p.ends_with('/'))
            };
            for name in names {
                if !found.iter().any(|path| ends(path, name)) {
                    let name = format!("{}/{name}", source.title());
                    miss(name, "This package has no skill with this name");
                }
            }
            found.retain(|path| {
                self.paths.contains(path) && names.iter().any(|name| ends(path, name))
            });
        } else if found.is_empty() && source.path != "." {
            miss(source.title(), "It has nothing RigRune can install");
        }
        found
    }
}
