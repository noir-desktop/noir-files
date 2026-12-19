# noir-files

Throwaway POC of a desktop file manager in Rust and GTK4 with the Terminal Noir theme.

## Status

Task 1: the window lists the real files in Home (name, size, relative date),
folders first, hidden files included. Navigation history, filter, grid view,
file operations, bookmarks, network and live reload arrive in later tasks.

## Run

```sh
cargo run
```

## Stack

Rust + GTK4 + libadwaita (`gtk4`, `libadwaita`, `gio`, `glib` from gtk-rs).
GIO handles trash, MIME types, opening files and directory monitoring, so the
POC needs no file-management crates. The app reads the disk for real; there
is no mock data.

This POC is throwaway: it proves the stack and the Paper screens and stays
outside the noir-desktop roadmap.
