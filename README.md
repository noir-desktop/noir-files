# noir-files

Throwaway POC of a desktop file manager in Rust and GTK4 with the Terminal Noir theme.

## Status

All 8 tasks are done. The window lists the real files in Home (name, size,
relative date), folders first, hidden files included. It has navigation
history, places, pathbar, filter with a selection pill, grid view persisted
per folder, context-menu file operations (open, rename, copy, move, trash,
new folder, copy path), a fixed-width sidebar with Home, Trash, Network,
bookmarks and mounted servers, GVfs network browsing with connect and
disconnect, and live reload.

## Live reload

The current folder is watched with a GIO directory monitor. External
changes reload the listing 150 ms after the last event (debounced), keeping
the selection when the file is still there. The sidebar watches the
bookmarks file the same way and refreshes when it changes outside the app.

## Run

```sh
cargo run
```

## System dependencies

`gtk4`, `libadwaita`, `gvfs` with the `sftp` and `smb` backends for the
Network page (`sftp://` and `smb://` servers mount through GVfs).

## Icons

Files and folders render the Paper's Lucide outlines (`assets/icons/`,
copies of the `noir-ui` set plus a code-file glyph drawn in the same
construction): gray (`#A1A1AA`) normally, amber (`#F5A623`) when selected.
Grid cells use 48 px, list rows 16 px.

## Bookmarks

The sidebar reads and writes the standard GTK bookmarks file at
`$XDG_CONFIG_HOME/gtk-3.0/bookmarks` (usually `~/.config/gtk-3.0/bookmarks`),
the same file other GTK file choosers use. Unknown lines are preserved.

## Stack

Rust + GTK4 + libadwaita (`gtk4`, `libadwaita`, `gio`, `glib` from gtk-rs).
GIO handles trash, MIME types, opening files and directory monitoring, so the
POC needs no file-management crates. The app reads the disk for real; there
is no mock data.

## Out of scope

No tabs, split views, search inside files, previews, archive handling,
clipboard history, file search, plugin API, trash restore, permanent
deletion UI beyond trashing, or rename validation beyond non-empty names.
The Network page mounts servers read-write through GVfs but has no
saved-password management beyond the one-shot dialog.

This POC is throwaway: it proves the stack and the Paper screens and stays
outside the noir-desktop roadmap.
