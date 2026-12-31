#!/bin/sh
# Makes the application and its disk image from the program that
# `cargo build --release` made: dist/essefin-VERSION-macos-arm64.dmg. Beside it
# goes the program alone, dist/essefin-macos-arm64: installed copies fetch that
# one to update themselves (src/system/updates.rs has its name).
#
#   packaging/macos/package.sh            the version of Cargo.toml
#   packaging/macos/package.sh latest     another name for the file
#
# BUILT is the folder cargo built into, if that is not target/release.
set -eu

cd "$(dirname "$0")/../.."
number=$(grep -m1 '^version = ' Cargo.toml | cut -d'"' -f2)
version=${1:-$number}
built=${BUILT:-target/release}

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
app="$work/stage/esseFiN.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" dist
cp "$built/essefin" "$app/Contents/MacOS/essefin"
strip "$app/Contents/MacOS/essefin"
sed "s/@VERSION@/$number/g" packaging/macos/Info.plist > "$app/Contents/Info.plist"
cp LICENSE licenses.txt "$app/Contents/Resources/"
packaging/third-party.py > "$app/Contents/Resources/third-party-licenses.txt"

# The icon, in the sizes macOS wants.
set="$work/essefin.iconset"
mkdir "$set"
for size in 16 32 128 256 512; do
    cp "assets/essefin-$size.png" "$set/icon_${size}x${size}.png"
    cp "assets/essefin-$((size * 2)).png" "$set/icon_${size}x${size}@2x.png"
done
iconutil -c icns "$set" -o "$app/Contents/Resources/essefin.icns"

# Not signed with a developer certificate; an ad-hoc signature lets it run.
codesign --force --deep --sign - "$app"
# The program alone cannot keep the signature of the whole application.
cp "$built/essefin" "dist/essefin-macos-$(uname -m)"
strip "dist/essefin-macos-$(uname -m)"
codesign --force --sign - "dist/essefin-macos-$(uname -m)"
ln -s /Applications "$work/stage/Applications"
# An explicit size: left to guess, hdiutil makes the image too small and fails
# with "No space left on device".
hdiutil create -volname esseFiN -srcfolder "$work/stage" -ov -format UDZO -fs HFS+ -size 400m \
    "dist/essefin-$version-macos-$(uname -m).dmg"
