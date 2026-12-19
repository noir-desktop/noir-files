//! Pure file-operation rules: name validation and destination checks.
//! The real GIO calls live in the UI; this module is unit-testable.

use std::fmt;
use std::path::{Path, PathBuf};

/// Why a file name or destination was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameError {
    Empty,
    ContainsSlash,
    Exists,
}

impl fmt::Display for NameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "Name is empty"),
            Self::ContainsSlash => write!(f, "Name cannot contain /"),
            Self::Exists => write!(f, "A file with this name exists"),
        }
    }
}

/// Check a new file or folder name against the sibling names.
pub fn validate_name(name: &str, existing: &[&str]) -> Result<(), NameError> {
    if name.trim().is_empty() {
        return Err(NameError::Empty);
    }
    if name.contains('/') {
        return Err(NameError::ContainsSlash);
    }
    if existing.contains(&name) {
        return Err(NameError::Exists);
    }
    Ok(())
}

/// Destination path for a copy/move, or `Exists` when taken.
pub fn unique_target(dest_dir: &Path, name: &str) -> Result<PathBuf, NameError> {
    let target = dest_dir.join(name);
    if std::fs::symlink_metadata(&target).is_ok() {
        return Err(NameError::Exists);
    }
    Ok(target)
}

/// Whether a GIO failure means the destination name was already taken.
pub fn already_exists(err: &glib::Error) -> bool {
    err.kind::<gio::IOErrorEnum>() == Some(gio::IOErrorEnum::Exists)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_names_pass_and_bad_names_fail() {
        assert_eq!(validate_name("notes", &[]), Ok(()));
        assert_eq!(validate_name("my file (2).txt", &["other"]), Ok(()));
        assert_eq!(validate_name("", &[]), Err(NameError::Empty));
        assert_eq!(validate_name("   ", &[]), Err(NameError::Empty));
        assert_eq!(validate_name("a/b", &[]), Err(NameError::ContainsSlash));
        assert_eq!(
            validate_name("taken", &["taken", "other"]),
            Err(NameError::Exists)
        );
        assert_eq!(validate_name("Taken", &["taken"]), Ok(()));
    }

    #[test]
    fn error_messages_match_the_dialog_text() {
        assert_eq!(NameError::Empty.to_string(), "Name is empty");
        assert_eq!(
            NameError::ContainsSlash.to_string(),
            "Name cannot contain /"
        );
        assert_eq!(
            NameError::Exists.to_string(),
            "A file with this name exists"
        );
    }

    #[test]
    fn unique_target_joins_or_reports_exists() {
        let dir = std::env::temp_dir().join(format!("noir-ops-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("taken.txt"), b"x").unwrap();
        assert_eq!(unique_target(&dir, "fresh.txt"), Ok(dir.join("fresh.txt")));
        assert_eq!(unique_target(&dir, "taken.txt"), Err(NameError::Exists));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn exists_errors_detected_by_domain() {
        let err = glib::Error::new(gio::IOErrorEnum::Exists, "exists");
        assert!(already_exists(&err));
        let other = glib::Error::new(gio::IOErrorEnum::Failed, "boom");
        assert!(!already_exists(&other));
    }
}
