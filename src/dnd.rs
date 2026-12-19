//! Drag and drop decision: move, copy, ask, refuse or ignore.
//! Pure and unit-testable; GTK gestures live in the UI.

/// Outcome of a drop decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Move,
    Copy,
    Ask,
    Refuse,
    Ignore,
}

/// Inputs for one drop decision.
#[derive(Debug, Clone, Copy)]
pub struct DropOpts<'a> {
    pub ctrl: bool,
    pub shift: bool,
    pub ask: bool,
    pub same_mount: bool,
    pub source_dir: &'a str,
    pub target_dir: &'a str,
    pub dragged_is_dir: bool,
    pub dragged_path: &'a str,
}

/// Decide what a drop does.
///
/// - Ctrl forces copy, Shift forces move.
/// - Ask (right button or Alt) opens the Ask menu.
/// - Dropping onto the source folder is a no-op.
/// - A folder onto itself or one of its children is refused.
pub fn decide(opts: &DropOpts<'_>) -> Decision {
    if opts.target_dir == opts.source_dir {
        return Decision::Ignore;
    }
    if opts.dragged_is_dir
        && (opts.target_dir == opts.dragged_path
            || opts
                .target_dir
                .starts_with(&format!("{}/", opts.dragged_path)))
    {
        return Decision::Refuse;
    }
    if opts.ask {
        return Decision::Ask;
    }
    if opts.ctrl {
        return Decision::Copy;
    }
    if opts.shift {
        return Decision::Move;
    }
    if opts.same_mount {
        Decision::Move
    } else {
        Decision::Copy
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts<'a>(
        ctrl: bool,
        shift: bool,
        ask: bool,
        same_mount: bool,
        source_dir: &'a str,
        target_dir: &'a str,
        dragged_is_dir: bool,
        dragged_path: &'a str,
    ) -> DropOpts<'a> {
        DropOpts {
            ctrl,
            shift,
            ask,
            same_mount,
            source_dir,
            target_dir,
            dragged_is_dir,
            dragged_path,
        }
    }

    #[test]
    fn same_mount_moves_other_mount_copies() {
        assert_eq!(
            decide(&opts(false, false, false, true, "/a", "/b", false, "/a/f")),
            Decision::Move
        );
        assert_eq!(
            decide(&opts(false, false, false, false, "/a", "/b", false, "/a/f")),
            Decision::Copy
        );
    }

    #[test]
    fn modifiers_win_over_mount() {
        assert_eq!(
            decide(&opts(true, false, false, true, "/a", "/b", false, "/a/f")),
            Decision::Copy
        );
        assert_eq!(
            decide(&opts(false, true, false, false, "/a", "/b", false, "/a/f")),
            Decision::Move
        );
    }

    #[test]
    fn self_and_child_drops_are_refused_and_same_parent_ignored() {
        assert_eq!(
            decide(&opts(
                false, false, false, true, "/a", "/a/dir", true, "/a/dir"
            )),
            Decision::Refuse
        );
        assert_eq!(
            decide(&opts(
                false,
                false,
                false,
                true,
                "/a",
                "/a/dir/kid",
                true,
                "/a/dir"
            )),
            Decision::Refuse
        );
        assert_eq!(
            decide(&opts(false, false, false, true, "/a", "/a", false, "/a/f")),
            Decision::Ignore
        );
    }

    #[test]
    fn ask_wins_before_default() {
        assert_eq!(
            decide(&opts(false, false, true, true, "/a", "/b", false, "/a/f")),
            Decision::Ask
        );
    }
}
