//! Clipboard payload for copy/cut/paste between file managers.
//! Format `x-special/gnome-copied-files`: first line is `copy` or
//! `cut`, followed by one URI per line. Pure and unit-testable.

/// Encode `uris` with the `cut` flag into the Nautilus format.
pub fn encode(uris: &[&str], cut: bool) -> String {
    let mut out = String::from(if cut { "cut" } else { "copy" });
    for uri in uris {
        out.push('\n');
        out.push_str(uri);
    }
    out.push('\n');
    out
}

/// Decode the Nautilus format. Returns the URIs and the cut flag.
/// Blank first lines and unknown verbs decode to `None`.
pub fn decode(text: &str) -> Option<(Vec<String>, bool)> {
    let mut lines = text.lines().filter(|line| !line.trim().is_empty());
    let verb = lines.next()?.trim();
    let cut = match verb {
        "cut" => true,
        "copy" => false,
        _ => return None,
    };
    let uris: Vec<String> = lines.map(str::to_string).collect();
    if uris.is_empty() {
        return None;
    }
    Some((uris, cut))
}

/// Whether `uri` is currently marked as cut on the in-app clipboard.
pub fn is_cut_uri(clip: &Option<(Vec<String>, bool)>, uri: &str) -> bool {
    matches!(clip, Some((uris, true)) if uris.iter().any(|item| item == uri))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_copy_lists_uris() {
        assert_eq!(
            encode(&["file:///a", "file:///b"], false),
            "copy\nfile:///a\nfile:///b\n"
        );
    }

    #[test]
    fn decode_cut_round_trips() {
        let text = encode(&["file:///a"], true);
        assert_eq!(decode(&text), Some((vec!["file:///a".to_string()], true)));
    }

    #[test]
    fn decode_rejects_blank_and_junk() {
        assert_eq!(decode(""), None);
        assert_eq!(decode("\n\n"), None);
        assert_eq!(decode("move\nfile:///a\n"), None);
        assert_eq!(decode("copy\n"), None);
    }

    #[test]
    fn cut_uri_matches_only_when_cut_is_true() {
        let copied = Some((vec!["file:///a".to_string()], false));
        assert!(!is_cut_uri(&copied, "file:///a"));
        let cut = Some((vec!["file:///a".to_string()], true));
        assert!(is_cut_uri(&cut, "file:///a"));
        assert!(!is_cut_uri(&cut, "file:///b"));
        assert!(!is_cut_uri(&None, "file:///a"));
    }
}
