//! Well-known places: Home, special dirs and breadcrumbs. No widgets here.

use std::path::{Path, PathBuf};

/// A labeled local folder for the sidebar.
#[derive(Debug, Clone, PartialEq)]
pub struct SpecialDir {
    /// Native folder name without `~/` (e.g. `Documents` or `Documentos`).
    pub label: String,
    /// Dedicated symbolic icon name for this special folder.
    pub icon_name: &'static str,
    /// Absolute path.
    pub path: PathBuf,
}

/// Whether `path` is under the folders where desktops mount drives:
/// `/run/media/<user>/...` (udisks) or `/media/...`.
pub fn is_media_mount_path(path: &str) -> bool {
    ["/run/media/", "/media/"]
        .iter()
        .any(|root| path.strip_prefix(root).is_some_and(|rest| !rest.is_empty()))
}

/// Home directory.
pub fn home_dir() -> PathBuf {
    glib::home_dir()
}

/// Special folders that exist on disk: Desktop, Documents, Downloads, ...
pub fn special_dirs() -> Vec<SpecialDir> {
    use glib::UserDirectory::{Desktop, Documents, Downloads, Music, Pictures, Videos};
    [
        (Desktop, "user-desktop-symbolic"),
        (Documents, "folder-documents-symbolic"),
        (Downloads, "folder-download-symbolic"),
        (Pictures, "folder-pictures-symbolic"),
        (Music, "folder-music-symbolic"),
        (Videos, "folder-videos-symbolic"),
    ]
    .into_iter()
    .filter_map(|(kind, icon_name)| {
        let path = glib::user_special_dir(kind)?;
        if !path.is_dir() {
            return None;
        }
        let label = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| dir_label(&path));
        Some(SpecialDir {
            label,
            icon_name,
            path,
        })
    })
    .collect()
}

/// `~/hub` for folders under Home, the folder name outside of it.
pub fn dir_label(path: &Path) -> String {
    let home = home_dir();
    match path.strip_prefix(&home) {
        Ok(rest) if rest.as_os_str().is_empty() => "Home".to_string(),
        Ok(rest) => format!("~/{}", rest.to_string_lossy()),
        Err(_) => path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string_lossy().into_owned()),
    }
}

/// Segments with their accumulated paths for the clickable path bar.
/// `/home/user/a/b` becomes Home, a, b; `/` gives just the root.
pub fn breadcrumb(path: &Path) -> Vec<(String, PathBuf)> {
    let home = home_dir();
    if let Ok(rest) = path.strip_prefix(&home) {
        let mut crumbs = vec![("Home".to_string(), home.clone())];
        let mut accumulated = home;
        for component in rest.components().filter_map(|c| match c {
            std::path::Component::Normal(name) => Some(name),
            _ => None,
        }) {
            accumulated.push(component);
            crumbs.push((
                component.to_string_lossy().into_owned(),
                accumulated.clone(),
            ));
        }
        return crumbs;
    }
    let mut crumbs = Vec::new();
    let mut accumulated = PathBuf::from("/");
    crumbs.push(("/".to_string(), accumulated.clone()));
    for component in path.components().filter_map(|c| match c {
        std::path::Component::Normal(name) => Some(name),
        _ => None,
    }) {
        accumulated.push(component);
        crumbs.push((
            component.to_string_lossy().into_owned(),
            accumulated.clone(),
        ));
    }
    crumbs
}

#[cfg(test)]
mod tests {
    #[test]
    fn media_paths_are_the_places_desktops_mount_drives() {
        assert!(is_media_mount_path("/run/media/user/ROMS-128GB"));
        assert!(is_media_mount_path("/media/user/USB"));
        assert!(!is_media_mount_path("/"));
        assert!(!is_media_mount_path("/home/user"));
        assert!(!is_media_mount_path("/run/mediabox"));
        assert!(!is_media_mount_path("/run/media"));
    }

    use super::*;

    #[test]
    fn home_is_a_real_directory() {
        assert!(home_dir().is_dir());
    }

    #[test]
    fn special_dirs_exist_and_carry_native_labels_and_icons() {
        for dir in special_dirs() {
            assert!(dir.path.is_dir(), "{} is missing", dir.path.display());
            assert!(!dir.label.is_empty());
            assert!(
                !dir.label.starts_with("~/"),
                "unexpected tilde in {}",
                dir.label
            );
            assert!(!dir.icon_name.is_empty());
        }
    }

    #[test]
    fn dir_label_collapses_home() {
        let home = home_dir();
        assert_eq!(dir_label(&home), "Home");
        assert_eq!(dir_label(&home.join("hub")), "~/hub");
        assert_eq!(dir_label(Path::new("/tmp")), "tmp");
    }

    #[test]
    fn breadcrumb_accumulates_paths() {
        let home = home_dir();
        let crumbs = breadcrumb(&home.join("a").join("b"));
        assert_eq!(
            crumbs,
            vec![
                ("Home".to_string(), home.clone()),
                ("a".to_string(), home.join("a")),
                ("b".to_string(), home.join("a").join("b")),
            ]
        );
    }

    #[test]
    fn breadcrumb_of_root_is_just_the_root() {
        assert_eq!(
            breadcrumb(Path::new("/")),
            vec![("/".to_string(), PathBuf::from("/"))]
        );
    }

    #[test]
    fn breadcrumb_outside_home_starts_at_root() {
        assert_eq!(
            breadcrumb(Path::new("/tmp/x")),
            vec![
                ("/".to_string(), PathBuf::from("/")),
                ("tmp".to_string(), PathBuf::from("/tmp")),
                ("x".to_string(), PathBuf::from("/tmp/x")),
            ]
        );
    }
}
