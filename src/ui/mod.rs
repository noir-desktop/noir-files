//! UI shell: sidebar, header, file list and toasts.

pub mod sidebar;
pub mod window;

/// Terminal Noir GTK CSS (tokens from `docs/noir-files/design/tokens.css`).
pub const STYLE: &str = include_str!("style.css");
