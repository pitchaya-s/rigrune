//! Locate system tools without trusting PATH. A tool is accepted only from a
//! fixed list of system directories, and only when the resolved executable is
//! root-owned and not writable by group or others. This keeps PATH hijacking
//! out while supporting layouts such as NixOS, where nothing lives in /usr/bin.
use std::{
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

const DIRECTORIES: [&str; 5] = [
    "/usr/bin",
    "/bin",
    "/usr/local/bin",
    "/run/current-system/sw/bin",
    "/nix/var/nix/profiles/default/bin",
];

fn trusted(path: &Path) -> bool {
    let Ok(real) = path.canonicalize() else {
        return false;
    };
    let Ok(meta) = real.metadata() else {
        return false;
    };
    meta.is_file() && meta.uid() == 0 && meta.mode() & 0o022 == 0 && meta.mode() & 0o111 != 0
}

/// Return the first trusted copy of `name`. When none exists, return the
/// conventional /usr/bin path so the caller reports the usual "not found".
pub(crate) fn tool(name: &str) -> PathBuf {
    find(name, &DIRECTORIES).unwrap_or_else(|| Path::new("/usr/bin").join(name))
}

/// Whether a trusted copy of `name` is installed.
pub(crate) fn has(name: &str) -> bool {
    find(name, &DIRECTORIES).is_some()
}

fn find(name: &str, directories: &[&str]) -> Option<PathBuf> {
    debug_assert!(!name.contains('/'));
    directories
        .iter()
        .map(|dir| Path::new(dir).join(name))
        .find(|path| trusted(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn system_tools_resolve_from_root_owned_directories() {
        let sh = tool("sh");
        assert!(sh.is_absolute() && trusted(&sh));
        assert!(!has("rigrune-definitely-missing-tool"));
        assert_eq!(
            tool("rigrune-definitely-missing-tool"),
            Path::new("/usr/bin/rigrune-definitely-missing-tool")
        );
    }

    #[test]
    fn user_owned_or_writable_files_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("curl");
        std::fs::write(&fake, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        // A file the current user owns is never trusted unless we run as root.
        if rustix::process::getuid().as_raw() != 0 {
            assert!(!trusted(&fake));
            assert_eq!(find("curl", &[dir.path().to_str().unwrap()]), None);
        }
    }
}
