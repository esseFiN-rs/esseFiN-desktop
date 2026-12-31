#!/bin/sh
# Installs esseFiN for the current user: no root needed.
#
#   ./install.sh              install or upgrade
#   ./install.sh --uninstall  remove it again (your settings are kept)
#
# The program goes to ~/.local/bin, where esseFiN can update itself later.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
bin="${XDG_BIN_HOME:-$HOME/.local/bin}"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
sizes="16 24 32 48 64 128 256 512"

if [ "${1:-}" = "--uninstall" ]; then
    rm -f "$bin/essefin" "$data/applications/essefin.desktop"
    for size in $sizes; do
        rm -f "$data/icons/hicolor/${size}x${size}/apps/essefin.png"
    done
    rm -f "$data/icons/hicolor/scalable/apps/essefin.svg"
    echo "esseFiN is removed. What it kept is still there. Delete these folders too if you want it gone:"
    echo "  ${XDG_CONFIG_HOME:-$HOME/.config}/essefin    settings"
    echo "  $data/essefin    your files for mpv, added subtitles, dictionaries"
    echo "  ${XDG_CACHE_HOME:-$HOME/.cache}/essefin    pictures and other copies"
    echo "If you were still signed in to a server, that sign-in is in the system's keychain, under \"essefin\"."
    exit 0
fi

mkdir -p "$bin" "$data/applications"
# Written beside the old program and renamed over it, so this also works
# while esseFiN is running.
cp "$here/essefin" "$bin/essefin.installing"
chmod 755 "$bin/essefin.installing"
mv -f "$bin/essefin.installing" "$bin/essefin"

for size in $sizes; do
    dir="$data/icons/hicolor/${size}x${size}/apps"
    mkdir -p "$dir"
    cp "$here/icons/essefin-$size.png" "$dir/essefin.png"
done
mkdir -p "$data/icons/hicolor/scalable/apps"
cp "$here/icons/essefin.svg" "$data/icons/hicolor/scalable/apps/essefin.svg"

# The menu entry starts the program by its full path, so it works even when
# ~/.local/bin is not on the PATH.
sed "s|^Exec=.*|Exec=$bin/essefin|" "$here/essefin.desktop" > "$data/applications/essefin.desktop"
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$data/applications" >/dev/null 2>&1 || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q "$data/icons/hicolor" >/dev/null 2>&1 || true

echo "esseFiN is installed. Start it from your applications menu, or run: $bin/essefin"

# It plays with mpv's library, which it finds when it starts.
if ! { PATH="$PATH:/sbin:/usr/sbin" ldconfig -p 2>/dev/null | grep -q 'libmpv\.so\.2'; }; then
    echo
    echo "To play videos it needs libmpv (libmpv.so.2), which was not found here:"
    echo "  Arch: mpv    Debian 12, Ubuntu 24.04 and newer: libmpv2    Fedora: mpv-libs"
fi
