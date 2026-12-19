//! UI shell: sidebar, header, file list and toasts.

pub mod cells;
pub mod context_menu;
pub mod dialogs;
pub mod dnd_cell;
pub mod grid;
pub mod network;
pub mod pathbar;
pub mod sidebar;
pub mod window;

/// Terminal Noir GTK CSS (tokens from `docs/noir-files/design/tokens.css`).
pub const STYLE: &str = include_str!("style.css");
