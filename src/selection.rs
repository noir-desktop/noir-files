//! Pure multi-selection helpers: pill text and dialog labels.
//! No GTK here, so this module is unit-testable without a display.

use crate::fsmodel::{Entry, format_size};

/// Pill text and detail for the current selection.
/// One item keeps the old `'"name" selected'` text; several items
/// report the count and the summed file size (folders add nothing).
/// With only folders selected the detail is the folder count.
pub fn summary(entries: &[Entry]) -> (String, String) {
    match entries {
        [] => (String::new(), String::new()),
        [only] => (
            format!("\"{}\" selected", only.name),
            format!("({})", only.display_size()),
        ),
        many => {
            let text = format!("{} items selected", many.len());
            let files_size: u64 = many
                .iter()
                .filter(|entry| !entry.is_dir)
                .map(|entry| entry.size_bytes)
                .sum();
            let has_files = many.iter().any(|entry| !entry.is_dir);
            let detail = if has_files {
                format!("({})", format_size(files_size))
            } else {
                format!("({} folders)", many.len())
            };
            (text, detail)
        }
    }
}

/// Positions to keep when inverting: every position in `0..total`
/// that is not in `selected`.
pub fn invert(selected: &[u32], total: u32) -> Vec<u32> {
    (0..total).filter(|pos| !selected.contains(pos)).collect()
}

/// Label for the Trash confirmation: `"name"` for one item,
/// `N items` for several.
pub fn trash_label(entries: &[Entry]) -> String {
    match entries {
        [] => "0 items".to_string(),
        [only] => format!("\"{}\"", only.name),
        many => format!("{} items", many.len()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_file_keeps_the_old_pill_text() {
        let entries = vec![Entry::file("README.md", 2100, 0)];
        assert_eq!(
            summary(&entries),
            ("\"README.md\" selected".to_string(), "(2.1 kB)".to_string())
        );
    }

    #[test]
    fn several_files_sum_their_sizes() {
        let entries = vec![
            Entry::file("a.txt", 11_000, 0),
            Entry::file("b.txt", 2_100, 0),
            Entry::file("c.txt", 1_100, 0),
        ];
        assert_eq!(
            summary(&entries),
            ("3 items selected".to_string(), "(14.2 kB)".to_string())
        );
    }

    #[test]
    fn one_folder_shows_its_item_count() {
        let entries = vec![Entry::dir("docs", 3, 0)];
        assert_eq!(
            summary(&entries),
            ("\"docs\" selected".to_string(), "(3 items)".to_string())
        );
    }

    #[test]
    fn trash_label_quotes_one_name_and_counts_several() {
        assert_eq!(
            trash_label(&[Entry::file("README.md", 10, 0)]),
            "\"README.md\""
        );
        assert_eq!(
            trash_label(&[
                Entry::file("a", 1, 0),
                Entry::file("b", 1, 0),
                Entry::file("c", 1, 0),
            ]),
            "3 items"
        );
    }

    #[test]
    fn invert_covers_empty_full_and_partial_sets() {
        assert_eq!(invert(&[], 0), Vec::<u32>::new());
        assert_eq!(invert(&[], 3), vec![0, 1, 2]);
        assert_eq!(invert(&[0, 1, 2], 3), Vec::<u32>::new());
        assert_eq!(invert(&[0, 2], 5), vec![1, 3, 4]);
    }

    #[test]
    fn only_folders_show_the_folder_count() {
        let entries = vec![Entry::dir("a", 1, 0), Entry::dir("b", 2, 0)];
        assert_eq!(
            summary(&entries),
            ("2 items selected".to_string(), "(2 folders)".to_string())
        );
    }
}
