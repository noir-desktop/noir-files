//! Directory monitoring rules: which GIO events deserve a reload.
//! The watcher wiring lives in the UI; this module is unit-testable.

/// Events that change the listing: writes, creates, deletes, moves,
/// renames and attribute changes. Changes-done hints and (pre)unmount
/// events carry no listing change and are ignored.
pub fn is_interesting(event: gio::FileMonitorEvent) -> bool {
    use gio::FileMonitorEvent::*;
    matches!(
        event,
        Changed | Created | Deleted | AttributeChanged | Moved | Renamed | MovedIn | MovedOut
    )
}

/// True when a parent-directory event targets the bookmarks file.
/// Atomic saves (temp file plus rename) surface as moves, so every
/// listing-changing event counts here.
pub fn is_bookmark_event(file_name: &str, event: gio::FileMonitorEvent) -> bool {
    file_name
        == crate::bookmarks::file_path()
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
        && is_interesting(event)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listing_changes_reload() {
        use gio::FileMonitorEvent::*;
        for event in [
            Changed,
            Created,
            Deleted,
            AttributeChanged,
            Moved,
            Renamed,
            MovedIn,
            MovedOut,
        ] {
            assert!(is_interesting(event), "{event:?} should reload");
        }
    }

    #[test]
    fn hints_and_unmounts_do_not_reload() {
        use gio::FileMonitorEvent::*;
        for event in [ChangesDoneHint, PreUnmount, Unmounted] {
            assert!(!is_interesting(event), "{event:?} should be ignored");
        }
    }

    #[test]
    fn bookmark_file_events_reload() {
        use gio::FileMonitorEvent::*;
        assert!(is_bookmark_event("bookmarks", MovedIn));
        assert!(is_bookmark_event("bookmarks", Changed));
        assert!(!is_bookmark_event("bookmarks", ChangesDoneHint));
        assert!(!is_bookmark_event("other-file", Changed));
    }
}
