//! List/grid view state and its on-disk persistence. No widgets here.

use std::path::{Path, PathBuf};

/// The two file views. Anything but `grid` reads back as `List`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    List,
    Grid,
}

/// `grid` gives `Grid`; every other value (including garbage) is `List`.
pub fn parse_view(text: &str) -> View {
    if text == "grid" {
        View::Grid
    } else {
        View::List
    }
}

/// Config file holding `list` or `grid`.
pub fn view_file(config_dir: &Path) -> PathBuf {
    config_dir.join("noir-files").join("view")
}

/// Load the persisted view, defaulting to `List`.
pub fn load_view_from(config_dir: &Path) -> View {
    std::fs::read_to_string(view_file(config_dir))
        .map(|text| parse_view(text.trim()))
        .unwrap_or(View::List)
}

/// Persist the view, creating the config dir. Failures are silent:
/// the view is a preference, never an error.
pub fn save_view_to(config_dir: &Path, view: View) {
    let text = match view {
        View::Grid => "grid",
        View::List => "list",
    };
    let file = view_file(config_dir);
    if let Some(parent) = file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(file, format!("{text}\n"));
}

/// Load the persisted view from the user config dir.
pub fn load_view() -> View {
    load_view_from(&glib::user_config_dir())
}

/// Persist the view to the user config dir.
pub fn save_view(view: View) {
    save_view_to(&glib::user_config_dir(), view);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_parses_to_grid_and_anything_else_to_list() {
        assert_eq!(parse_view("grid"), View::Grid);
        assert_eq!(parse_view("list"), View::List);
        assert_eq!(parse_view(""), View::List);
        assert_eq!(parse_view("GRID"), View::List);
        assert_eq!(parse_view("grid\n"), View::List);
    }

    #[test]
    fn view_round_trips_through_a_config_dir() {
        let dir = std::env::temp_dir().join(format!("noir-files-view-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(load_view_from(&dir), View::List);
        save_view_to(&dir, View::Grid);
        assert_eq!(load_view_from(&dir), View::Grid);
        save_view_to(&dir, View::List);
        assert_eq!(load_view_from(&dir), View::List);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn garbage_view_file_falls_back_to_list() {
        let dir = std::env::temp_dir().join(format!("noir-files-garbage-{}", std::process::id()));
        let file = view_file(&dir);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "table\n").unwrap();
        assert_eq!(load_view_from(&dir), View::List);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
