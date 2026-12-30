#!/bin/sh
# Draws every icon file from the SVGs in assets/. Run it after changing one:
#
#   packaging/make-icons.sh
#
# essefin.svg is the icon. At 32 pixels and below its edges fall between pixels
# and blur, so those sizes have their own drawings: essefin-16.svg, -24 and -32.
#
# Needs rsvg-convert (librsvg). The results are committed, so building esseFiN
# doesn't need it.
set -eu

cd "$(dirname "$0")/.."

for size in 16 24 32 48 64 128 256 512 1024; do
    svg="assets/essefin-$size.svg"
    [ -f "$svg" ] || svg="assets/essefin.svg"
    rsvg-convert -w "$size" -h "$size" "$svg" -o "assets/essefin-$size.png"
done
