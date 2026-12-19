//! Server URIs: normalization, display and mount error mapping.
//! The GIO mount calls live in the UI; this module is unit-testable.

use std::fmt;

/// Why a typed server address was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerError {
    Empty,
    Space,
    InvalidScheme,
}

impl fmt::Display for ServerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "Type a server address"),
            Self::Space => write!(f, "Server addresses cannot contain spaces"),
            Self::InvalidScheme => write!(f, "Use sftp://, smb:// or a plain hostname"),
        }
    }
}

/// Normalize typed input into a mountable URI:
/// `192.168.1.10` becomes `sftp://192.168.1.10/`, `smb://` is kept,
/// a missing trailing slash is added.
pub fn normalize_server_uri(text: &str) -> Result<String, ServerError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(ServerError::Empty);
    }
    if text.contains(char::is_whitespace) {
        return Err(ServerError::Space);
    }
    let with_scheme = if let Some((scheme, rest)) = text.split_once("://") {
        if scheme == "ssh" {
            format!("sftp://{rest}")
        } else if matches!(scheme, "sftp" | "smb") {
            text.to_string()
        } else {
            return Err(ServerError::InvalidScheme);
        }
    } else {
        if !text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-_/".contains(c))
        {
            return Err(ServerError::InvalidScheme);
        }
        format!("sftp://{text}")
    };
    if with_scheme.ends_with('/') {
        Ok(with_scheme)
    } else {
        Ok(format!("{with_scheme}/"))
    }
}

/// Server label without credentials: `sftp://user@host/x`.
pub fn display_uri(uri: &str) -> String {
    let Some((scheme, rest)) = uri.split_once("://") else {
        return uri.to_string();
    };
    let (authority, path) = match rest.split_once('/') {
        Some((authority, rest)) => (authority, format!("/{rest}")),
        None => (rest, String::new()),
    };
    let Some((userinfo, host)) = authority.rsplit_once('@') else {
        return uri.to_string();
    };
    let user = userinfo.split(':').next().unwrap_or(userinfo);
    format!("{scheme}://{user}@{host}{path}")
}

/// Whether a mount failure just means the volume is already mounted.
pub fn is_already_mounted(err: &glib::Error) -> bool {
    err.kind::<gio::IOErrorEnum>() == Some(gio::IOErrorEnum::AlreadyMounted)
}

/// Whether a mount failure is an access problem (bad user or password).
pub fn is_permission_denied(err: &glib::Error) -> bool {
    err.kind::<gio::IOErrorEnum>() == Some(gio::IOErrorEnum::PermissionDenied)
}

/// Whether the user cancelled or already handled the mount dialog.
pub fn is_cancelled(err: &glib::Error) -> bool {
    matches!(
        err.kind::<gio::IOErrorEnum>(),
        Some(gio::IOErrorEnum::Cancelled | gio::IOErrorEnum::FailedHandled)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bare_hosts_become_sftp_roots() {
        assert_eq!(
            normalize_server_uri("192.168.1.10"),
            Ok("sftp://192.168.1.10/".to_string())
        );
        assert_eq!(
            normalize_server_uri("  nas.local/media  "),
            Ok("sftp://nas.local/media/".to_string())
        );
        assert_eq!(
            normalize_server_uri("sftp://nas.local"),
            Ok("sftp://nas.local/".to_string())
        );
    }

    #[test]
    fn known_schemes_keep_path_and_gain_slash() {
        assert_eq!(
            normalize_server_uri("smb://nas.local/share"),
            Ok("smb://nas.local/share/".to_string())
        );
        assert_eq!(
            normalize_server_uri("sftp://user@nas.local/x/"),
            Ok("sftp://user@nas.local/x/".to_string())
        );
        assert_eq!(
            normalize_server_uri("ssh://nas.local/media"),
            Ok("sftp://nas.local/media/".to_string())
        );
    }

    #[test]
    fn bad_input_reports_the_reason() {
        assert_eq!(normalize_server_uri(""), Err(ServerError::Empty));
        assert_eq!(normalize_server_uri("   "), Err(ServerError::Empty));
        assert_eq!(normalize_server_uri("my server"), Err(ServerError::Space));
        assert_eq!(
            normalize_server_uri("ht!tp://x"),
            Err(ServerError::InvalidScheme)
        );
        assert_eq!(
            normalize_server_uri("ftp://x"),
            Err(ServerError::InvalidScheme)
        );
    }

    #[test]
    fn display_hides_passwords_and_keeps_the_rest() {
        assert_eq!(
            display_uri("sftp://user:secret@host/x"),
            "sftp://user@host/x"
        );
        assert_eq!(display_uri("sftp://host/x"), "sftp://host/x");
        assert_eq!(display_uri("smb://host/share/"), "smb://host/share/");
    }

    #[test]
    fn error_kinds_map_by_domain() {
        let mounted = glib::Error::new(gio::IOErrorEnum::AlreadyMounted, "mounted");
        let denied = glib::Error::new(gio::IOErrorEnum::PermissionDenied, "denied");
        let cancelled = glib::Error::new(gio::IOErrorEnum::Cancelled, "cancelled");
        let handled = glib::Error::new(gio::IOErrorEnum::FailedHandled, "handled");
        let other = glib::Error::new(gio::IOErrorEnum::Failed, "boom");
        assert!(is_already_mounted(&mounted));
        assert!(!is_already_mounted(&denied));
        assert!(is_permission_denied(&denied));
        assert!(!is_permission_denied(&other));
        assert!(is_cancelled(&cancelled));
        assert!(is_cancelled(&handled));
        assert!(!is_cancelled(&other));
    }
}
