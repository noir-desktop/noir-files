//! Back/forward navigation history. No GTK here.

/// Stack-based history: a `push` after `back` drops the future.
#[derive(Debug, Default)]
pub struct History<T> {
    back: Vec<T>,
    current: Option<T>,
    forward: Vec<T>,
}

impl<T: Clone + PartialEq> History<T> {
    /// Empty history with no current location.
    pub fn new() -> Self {
        Self {
            back: Vec::new(),
            current: None,
            forward: Vec::new(),
        }
    }

    /// Current location, if any.
    pub fn current(&self) -> Option<&T> {
        self.current.as_ref()
    }

    /// Go to `item`, dropping any forward locations. Re-pushing the
    /// current location is a no-op.
    pub fn push(&mut self, item: T) {
        if self.current.as_ref() == Some(&item) {
            return;
        }
        if let Some(current) = self.current.take() {
            self.back.push(current);
        }
        self.forward.clear();
        self.current = Some(item);
    }

    /// Step back, returning the new current location.
    pub fn back(&mut self) -> Option<&T> {
        let previous = self.back.pop()?;
        if let Some(current) = self.current.take() {
            self.forward.push(current);
        }
        self.current = Some(previous);
        self.current.as_ref()
    }

    /// Step forward, returning the new current location.
    pub fn forward(&mut self) -> Option<&T> {
        let next = self.forward.pop()?;
        if let Some(current) = self.current.take() {
            self.back.push(current);
        }
        self.current = Some(next);
        self.current.as_ref()
    }

    /// Go to the parent of the current location, if it has one.
    pub fn up(&mut self, parent_of: impl Fn(&T) -> Option<T>) {
        let parent = self.current.as_ref().and_then(parent_of);
        if let Some(parent) = parent {
            self.push(parent);
        }
    }

    /// Whether `back` would move.
    pub fn can_back(&self) -> bool {
        !self.back.is_empty()
    }

    /// Whether `forward` would move.
    pub fn can_forward(&self) -> bool {
        !self.forward.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn push_sets_current_and_clears_forward_after_back() {
        let mut history = History::new();
        assert!(history.current().is_none());
        history.push("a");
        history.push("b");
        history.push("c");
        assert_eq!(history.current(), Some(&"c"));
        history.back();
        assert_eq!(history.current(), Some(&"b"));
        history.push("d");
        assert_eq!(history.current(), Some(&"d"));
        assert!(!history.can_forward());
        assert!(history.back().is_some());
        assert_eq!(history.current(), Some(&"b"));
    }

    #[test]
    fn back_and_forward_respect_the_limits() {
        let mut history: History<&str> = History::new();
        assert!(history.back().is_none());
        assert!(history.forward().is_none());
        history.push("a");
        assert!(!history.can_back());
        assert!(!history.can_forward());
        history.push("b");
        assert!(history.can_back());
        history.back();
        assert_eq!(history.current(), Some(&"a"));
        assert!(history.can_forward());
        history.forward();
        assert_eq!(history.current(), Some(&"b"));
        assert!(!history.can_forward());
    }

    #[test]
    fn pushing_the_current_location_is_a_no_op() {
        let mut history = History::new();
        history.push("a");
        history.push("a");
        assert!(!history.can_back());
        assert_eq!(history.current(), Some(&"a"));
    }

    #[test]
    fn up_uses_the_parent_of_the_current_location() {
        let mut history = History::new();
        history.push(PathBuf::from("/home/user/docs"));
        history.up(|path| path.parent().map(|p| p.to_path_buf()));
        assert_eq!(history.current(), Some(&PathBuf::from("/home/user")));
        history.up(|path| path.parent().map(|p| p.to_path_buf()));
        history.up(|path| path.parent().map(|p| p.to_path_buf()));
        assert_eq!(history.current(), Some(&PathBuf::from("/")));
        // Root has no parent: up is a no-op.
        history.up(|path| path.parent().map(|p| p.to_path_buf()));
        assert_eq!(history.current(), Some(&PathBuf::from("/")));
    }
}
