#!/bin/sh
# Build noir-files and install it for the current user: the binary, the
# desktop entry and the icon, so launchers find "Noir Files" with its icon.
set -eu

usage() {
    echo "Usage: sh scripts/install.sh [--prefix DIR] [--skip-build] [--uninstall]"
    echo "Install noir-files, its desktop entry and its icon under DIR (default: \$HOME/.local)."
    echo
    echo "Options:"
    echo "  --prefix DIR   install under DIR instead of \$HOME/.local"
    echo "  --skip-build   copy the existing release build without running cargo"
    echo "  --uninstall    remove the binary, the desktop entry and the icon"
    echo "  -h, --help     print this help"
}

prefix=
skip_build=0
uninstall=0
while [ "$#" -gt 0 ]; do
    case "$1" in
        -h|--help) usage; exit 0 ;;
        --prefix)
            [ "$#" -ge 2 ] || { usage >&2; exit 2; }
            prefix=$2
            shift 2
            ;;
        --skip-build) skip_build=1; shift ;;
        --uninstall) uninstall=1; shift ;;
        *) echo "install: unknown option: $1" >&2; usage >&2; exit 2 ;;
    esac
done

if [ -z "$prefix" ]; then
    if [ -z "${HOME-}" ]; then
        echo "install: HOME is not set; pass --prefix" >&2
        exit 1
    fi
    prefix=$HOME/.local
fi
bin=$prefix/bin
apps=$prefix/share/applications
icons=$prefix/share/icons/hicolor/scalable/apps
id=dev.noir.Files

refresh_caches() {
    command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$apps" 2>/dev/null || true
    command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q -t "$prefix/share/icons/hicolor" 2>/dev/null || true
}

if [ "$uninstall" -eq 1 ]; then
    rm -f "$bin/noir-files" "$apps/$id.desktop" "$icons/$id.svg"
    refresh_caches
    echo "install: removed noir-files, its desktop entry and its icon from $prefix"
    exit 0
fi

cd "$(dirname "$0")/.."
if [ "$skip_build" -eq 0 ]; then
    cargo build --release --locked
fi
[ -x target/release/noir-files ] || { echo "install: target/release/noir-files not found; build first" >&2; exit 1; }

install -Dm755 target/release/noir-files "$bin/noir-files"
mkdir -p "$apps"
# The launcher may not have DIR/bin on its PATH, so the entry points at the binary.
sed "s|^Exec=.*|Exec=$bin/noir-files|" "packaging/$id.desktop" > "$apps/$id.desktop"
install -Dm644 "packaging/$id.svg" "$icons/$id.svg"
refresh_caches
echo "install: installed noir-files, its desktop entry and its icon under $prefix"
