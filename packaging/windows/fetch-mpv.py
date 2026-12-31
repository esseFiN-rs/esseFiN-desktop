#!/usr/bin/env python3
"""Fetches mpv's library for the Windows program, as FOLDER/libmpv-2.dll.xz.

    python packaging/windows/fetch-mpv.py FOLDER

With ESSEFIN_MPV=FOLDER cargo puts it into the program (build.rs).

It is a build of https://github.com/shinchiro/mpv-winbuild-cmake, for every
64-bit processor. Exactly this one, by its checksum. They keep about thirty
releases: when this one is gone, take a newer one, and its checksum from there,
and change what licenses.txt says of it. Needs 7-Zip (7z).
"""

import hashlib
import lzma
import pathlib
import subprocess
import sys
import tempfile
import urllib.request

RELEASE = "20261210"
FILE = f"mpv-dev-x86_64-{RELEASE}-git-afd386480c.7z"
SHA256 = "9f7cb0c52e4e1297aa5ab2e33fe59273b81646a8d93b9361042d8d4c875d3af5"
FROM = f"https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/{RELEASE}/{FILE}"
WANTED = "libmpv-2.dll"


def main():
    folder = pathlib.Path(sys.argv[1])
    folder.mkdir(parents=True, exist_ok=True)
    try:
        with urllib.request.urlopen(FROM, timeout=300) as answer:
            data = answer.read()
    except OSError as why:
        sys.exit(f"{FROM}: {why}. If that release is gone, see the head of this file.")
    found = hashlib.sha256(data).hexdigest()
    if found != SHA256:
        sys.exit(f"{FILE} is another file than expected: {found}")
    with tempfile.TemporaryDirectory() as work:
        archive = pathlib.Path(work) / FILE
        archive.write_bytes(data)
        subprocess.run(["7z", "e", "-y", f"-o{work}", str(archive), WANTED], check=True, stdout=subprocess.DEVNULL)
        library = (pathlib.Path(work) / WANTED).read_bytes()
    packed = folder / f"{WANTED}.xz"
    # The filter for programs makes it a good deal smaller.
    filters = [{"id": lzma.FILTER_X86}, {"id": lzma.FILTER_LZMA2, "preset": 6}]
    packed.write_bytes(lzma.compress(library, check=lzma.CHECK_SHA256, filters=filters))
    print(packed, packed.stat().st_size)


main()
