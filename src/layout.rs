//! Sidebar width state and its on-disk persistence. No widgets here.

use std::path::{Path, PathBuf};

pub const SIDEBAR_DEFAULT: f64 = 232.0;
pub const SIDEBAR_MIN: f64 = 180.0;
pub const SIDEBAR_MAX: f64 = 420.0;

/// Keep a dragged width inside the allowed range. NaN falls back to the default.
pub fn clamp_sidebar_width(width: f64) -> f64 {
    if width.is_nan() {
        return SIDEBAR_DEFAULT;
    }
    width.clamp(SIDEBAR_MIN, SIDEBAR_MAX)
}

/// A saved width, or the default for anything that is not a number.
pub fn parse_sidebar_width(text: &str) -> f64 {
    text.trim()
        .parse::<f64>()
        .map(clamp_sidebar_width)
        .unwrap_or(SIDEBAR_DEFAULT)
}

fn width_file(config_dir: &Path) -> PathBuf {
    config_dir.join("noir-files").join("sidebar-width")
}

pub fn load_sidebar_width_from(config_dir: &Path) -> f64 {
    std::fs::read_to_string(width_file(config_dir))
        .map(|text| parse_sidebar_width(&text))
        .unwrap_or(SIDEBAR_DEFAULT)
}

/// Persist the width. Failures are silent: it is a preference, not an error.
pub fn save_sidebar_width_to(config_dir: &Path, width: f64) {
    let file = width_file(config_dir);
    if let Some(parent) = file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(file, format!("{}\n", clamp_sidebar_width(width).round()));
}

pub fn load_sidebar_width() -> f64 {
    load_sidebar_width_from(&glib::user_config_dir())
}

pub fn save_sidebar_width(width: f64) {
    save_sidebar_width_to(&glib::user_config_dir(), width);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_is_clamped_to_the_allowed_range() {
        assert_eq!(clamp_sidebar_width(50.0), SIDEBAR_MIN);
        assert_eq!(clamp_sidebar_width(900.0), SIDEBAR_MAX);
        assert_eq!(clamp_sidebar_width(300.0), 300.0);
        assert_eq!(clamp_sidebar_width(f64::NAN), SIDEBAR_DEFAULT);
    }

    #[test]
    fn parse_reads_numbers_and_defaults_on_garbage() {
        assert_eq!(parse_sidebar_width("300\n"), 300.0);
        assert_eq!(parse_sidebar_width("9999"), SIDEBAR_MAX);
        assert_eq!(parse_sidebar_width("wide"), SIDEBAR_DEFAULT);
        assert_eq!(parse_sidebar_width(""), SIDEBAR_DEFAULT);
    }

    #[test]
    fn saved_width_round_trips_through_the_config_dir() {
        let dir = std::env::temp_dir().join(format!("noir-files-layout-{}", std::process::id()));
        assert_eq!(load_sidebar_width_from(&dir), SIDEBAR_DEFAULT);
        save_sidebar_width_to(&dir, 301.4);
        assert_eq!(load_sidebar_width_from(&dir), 301.0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
