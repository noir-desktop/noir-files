# noir-files

Native file manager for Noir Desktop. Rust, GTK4, Terminal Noir.

![noir-files file manager preview](assets/preview.png)

> Status: in active development. Browsing, file operations, bookmarks, drives and servers work. Tabs, a details sidebar and a Space quick preview are next, tracked in the [issues](https://github.com/noir-desktop/noir-files/issues).

## Why

Wayland desktop setups built around the Terminal Noir palette lack a native file manager that shares the exact surface steps, monospace metadata, and amber selection model without heavy toolbars. Web wrappers like Tauri or Electron require reimplementing Trash, MIME detection, directory monitoring, and GVfs mounts that GIO already provides out of the box.

## Features

- Browse real local directories in list (`ColumnView`) or icon grid (`GridView`) views, persisted per user config.
- Filter the current folder live (`Ctrl+F`) with a floating selection pill showing the selected entry and size.
- Navigate using history (`Back`/`Forward`), clickable breadcrumb segments, `Backspace`, and native XDG places (`Desktop`, `Documents`, `Downloads`, `Pictures`, `Music`, `Videos`, `Trash`).
- Create folders, rename, copy recursively, move, and trash items asynchronously via GIO without freezing large folders.
- Sort by name, size or modified from the column headers, resize the columns, and hide or resize the sidebar.
- Share GTK bookmarks (`$XDG_CONFIG_HOME/gtk-3.0/bookmarks`) live with Nautilus and other GTK file choosers.
- Open USB sticks and external drives from the sidebar and eject them safely, and mount `sftp://` and `smb://` servers via GVfs (`ssh://` normalizes to `sftp://`) with `gtk::MountOperation` prompts.

## Install

System dependencies:

- `gtk4` (tested with 4.24)
- `libadwaita` (tested with 1.10)
- `gvfs` with `sftp` and `smb` backends for the Network page
- Rust toolchain (`rustc` / `cargo` 1.85+ for edition 2024)

```sh
git clone https://github.com/noir-desktop/noir-files.git
cd noir-files
cargo run
```

To install the binary, the desktop entry and the icon for your user (under `~/.local`):

```sh
sh scripts/install.sh
```

## Usage

| Shortcut / Control | Action |
|---|---|
| `Enter` / Double click | Open folder or launch file with default app |
| `Backspace` | Go to parent folder (when list or grid is focused) |
| `Ctrl+F` / `Escape` | Focus filter / clear filter and return focus to list |
| `Ctrl+Shift+N` | Create a new folder |
| `F2` / `Delete` | Rename / move selected item to Trash |
| `Ctrl+A` / `Ctrl+Shift+A` | Select all visible items / clear the selection |
| `Ctrl+Shift+I` | Invert the selection |
| `Ctrl+C` / `Ctrl+X` / `Ctrl+V` | Copy / cut / paste files, with `(copy)` names in place |
| `Ctrl+Z` / `Ctrl+Shift+Z` | Undo / redo the last file operation |
| `F9` / `Ctrl+B` | Show or hide the left sidebar |
| `Ctrl+D` | Bookmark the current folder |
| `Menu` / `Shift+F10` / Right click | Open context menu |
| Drag and drop | Drop the selection onto a folder, a sidebar place or the Trash; `Ctrl` copies, `Shift` moves, `Alt` or right-button asks |

## Development

```sh
cargo test
cargo clippy -- -D warnings
cargo fmt --check
```

## Security

- **Local filesystem:** reads and mutates files only through GIO (`gio::File`, `copy_future`, `move_future`, `trash_future`); filenames are rendered as plain text and never passed to a shell.
- **Configuration files:** reads and atomically writes `$XDG_CONFIG_HOME/gtk-3.0/bookmarks` (preserving unknown lines) and `$XDG_CONFIG_HOME/noir-files/view` and `sidebar-width`.
- **Network mounts:** connects only to `sftp://` and `smb://` URIs explicitly entered or bookmarked by the user via GVfs; passwords and host trust are handled exclusively by `gtk::MountOperation` and are never stored or logged by `noir-files`.

## Contributing

Issues and pull requests are welcome at [noir-desktop/noir-files](https://github.com/noir-desktop/noir-files).

## License

MIT, Copyright (c) 2026 Fernando Moreira. See [LICENSE](LICENSE).
