//! In-memory undo and redo of file operations (one entry per action).
//! The stack is per window, holds at most 50 entries and is lost on exit.

/// One undoable user action. Paths are URIs for trash restore and
/// plain paths for move and rename inverses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    /// Created folder or document at `uri`; undo trashes it.
    Created { uri: String, is_dir: bool },
    /// Renamed `from` to `to`; undo renames back.
    Renamed { from: String, to: String },
    /// Moved items from `sources` into `dest_dir`; entries align by index.
    Moved {
        sources: Vec<String>,
        dest_dir: String,
    },
    /// Copied sources into `copies` (aligned by index); undo trashes copies.
    Copied {
        sources: Vec<String>,
        copies: Vec<String>,
    },
    /// Trashed `originals` (aligned with `names`); undo restores them.
    Trashed {
        originals: Vec<String>,
        names: Vec<String>,
    },
}

impl Op {
    /// Short label for menus, e.g. `Move to Trash`.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Created { is_dir: true, .. } => "New Folder",
            Self::Created { is_dir: false, .. } => "New Document",
            Self::Renamed { .. } => "Rename",
            Self::Moved { .. } => "Move",
            Self::Copied { .. } => "Copy",
            Self::Trashed { .. } => "Move to Trash",
        }
    }
}

/// Bounded undo stack with a cleared-on-push redo side.
#[derive(Debug, Default)]
pub struct UndoStack {
    undo: Vec<Op>,
    redo: Vec<Op>,
}

impl UndoStack {
    pub const CAPACITY: usize = 50;

    pub fn new() -> Self {
        Self::default()
    }

    /// Record a new action; clears the redo stack and drops the oldest
    /// entry past capacity.
    pub fn push(&mut self, op: Op) {
        self.undo.push(op);
        if self.undo.len() > Self::CAPACITY {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Last action without consuming it, for a feasibility check first.
    pub fn last(&self) -> Option<Op> {
        self.undo.last().cloned()
    }

    /// Pop the last action for undo, keeping it for redo.
    pub fn undo(&mut self) -> Option<Op> {
        let op = self.undo.pop()?;
        self.redo.push(op.clone());
        Some(op)
    }

    /// Pop the last undone action for redo, keeping it for undo.
    pub fn redo(&mut self) -> Option<Op> {
        let op = self.redo.pop()?;
        self.undo.push(op.clone());
        if self.undo.len() > Self::CAPACITY {
            self.undo.remove(0);
        }
        Some(op)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo_label(&self) -> Option<String> {
        self.undo.last().map(|op| format!("Undo {}", op.label()))
    }

    pub fn redo_label(&self) -> Option<String> {
        self.redo.last().map(|op| format!("Redo {}", op.label()))
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.undo.len()
    }
}

/// Trash candidate for restore matching: `orig_path` and deletion time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashCandidate {
    pub uri: String,
    pub orig_path: String,
    pub deletion_time: i64,
}

/// Pick the newest Trash item whose original path matches `orig_path`.
pub fn pick_trash_item(candidates: &[TrashCandidate], orig_path: &str) -> Option<String> {
    candidates
        .iter()
        .filter(|item| item.orig_path == orig_path)
        .max_by_key(|item| item.deletion_time)
        .map(|item| item.uri.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_undo_redo_and_clear() {
        let mut stack = UndoStack::new();
        let op = Op::Renamed {
            from: "a".to_string(),
            to: "b".to_string(),
        };
        assert!(!stack.can_undo());
        stack.push(op.clone());
        assert!(stack.can_undo());
        assert_eq!(stack.undo(), Some(op.clone()));
        assert!(stack.can_redo());
        assert_eq!(stack.redo(), Some(op));
        assert!(!stack.can_redo());
        stack.undo();
        stack.push(Op::Created {
            uri: "file:///x".to_string(),
            is_dir: true,
        });
        assert!(!stack.can_redo());
    }

    #[test]
    fn capacity_drops_oldest() {
        let mut stack = UndoStack::new();
        for index in 0..=UndoStack::CAPACITY {
            stack.push(Op::Created {
                uri: format!("file:///{index}"),
                is_dir: true,
            });
        }
        assert_eq!(stack.len(), UndoStack::CAPACITY);
    }

    #[test]
    fn labels_name_the_action() {
        let mut stack = UndoStack::new();
        stack.push(Op::Trashed {
            originals: vec!["file:///a".to_string()],
            names: vec!["a".to_string()],
        });
        assert_eq!(stack.undo_label().as_deref(), Some("Undo Move to Trash"));
        stack.undo();
        assert_eq!(stack.redo_label().as_deref(), Some("Redo Move to Trash"));
        stack.push(Op::Created {
            uri: "file:///doc".to_string(),
            is_dir: false,
        });
        assert_eq!(stack.undo_label().as_deref(), Some("Undo New Document"));
    }

    #[test]
    fn trash_pick_prefers_newest_match() {
        let items = vec![
            TrashCandidate {
                uri: "trash:///1".to_string(),
                orig_path: "/a/x".to_string(),
                deletion_time: 10,
            },
            TrashCandidate {
                uri: "trash:///2".to_string(),
                orig_path: "/a/x".to_string(),
                deletion_time: 20,
            },
            TrashCandidate {
                uri: "trash:///3".to_string(),
                orig_path: "/a/other".to_string(),
                deletion_time: 30,
            },
        ];
        assert_eq!(
            pick_trash_item(&items, "/a/x").as_deref(),
            Some("trash:///2")
        );
        assert_eq!(pick_trash_item(&items, "/missing"), None);
    }
}
