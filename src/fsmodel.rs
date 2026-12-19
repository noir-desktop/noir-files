//! Pure file-listing model: entries, sorting, filtering and display formatting.
//! No GTK here, so this module is unit-testable without a display.

/// One row in the file list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// File name as shown (`README.md`).
    pub name: String,
    /// Full URI (`file:///home/user/README.md`, `trash:///x`).
    pub uri: String,
    /// Directories sort before files and show an item count.
    pub is_dir: bool,
    /// File size in bytes (files only).
    pub size_bytes: u64,
    /// Number of children (directories only).
    pub child_count: u64,
    /// Modification time, unix seconds.
    pub modified: i64,
}

impl Entry {
    /// Test helper for a file entry.
    #[cfg(test)]
    pub fn file(name: &str, size_bytes: u64, modified: i64) -> Self {
        Self {
            name: name.to_string(),
            uri: format!("file:///tmp/{name}"),
            is_dir: false,
            size_bytes,
            child_count: 0,
            modified,
        }
    }

    /// Test helper for a directory entry.
    #[cfg(test)]
    pub fn dir(name: &str, child_count: u64, modified: i64) -> Self {
        Self {
            name: name.to_string(),
            uri: format!("file:///tmp/{name}"),
            is_dir: true,
            size_bytes: 0,
            child_count,
            modified,
        }
    }

    /// Text for the Size column: bytes for files, item count for folders.
    pub fn display_size(&self) -> String {
        if self.is_dir {
            format_items(self.child_count)
        } else {
            format_size(self.size_bytes)
        }
    }
}

/// `38 bytes`, `612 bytes`, `1.1 kB`, `48.3 kB`, `2.1 MB` (base 1000).
pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["bytes", "kB", "MB", "GB", "TB"];
    if bytes < 1000 {
        return format!("{bytes} bytes");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < 4 {
        value /= 1000.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// `0 items`, `1 item`, `12 items`.
pub fn format_items(count: u64) -> String {
    if count == 1 {
        "1 item".to_string()
    } else {
        format!("{count} items")
    }
}

/// Relative date like Nautilus with a 12-hour clock:
/// `Today, 9:05 AM`, `Yesterday, 8:12 PM`, `Last week` (2-13 days),
/// `N weeks ago` (14-27 days), `Last month` (28-60 days), `Mon DD, YYYY`.
/// Both inputs are unix seconds on the same (wall-clock shifted) timeline.
pub fn format_modified(then_secs: i64, now_secs: i64) -> String {
    const DAY: i64 = 86_400;
    let days = now_secs.div_euclid(DAY) - then_secs.div_euclid(DAY);
    if days <= 0 {
        return format!("Today, {}", clock_12h(then_secs));
    }
    match days {
        1 => format!("Yesterday, {}", clock_12h(then_secs)),
        2..=13 => "Last week".to_string(),
        14..=27 => format!("{} weeks ago", days / 7),
        28..=60 => "Last month".to_string(),
        _ => calendar_date(then_secs),
    }
}

/// Folders first, then alphabetical ignoring case.
pub fn sort_entries(entries: &mut [Entry]) {
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });
}

/// Column a listing can be ordered by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Size,
    Modified,
}

/// Active ordering: a column and a direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sort {
    pub key: SortKey,
    pub descending: bool,
}

impl Default for Sort {
    fn default() -> Self {
        Self {
            key: SortKey::Name,
            descending: false,
        }
    }
}

/// Order by `sort`. Folders always stay before files; the direction only
/// flips the order inside each group. Ties fall back to the name.
pub fn sort_entries_by(entries: &mut [Entry], sort: Sort) {
    entries.sort_by(|a, b| {
        let by_key = match sort.key {
            SortKey::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            SortKey::Size if a.is_dir => a.child_count.cmp(&b.child_count),
            SortKey::Size => a.size_bytes.cmp(&b.size_bytes),
            SortKey::Modified => a.modified.cmp(&b.modified),
        };
        let by_key = if sort.descending {
            by_key.reverse()
        } else {
            by_key
        };
        b.is_dir
            .cmp(&a.is_dir)
            .then(by_key)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });
}

/// Entries whose name contains `query`, ignoring case, keeping order.
pub fn filter_entries<'a>(entries: &'a [Entry], query: &str) -> Vec<&'a Entry> {
    if query.is_empty() {
        return entries.iter().collect();
    }
    let needle = query.to_lowercase();
    entries
        .iter()
        .filter(|e| e.name.to_lowercase().contains(&needle))
        .collect()
}

/// `9:05 AM` from unix seconds (time-of-day on the caller's timeline).
fn clock_12h(secs: i64) -> String {
    let tod = secs.rem_euclid(86_400);
    let hour = (tod / 3600) as u32;
    let minute = ((tod % 3600) / 60) as u32;
    let (hour12, suffix) = match hour {
        0 => (12, "AM"),
        1..=11 => (hour, "AM"),
        12 => (12, "PM"),
        _ => (hour - 12, "PM"),
    };
    format!("{hour12}:{minute:02} {suffix}")
}

/// `Jun 01, 2024` from unix seconds (UTC calendar).
fn calendar_date(secs: i64) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let (year, month, day) = civil_from_days(secs.div_euclid(86_400));
    format!("{} {:02}, {}", MONTHS[(month - 1) as usize], day, year)
}

/// Howard Hinnant's days-to-civil conversion (days since 1970-01-01).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mut y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    if m <= 2 {
        y += 1;
    }
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    // 2026-01-15 12:00:00 UTC, a Thursday.
    const NOW: i64 = 1_768_478_400;
    // 2026-01-15 00:00:00 UTC.
    const TODAY: i64 = 1_768_435_200;
    const DAY: i64 = 86_400;

    #[test]
    fn size_bytes_under_1000_have_no_decimals() {
        assert_eq!(format_size(38), "38 bytes");
        assert_eq!(format_size(612), "612 bytes");
        assert_eq!(format_size(0), "0 bytes");
        assert_eq!(format_size(999), "999 bytes");
    }

    #[test]
    fn size_kilobytes_and_up_use_base_1000_with_one_decimal() {
        assert_eq!(format_size(1_100), "1.1 kB");
        assert_eq!(format_size(48_300), "48.3 kB");
        assert_eq!(format_size(2_100_000), "2.1 MB");
        assert_eq!(format_size(1_000), "1.0 kB");
    }

    #[test]
    fn items_use_singular_for_one() {
        assert_eq!(format_items(0), "0 items");
        assert_eq!(format_items(1), "1 item");
        assert_eq!(format_items(12), "12 items");
    }

    #[test]
    fn modified_today_and_yesterday_show_12_hour_clock() {
        assert_eq!(
            format_modified(TODAY + 9 * 3600 + 5 * 60, NOW),
            "Today, 9:05 AM"
        );
        assert_eq!(
            format_modified(TODAY - DAY + 20 * 3600 + 12 * 60, NOW),
            "Yesterday, 8:12 PM"
        );
    }

    #[test]
    fn modified_clock_edges_use_12_hour_wrap() {
        assert_eq!(format_modified(TODAY + 5 * 60, NOW), "Today, 12:05 AM");
        assert_eq!(
            format_modified(TODAY + 12 * 3600 + 30 * 60, NOW),
            "Today, 12:30 PM"
        );
        assert_eq!(
            format_modified(TODAY + 23 * 3600 + 59 * 60, NOW),
            "Today, 11:59 PM"
        );
    }

    #[test]
    fn modified_weeks_and_months_follow_nautilus_bands() {
        assert_eq!(format_modified(NOW - 2 * DAY, NOW), "Last week");
        assert_eq!(format_modified(NOW - 13 * DAY, NOW), "Last week");
        assert_eq!(format_modified(NOW - 14 * DAY, NOW), "2 weeks ago");
        assert_eq!(format_modified(NOW - 21 * DAY, NOW), "3 weeks ago");
        assert_eq!(format_modified(NOW - 28 * DAY, NOW), "Last month");
        assert_eq!(format_modified(NOW - 60 * DAY, NOW), "Last month");
    }

    #[test]
    fn modified_old_dates_show_month_day_year() {
        // 2024-06-01 10:30:00 UTC.
        assert_eq!(format_modified(1_717_237_800, NOW), "Jun 01, 2024");
    }

    #[test]
    fn sort_puts_folders_first_then_case_insensitive_alpha() {
        let mut entries = vec![
            Entry::file("zebra.txt", 1, NOW),
            Entry::dir("Beta", 1, NOW),
            Entry::file("Apple.txt", 1, NOW),
            Entry::dir("alpha", 1, NOW),
        ];
        sort_entries(&mut entries);
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["alpha", "Beta", "Apple.txt", "zebra.txt"]);
    }

    fn names_sorted(mut entries: Vec<Entry>, sort: Sort) -> Vec<String> {
        sort_entries_by(&mut entries, sort);
        entries.into_iter().map(|e| e.name).collect()
    }

    #[test]
    fn sort_by_name_descending_keeps_folders_first() {
        let entries = vec![
            Entry::file("a.txt", 1, NOW),
            Entry::dir("alpha", 1, NOW),
            Entry::file("z.txt", 1, NOW),
            Entry::dir("zeta", 1, NOW),
        ];
        let sort = Sort {
            key: SortKey::Name,
            descending: true,
        };
        assert_eq!(
            names_sorted(entries, sort),
            ["zeta", "alpha", "z.txt", "a.txt"]
        );
    }

    #[test]
    fn sort_by_modified_orders_by_time_with_name_tiebreak() {
        let entries = vec![
            Entry::file("old.txt", 1, NOW - 100),
            Entry::file("b-new.txt", 1, NOW),
            Entry::file("a-new.txt", 1, NOW),
        ];
        let asc = Sort {
            key: SortKey::Modified,
            descending: false,
        };
        let desc = Sort {
            key: SortKey::Modified,
            descending: true,
        };
        assert_eq!(
            names_sorted(entries.clone(), asc),
            ["old.txt", "a-new.txt", "b-new.txt"]
        );
        assert_eq!(
            names_sorted(entries, desc),
            ["a-new.txt", "b-new.txt", "old.txt"]
        );
    }

    #[test]
    fn sort_by_size_uses_item_count_for_folders() {
        let entries = vec![
            Entry::file("big.bin", 900, NOW),
            Entry::dir("many", 9, NOW),
            Entry::file("small.bin", 2, NOW),
            Entry::dir("few", 1, NOW),
        ];
        let sort = Sort {
            key: SortKey::Size,
            descending: false,
        };
        assert_eq!(
            names_sorted(entries, sort),
            ["few", "many", "small.bin", "big.bin"]
        );
    }

    #[test]
    fn filter_matches_substring_ignoring_case_and_keeps_order() {
        let entries = vec![
            Entry::file("README.md", 1, NOW),
            Entry::file("main.rs", 1, NOW),
            Entry::file("readme-backup.md", 1, NOW),
        ];
        let names: Vec<&str> = filter_entries(&entries, "read")
            .iter()
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(names, vec!["README.md", "readme-backup.md"]);
        assert_eq!(filter_entries(&entries, "").len(), 3);
        assert!(filter_entries(&entries, "zzz").is_empty());
    }

    #[test]
    fn dir_display_size_shows_item_count() {
        assert_eq!(Entry::dir("d", 6, NOW).display_size(), "6 items");
        assert_eq!(Entry::dir("d", 1, NOW).display_size(), "1 item");
        assert_eq!(Entry::file("f", 38, NOW).display_size(), "38 bytes");
    }
}
