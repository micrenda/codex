use std::ffi::OsString;
use std::path::Path;
use std::path::PathBuf;

pub const CODEX_AUTH_HOME_ENV_VAR: &str = "CODEX_AUTH_HOME";

/// Resolve the CLI credential namespace without changing any other Codex state.
/// An explicit override must identify an existing absolute directory. Resolve it
/// through the filesystem, not lexically, so symlinks followed by `..` keep their
/// meaning and keyring identities cannot change when a directory is created.
pub fn resolve_auth_home(codex_home: &Path) -> std::io::Result<PathBuf> {
    resolve_auth_home_override(codex_home, std::env::var_os(CODEX_AUTH_HOME_ENV_VAR))
}

fn resolve_auth_home_override(
    codex_home: &Path,
    override_home: Option<OsString>,
) -> std::io::Result<PathBuf> {
    let Some(override_home) = override_home else {
        return Ok(codex_home.to_path_buf());
    };
    let home = PathBuf::from(override_home);
    if !home.is_absolute() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "CODEX_AUTH_HOME must be an absolute path to an existing directory",
        ));
    }
    let home = home.canonicalize().map_err(|error| {
        std::io::Error::new(
            error.kind(),
            format!("could not resolve CODEX_AUTH_HOME: {error}"),
        )
    })?;
    if !home.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "CODEX_AUTH_HOME must identify a directory",
        ));
    }
    Ok(home)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unset_preserves_the_original_home_without_creating_it() {
        let root = tempfile::tempdir().unwrap();
        let missing = root.path().join("missing");
        assert_eq!(resolve_auth_home_override(&missing, None).unwrap(), missing);
        assert!(!missing.exists());
    }

    #[test]
    fn explicit_override_does_not_depend_on_codex_home() {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().as_os_str().to_os_string();
        let first = resolve_auth_home_override(Path::new("first"), Some(home.clone())).unwrap();
        let second = resolve_auth_home_override(Path::new("second"), Some(home)).unwrap();
        assert_eq!(first, second);
        assert_eq!(first, root.path().canonicalize().unwrap());
    }

    #[test]
    fn invalid_overrides_never_fall_back_to_codex_home() {
        let root = tempfile::tempdir().unwrap();
        for value in [OsString::new(), OsString::from("relative")] {
            let error = resolve_auth_home_override(root.path(), Some(value)).unwrap_err();
            assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
        }
        let missing = root.path().join("missing").into_os_string();
        assert_eq!(
            resolve_auth_home_override(root.path(), Some(missing))
                .unwrap_err()
                .kind(),
            std::io::ErrorKind::NotFound,
        );
        let file = root.path().join("file");
        std::fs::write(&file, "not a directory").unwrap();
        assert_eq!(
            resolve_auth_home_override(root.path(), Some(file.into_os_string()))
                .unwrap_err()
                .kind(),
            std::io::ErrorKind::InvalidInput,
        );
    }

    #[cfg(unix)]
    #[test]
    fn symlink_parent_components_keep_their_filesystem_meaning() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("real/child")).unwrap();
        std::fs::create_dir_all(root.path().join("real/auth")).unwrap();
        std::fs::create_dir_all(root.path().join("auth")).unwrap();
        std::os::unix::fs::symlink(root.path().join("real/child"), root.path().join("link"))
            .unwrap();
        let selected = root.path().join("link/../auth").into_os_string();
        assert_eq!(
            resolve_auth_home_override(root.path(), Some(selected)).unwrap(),
            root.path().join("real/auth").canonicalize().unwrap(),
        );
    }

    #[cfg(unix)]
    #[test]
    fn missing_nested_symlink_target_is_rejected_until_its_identity_is_stable() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("real")).unwrap();
        std::os::unix::fs::symlink(root.path().join("real"), root.path().join("alias")).unwrap();
        let selected = root.path().join("alias/missing/auth");
        assert!(
            resolve_auth_home_override(root.path(), Some(selected.clone().into_os_string()))
                .is_err()
        );
        std::fs::create_dir_all(&selected).unwrap();
        assert_eq!(
            resolve_auth_home_override(root.path(), Some(selected.into_os_string())).unwrap(),
            root.path()
                .join("real/missing/auth")
                .canonicalize()
                .unwrap(),
        );
    }
}
