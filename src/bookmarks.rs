//! GTK bookmarks (`~/.config/gtk-3.0/bookmarks`, shared with Nautilus).
//! Pure parsing plus small atomic file IO. No widgets here.

use std::path::{Path, PathBuf};

/// One line of the bookmarks file: understood entries or opaque text
/// the app preserves byte for byte.
#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    /// `uri` plus its optional label.
    Entry { uri: String, label: Option<String> },
    /// Blank lines and lines without `://`: kept, never shown.
    Other(String),
}

/// Parse the file: `uri` runs to the first space, the rest is the label.
/// URIs may be percent-encoded and the last line may lack a newline.
pub fn parse(text: &str) -> Vec<Row> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut lines: Vec<&str> = text.split('\n').collect();
    if text.ends_with('\n') {
        // Drop the phantom line after the trailing newline, keep real blanks.
        lines.pop();
    }
    lines
        .into_iter()
        .map(|line| {
            let (uri, label) = match line.split_once(' ') {
                Some((uri, rest)) => (uri, Some(rest)),
                None => (line, None),
            };
            if uri.contains("://") && !uri.contains(char::is_whitespace) {
                Row::Entry {
                    uri: uri.to_string(),
                    label: label.filter(|label| !label.is_empty()).map(str::to_string),
                }
            } else {
                Row::Other(line.to_string())
            }
        })
        .collect()
}

/// Join rows back into file text.
pub fn serialize(rows: &[Row]) -> String {
    let mut text = String::new();
    for row in rows {
        match row {
            Row::Entry { uri, label } => {
                text.push_str(uri);
                if let Some(label) = label {
                    text.push(' ');
                    text.push_str(label);
                }
            }
            Row::Other(line) => text.push_str(line),
        }
        text.push('\n');
    }
    text
}

/// Label for a bookmark row: the file label, `~/x` under Home, or the
/// folder name outside of it.
pub fn display_label(uri: &str, label: Option<&str>, home: &Path) -> String {
    if let Some(label) = label
        && !label.is_empty()
    {
        return label.to_string();
    }
    if let Some(rest) = uri
        .strip_prefix("file://")
        .and_then(|path| Path::new(path).strip_prefix(home).ok())
    {
        if rest.as_os_str().is_empty() {
            return "Home".to_string();
        }
        return format!("~/{}", rest.to_string_lossy());
    }
    match uri.rsplit('/').next() {
        Some(name) if !name.is_empty() => name.to_string(),
        _ => uri.to_string(),
    }
}

/// Append `uri` unless already listed. Returns true when added.
pub fn add(rows: &mut Vec<Row>, uri: &str) -> bool {
    let listed = rows.iter().any(|row| match row {
        Row::Entry { uri: existing, .. } => existing == uri,
        Row::Other(_) => false,
    });
    if listed {
        return false;
    }
    rows.push(Row::Entry {
        uri: uri.to_string(),
        label: None,
    });
    true
}

/// Remove `uri`. Returns true when something was removed.
pub fn remove(rows: &mut Vec<Row>, uri: &str) -> bool {
    let before = rows.len();
    rows.retain(|row| match row {
        Row::Entry { uri: existing, .. } => existing != uri,
        Row::Other(_) => true,
    });
    rows.len() != before
}

/// Bookmarks file, honoring `XDG_CONFIG_HOME`.
pub fn file_path() -> PathBuf {
    glib::user_config_dir().join("gtk-3.0").join("bookmarks")
}

/// Read and parse the file. Missing files read as empty.
pub fn load() -> Result<Vec<Row>, std::io::Error> {
    match std::fs::read_to_string(file_path()) {
        Ok(text) => Ok(parse(&text)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(err) => Err(err),
    }
}

/// Atomically replace the file (temp file plus rename).
pub fn save(rows: &[Row]) -> Result<(), std::io::Error> {
    save_to(&file_path(), rows)
}

/// Atomically replace `path` (temp file plus rename).
pub fn save_to(path: &Path, rows: &[Row]) -> Result<(), std::io::Error> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temp = path.with_extension(format!("tmp-{}", std::process::id()));
    std::fs::write(&temp, serialize(rows))?;
    std::fs::rename(&temp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "file:///home/user/hub ~/hub\nfile:///home/user/ideas\n\nsftp://host/share Work\nnot a bookmark\nfile:///tmp/x";

    #[test]
    fn parse_covers_labels_spaces_encoding_and_missing_newline() {
        let rows = parse(SAMPLE);
        assert_eq!(
            rows,
            vec![
                Row::Entry {
                    uri: "file:///home/user/hub".to_string(),
                    label: Some("~/hub".to_string()),
                },
                Row::Entry {
                    uri: "file:///home/user/ideas".to_string(),
                    label: None,
                },
                Row::Other(String::new()),
                Row::Entry {
                    uri: "sftp://host/share".to_string(),
                    label: Some("Work".to_string()),
                },
                Row::Other("not a bookmark".to_string()),
                Row::Entry {
                    uri: "file:///tmp/x".to_string(),
                    label: None,
                },
            ]
        );
    }

    #[test]
    fn labels_with_spaces_survive_the_round_trip() {
        let rows = parse("file:///x/my%20docs My Docs 2026\n");
        assert_eq!(
            rows,
            vec![Row::Entry {
                uri: "file:///x/my%20docs".to_string(),
                label: Some("My Docs 2026".to_string()),
            }]
        );
        assert_eq!(serialize(&rows), "file:///x/my%20docs My Docs 2026\n");
    }

    #[test]
    fn display_label_prefers_the_file_label_then_home_then_name() {
        let home = Path::new("/home/user");
        assert_eq!(
            display_label("file:///home/user/hub", Some("Work"), home),
            "Work"
        );
        assert_eq!(display_label("file:///home/user/hub", None, home), "~/hub");
        assert_eq!(display_label("file:///tmp", None, home), "tmp");
        assert_eq!(display_label("sftp://host/share", None, home), "share");
    }

    #[test]
    fn add_skips_duplicates_and_remove_reports() {
        let mut rows = parse("file:///a\n");
        assert!(add(&mut rows, "file:///b"));
        assert!(!add(&mut rows, "file:///a"));
        assert_eq!(serialize(&rows), "file:///a\nfile:///b\n");
        assert!(remove(&mut rows, "file:///a"));
        assert!(!remove(&mut rows, "file:///missing"));
        assert_eq!(serialize(&rows), "file:///b\n");
    }

    #[test]
    fn save_is_atomic_and_load_reads_it_back() {
        let dir = std::env::temp_dir().join(format!("noir-bookmarks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let rows = parse("file:///a Label\n\nfile:///b\n");
        save_to(&dir.join("bookmarks"), &rows).unwrap();
        let back = std::fs::read_to_string(dir.join("bookmarks")).unwrap();
        assert_eq!(back, "file:///a Label\n\nfile:///b\n");
        assert!(parse(&back) == rows);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
