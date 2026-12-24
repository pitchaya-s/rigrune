//! Which repository a folder belongs to. Agents often work in a linked Git
//! worktree, a second checkout made for one task and deleted after it.
use crate::inventory::read_text;
use std::path::{Path, PathBuf};

/// The repository's main folder, and where `folder` is inside it. A home kept
/// in Git, as some dotfiles are, doesn't make everything in it one project.
pub(super) fn find(home: &Path, folder: &Path) -> Option<(PathBuf, PathBuf)> {
    if !folder.is_absolute() {
        return None;
    }
    let folder = without_claude_worktree(home, folder);
    let root = folder
        .ancestors()
        .take_while(|path| *path != home)
        .find(|path| path.join(".git").exists())?;
    let inside = folder.strip_prefix(root).ok()?.to_owned();
    Some((linked(root).unwrap_or_else(|| root.to_owned()), inside))
}

/// Claude Code puts worktrees in the repository. The path alone says which
/// one, so this also works after the worktree is gone.
fn without_claude_worktree(home: &Path, folder: &Path) -> PathBuf {
    let parts: Vec<_> = folder.iter().collect();
    let at = parts
        .windows(3)
        .position(|w| w[0] == ".claude" && w[1] == "worktrees");
    if let Some(at) = at {
        let root: PathBuf = parts[..at].iter().collect();
        if root != home {
            return root.join(parts[at + 3..].iter().collect::<PathBuf>());
        }
    }
    folder.to_owned()
}

/// The main folder of the repository that `root` is a worktree of. A worktree
/// has a `.git` file that names its record, `<repository>/worktrees/<id>`.
fn linked(root: &Path) -> Option<PathBuf> {
    let text = read_text(&root.join(".git")).ok()?;
    let record = root.join(text.trim().strip_prefix("gitdir:")?.trim());
    let records = record.parent().filter(|path| path.ends_with("worktrees"))?;
    let git = records.parent()?.canonicalize().ok()?;
    Some(if git.ends_with(".git") || git.ends_with(".bare") {
        git.parent()?.to_owned()
    } else {
        git
    })
}

/// The same folder in the repository's main checkout.
pub(super) fn main(home: &Path, folder: &Path) -> PathBuf {
    match find(home, folder) {
        Some((root, inside)) if inside.as_os_str().is_empty() => root,
        Some((root, inside)) => root.join(inside),
        None => folder.to_owned(),
    }
}

/// What to call the project that a session in `folder` worked on.
pub(super) fn name(home: &Path, folder: &str) -> String {
    let folder = Path::new(folder);
    let root = find(home, folder).map(|(root, _)| root);
    let name = root.as_deref().unwrap_or(folder).file_name();
    let name = name.and_then(|name| name.to_str()).unwrap_or("Unknown");
    // A bare repository, `shop.git`, has only worktrees.
    name.strip_suffix(".git").unwrap_or(name).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Result;
    use std::fs;

    #[test]
    fn worktrees_and_subfolders_belong_to_their_repository() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let home = temp.path().canonicalize()?;
        let worktree = |folder: &str, record: &str| -> Result<()> {
            fs::create_dir_all(home.join(folder))?;
            Ok(fs::write(
                home.join(folder).join(".git"),
                format!("gitdir: {record}\n"),
            )?)
        };
        let main_record = home.join("code/shop/.git/worktrees/x");
        for dir in [
            ".git",
            "notes",
            "code/shop/.git/worktrees/x",
            "code/api.git/worktrees/y",
        ] {
            fs::create_dir_all(home.join(dir))?;
        }
        worktree("code/shop-search", &main_record.display().to_string())?;
        // Newer versions of Git can keep these paths relative.
        worktree("code/shop-cart", "../shop/.git/worktrees/x")?;
        worktree("code/api-main", "../api.git/worktrees/y")?;
        worktree("code/shop/vendor/lib", "../../.git/modules/lib")?;
        for (folder, project, same) in [
            ("code/shop", "shop", "code/shop"),
            ("code/shop/packages/web", "shop", "code/shop/packages/web"),
            ("code/shop-search/src", "shop", "code/shop/src"),
            ("code/shop-cart", "shop", "code/shop"),
            // Deleted after its task.
            (
                "code/shop/.claude/worktrees/gone/src",
                "shop",
                "code/shop/src",
            ),
            ("code/api-main", "api", "code/api.git"),
            ("code/shop/vendor/lib", "lib", "code/shop/vendor/lib"),
            // Home is a repository here, but not everyone's project.
            ("notes", "notes", "notes"),
            (".claude/worktrees/x", "x", ".claude/worktrees/x"),
        ] {
            let folder = home.join(folder);
            assert_eq!(name(&home, &folder.to_string_lossy()), project);
            assert_eq!(main(&home, &folder), home.join(same));
        }
        // Gemini CLI once recorded only a name.
        assert_eq!(name(&home, "shop"), "shop");
        assert_eq!(name(&home, ""), "Unknown");
        Ok(())
    }
}
