#!/bin/sh
# Draws every icon file from the SVGs in assets/. Run it after changing one:
#
#   packaging/make-icons.sh
#
# essefin.svg is the icon. At 32 pixels and below its edges fall between pixels
# and blur, so those sizes have their own drawings: essefin-16.svg, -24 and -32.
#
# Needs rsvg-convert (librsvg) and magick (ImageMagick 7). The results are
# committed, so building esseFiN needs neither.
set -eu

cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# render SIZE FILE
render() {
    svg="assets/essefin-$1.svg"
    [ -f "$svg" ] || svg="assets/essefin.svg"
    rsvg-convert -w "$1" -h "$1" "$svg" -o "$2"
}

# Linux and macOS.
for size in 16 24 32 48 64 128 256 512 1024; do
    render "$size" "assets/essefin-$size.png"
done

# Windows: the program, its shortcuts and the installer.
set --
for size in 16 20 24 32 40 48 64 128 256; do
    render "$size" "$work/$size.png"
    set -- "$@" "$work/$size.png"
done
magick "$@" packaging/windows/essefin.ico

# The installer's pages, for normal and for high-resolution screens: a small
# picture at the top right, and a tall one beside the last page. Plain 24-bit
# BMPs, which every version of Inno Setup reads. They can't be see-through, so
# the icon sits on the white of the pages.
for size in 58 116; do
    render "$size" "$work/small.png"
    magick "$work/small.png" -background white -alpha remove -alpha off \
        "BMP3:packaging/windows/wizard-small-$size.bmp"
done
for width in 202 404; do
    height=$((width * 386 / 202))
    render $((width * 3 / 4)) "$work/large.png"
    magick "$work/large.png" -background white -alpha remove -alpha off \
        -gravity center -extent "${width}x${height}" \
        "BMP3:packaging/windows/wizard-$width.bmp"
done
