#!/usr/bin/env python3
"""Lists every Rust package that is compiled into esseFiN, with its licence.

    packaging/third-party.py [TARGET] > third-party-licenses.txt

TARGET is a Rust target such as x86_64-pc-windows-msvc; without one it is this
computer. The texts are those in the packages themselves, as cargo has fetched
them for the build. What is not Rust (fonts, texts) is in licenses.txt.
"""

import json
import os
import re
import subprocess
import sys

LICENCE = re.compile(r"^(licen[cs]es?|copying|copyright|notice|unlicense|authors)([-_.].*)?$", re.I)
# In our own repositories, under esseFiN's own licence.
OURS = ("essefin", "essefin-engine", "jellyfin-api", "media-rules", "mpv", "subtitle-files", "symphh-engine", "symphh-opus")


def this_computer():
    said = subprocess.run(["rustc", "-vV"], check=True, capture_output=True, text=True).stdout
    return re.search(r"^host: (.*)$", said, re.M).group(1)


def packages(target):
    """What ends up in the program: no build scripts, no macros, no tests."""
    said = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target],
        check=True,
        stdout=subprocess.PIPE,
        text=True,
        encoding="utf-8",
    ).stdout
    data = json.loads(said)
    by_id = {p["id"]: p for p in data["packages"]}
    nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
    found, left = set(), [data["resolve"]["root"]]
    while left:
        one = left.pop()
        if one in found or any("proc-macro" in t["kind"] for t in by_id[one]["targets"]):
            continue
        found.add(one)
        left += [d["pkg"] for d in nodes[one]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    return sorted((by_id[i] for i in found), key=lambda p: (p["name"].lower(), p["version"]))


def texts(package):
    folder = os.path.dirname(package["manifest_path"])
    files = [f for f in sorted(os.listdir(folder)) if LICENCE.match(f) and os.path.isfile(os.path.join(folder, f))]
    named = package.get("license_file")
    if named and named not in files and os.path.isfile(os.path.join(folder, named)):
        files.append(named)
    for f in files:
        with open(os.path.join(folder, f), encoding="utf-8", errors="replace") as opened:
            text = "\n".join(line.rstrip() for line in opened.read().replace("\r\n", "\n").split("\n")).strip()
        if text:
            yield text


def place(package):
    source = package["source"] or ""
    if source.startswith("git+"):
        return source[4:]
    return f"https://crates.io/crates/{package['name']}/{package['version']}"


def main():
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    target = sys.argv[1] if len(sys.argv) > 1 else this_computer()
    all_of_them = [p for p in packages(target) if p["name"] not in OURS]
    print(f"The {len(all_of_them)} Rust packages in esseFiN for {target}, and their licences.")
    print("The source of each is at the address beside it.\n")
    # Many have the same text, word for word.
    holders = {}
    without = []
    for p in all_of_them:
        said = p["license"] or f"see {p.get('license_file')}"
        print(f"{p['name']} {p['version']}: {said}\n    {place(p)}")
        got = list(texts(p))
        for text in got:
            holders.setdefault(text, []).append(f"{p['name']} {p['version']}")
        if not got:
            without.append(p)
    if without:
        print("\nThese bring no text of their own; the licence they name is below, with others:")
        for p in without:
            people = ", ".join(re.sub(r"\s*<.*?>", "", a) for a in p["authors"]) or "its contributors"
            print(f"    {p['name']} {p['version']} ({p['license']}), by {people}")
    for text, names in holders.items():
        print("\n" + "=" * 80)
        print(", ".join(names))
        print("=" * 80 + "\n")
        print(text)


main()
