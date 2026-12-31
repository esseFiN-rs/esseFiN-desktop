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

# What the program is linked with, and which of it is not here. (It is not started for this.)
linked=$(LC_ALL=C ldd "$here/essefin" 2>&1 || true)
case "$linked" in
*"version \`GLIBC_"*"not found"*)
    echo "This system is too old for esseFiN: it needs glibc 2.35 or newer, which Ubuntu 22.04," >&2
    echo "Debian 12 and Fedora 36 were the first to have. Nothing was installed." >&2
    exit 1
    ;;
esac
missing=$(printf '%s\n' "$linked" | sed -n 's/^[[:space:]]*\([^[:space:]]*\) => not found.*/\1/p')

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

# Which system this is: its own name first, then what it is made from. (The tests have their own file.)
release="${OS_RELEASE:-/etc/os-release}"
field() {
    sed -n "s/^$1=//p" "$release" 2>/dev/null | tr -d "\"'"
}
system=
for name in $(field ID) $(field ID_LIKE); do
    case "$name" in
    arch) system=arch get="pacman -S" ;;
    debian | ubuntu) system=debian get="apt install" ;;
    fedora) system=fedora get="dnf install" ;;
    suse | opensuse) system=suse get="zypper install" ;;
    *) continue ;;
    esac
    break
done

# What the package with this library is called here.
package() {
    case "$system $1" in
    "arch libmpv.so.2") echo mpv ;;
    "fedora libmpv.so.2") echo mpv-libs ;;
    *" libmpv.so.2") echo libmpv2 ;;
    "debian "*xkbcommon* | "suse "*xkbcommon*) echo "${1%.so.*}" | sed 's/x11$/x11-/; s/$/0/' ;;
    "debian libxcb.so.1" | "suse libxcb.so.1") echo libxcb1 ;;
    *" libxkbcommon"* | *" libxcb.so.1") echo "${1%.so.*}" ;;
    esac
}

# The command that installs these libraries, or their names where it is not known.
how_to_get() {
    packages=
    for library in "$@"; do
        packages="$packages $([ -z "$system" ] || package "$library")"
    done
    # shellcheck disable=SC2086
    set -- "$#" $packages
    count=$1
    shift
    echo
    if [ "$#" -gt 0 ] && [ "$#" -eq "$count" ]; then
        echo "This installs what is missing:"
        echo "  sudo $get $*"
    else
        echo "Install your system's packages for what is missing."
    fi
}

# It plays with mpv's library, which it finds when it starts.
mpv=
if ! { PATH="$PATH:/sbin:/usr/sbin" ldconfig -p 2>/dev/null | grep -q 'libmpv\.so\.2'; }; then
    mpv=libmpv.so.2
fi
# Ubuntu 22.04, and what is made from it, has an mpv from before that.
old_mpv=
if [ -n "$mpv" ] && [ "$(field UBUNTU_CODENAME)" = jammy ]; then
    mpv= old_mpv=yes
fi

if [ -n "$missing" ]; then
    echo "esseFiN is installed, but it cannot start yet. These libraries are missing here:"
    printf '  %s\n' $missing
else
    echo "esseFiN is installed. Start it from your applications menu, or run: $bin/essefin"
fi
if [ -n "$mpv" ]; then
    echo
    echo "To play videos it needs mpv's library (libmpv.so.2), which was not found here."
fi
if [ -n "$missing$mpv" ]; then
    # shellcheck disable=SC2086
    how_to_get $missing $mpv
fi
if [ -n "$old_mpv" ]; then
    echo
    echo "It cannot play videos here: this version of your system only has an older mpv than it needs"
    echo "(libmpv.so.2). Ubuntu 24.04, Linux Mint 22 and newer have it."
fi
