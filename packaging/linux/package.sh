#!/bin/sh
# Packs the program that `cargo build --release` made, with its icons, menu
# entry and installer, into dist/essefin-VERSION-linux-ARCH.tar.gz. Beside it
# goes the program alone, dist/essefin-linux-ARCH: installed copies fetch that
# one to update themselves (src/system/updates.rs has its name).
#
#   packaging/linux/package.sh            the version of Cargo.toml
#   packaging/linux/package.sh latest     another name for it
#
# BUILT is the folder cargo built into, if that is not target/release.
set -eu

cd "$(dirname "$0")/../.."
version=${1:-$(grep -m1 '^version = ' Cargo.toml | cut -d'"' -f2)}
built=${BUILT:-target/release}
name="essefin-$version-linux-$(uname -m)"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
dir="$work/$name"
mkdir -p "$dir/icons" dist
strip -o "$dir/essefin" "$built/essefin"
packaging/third-party.py > "$dir/third-party-licenses.txt"
cp LICENSE licenses.txt README.md packaging/linux/install.sh packaging/linux/essefin.desktop "$dir/"
# Every size up to 512; the 1024 one is for macOS.
cp assets/essefin.svg assets/essefin-??.png assets/essefin-???.png "$dir/icons/"
chmod 755 "$dir/install.sh" "$dir/essefin"
tar -czf "dist/$name.tar.gz" -C "$work" --owner=0 --group=0 "$name"
cp "$dir/essefin" "dist/essefin-linux-$(uname -m)"
echo "dist/$name.tar.gz"
echo "dist/essefin-linux-$(uname -m)"
