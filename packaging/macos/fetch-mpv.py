#!/usr/bin/env python3
"""Fetches mpv's library for the Mac program, with the libraries it needs, each
packed as FOLDER/NAME.dylib.xz. Runs on a Mac with Apple's command line tools.

    python3 packaging/macos/fetch-mpv.py FOLDER

With ESSEFIN_MPV=FOLDER cargo puts them into the program (build.rs).

They are the libraries of IINA (https://iina.io), which draws with mpv the way
esseFiN does, for macOS 11 and newer on Apple silicon. IINA builds and publishes
them at https://github.com/iina/deps-buildscripts. Exactly these, by their
checksum. For newer ones take a later release there and its checksum, and change
what licenses.txt says of it.
"""

import concurrent.futures
import hashlib
import io
import lzma
import pathlib
import subprocess
import sys
import tempfile
import zipfile

RELEASE = "iina-1.5.0-release"
FILE = "iina-deps-arm64.zip"
SHA256 = "ec7266468a297b907eadbb473c7b3d2992cd274c40d379d8e0e8910caedfae50"
FROM = f"https://github.com/iina/deps-buildscripts/releases/download/{RELEASE}/{FILE}"
MPV = "libmpv.2.dylib"


def pack(library, folder):
    # An ad-hoc signature, as the program has: Apple silicon runs nothing without one.
    subprocess.run(["codesign", "--force", "--sign", "-", library], check=True, stderr=subprocess.DEVNULL)
    packed = folder / f"{library.name}.xz"
    packed.write_bytes(lzma.compress(library.read_bytes(), check=lzma.CHECK_SHA256, preset=6))
    return packed.stat().st_size


def main():
    folder = pathlib.Path(sys.argv[1])
    folder.mkdir(parents=True, exist_ok=True)
    data = subprocess.run(["curl", "-sSfL", "--retry", "3", "--max-time", "300", FROM], check=True, stdout=subprocess.PIPE).stdout
    found = hashlib.sha256(data).hexdigest()
    if found != SHA256:
        sys.exit(f"{FILE} is another file than expected: {found}")
    for old in folder.glob("*.dylib.xz"):
        old.unlink()
    with tempfile.TemporaryDirectory() as work:
        archive = zipfile.ZipFile(io.BytesIO(data))
        libraries = [pathlib.Path(archive.extract(name, work)) for name in archive.namelist() if name.endswith(".dylib")]
        # It finds the others beside itself, wherever that is. They ask for each other the same way.
        mpv = next(library for library in libraries if library.name == MPV)
        subprocess.run(["install_name_tool", "-add_rpath", "@loader_path", mpv], check=True, stderr=subprocess.DEVNULL)
        with concurrent.futures.ThreadPoolExecutor() as pool:
            sizes = list(pool.map(lambda library: pack(library, folder), libraries))
    print(folder, len(sizes), "libraries,", sum(sizes), "bytes")


main()
