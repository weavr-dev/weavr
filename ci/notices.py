#!/usr/bin/env python3
"""Puts the licences that go with weavr and weavr-core beside them, for the archive of a release.

    python3 ci/notices.py <Rust target> <folder>

LICENSE is Weavr's own. THIRD-PARTY-NOTICES names every package that is built into the two programs
for that target, with the text of its licence: MIT, BSD-3-Clause and Unicode-3.0 ask for it to go
with a program. The texts come from the packages themselves; for one that holds none, the standard
text of its licence stands in. Without either there is no release.

Taken over from packaging/third_party.py of the repository weavr-app.
"""

import json
import pathlib
import shutil
import subprocess
import sys

TOP = pathlib.Path(__file__).resolve().parent.parent
PROGRAMS = ("weavr-cli", "weavr-core")
OWN, OTHERS = "LICENSE", "THIRD-PARTY-NOTICES"
MIT = """MIT License

Copyright (c) {holders}

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."""


def metadata(target):
    command = ["cargo", "metadata", "--format-version=1", "--locked", "--filter-platform", target]
    done = subprocess.run(command, cwd=TOP, check=True, stdout=subprocess.PIPE)
    return json.loads(done.stdout)


def built_in(meta, programs=PROGRAMS):
    """Everything from elsewhere that the programs reach without a build or test dependency."""
    names = {p["id"]: p["name"] for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    todo = [m for m in meta["workspace_members"] if names[m] in programs]
    if len(todo) != len(programs):
        sys.exit(f"not every program is in the workspace: {', '.join(programs)}")
    seen = set()
    while todo:
        node = todo.pop()
        if node in seen:
            continue
        seen.add(node)
        todo += [d["pkg"] for d in nodes[node]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    found = [p for p in meta["packages"] if p["id"] in seen and p["source"]]
    return sorted(found, key=lambda p: (p["name"], p["version"]))


def texts(package):
    folder = pathlib.Path(package["manifest_path"]).parent
    names = ("license", "licence", "copying", "copyright", "notice", "unlicense")
    files = [f for f in sorted(folder.iterdir()) if f.is_file() and f.name.lower().startswith(names)]
    found = [f.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip() for f in files]
    return [text for text in found if text] or [standard(package)]


def standard(package):
    licence = package["license"] or ""
    if "Apache-2.0" in licence:
        return (TOP / OWN).read_text(encoding="utf-8").strip()
    if "MIT" in licence:
        return MIT.format(holders=", ".join(package["authors"]) or f"the {package['name']} developers")
    sys.exit(f"{package['name']} holds no text for its licence ({licence or 'none named'})")


def notices(packages):
    if not packages:
        sys.exit("no packages found")
    lines = ["Weavr is built with the following packages. Their licences are below.", ""]
    same = {}
    for package in packages:
        name = f"{package['name']} {package['version']}"
        where = package["repository"] or f"https://crates.io/crates/{package['name']}"
        lines.append(f"{name} - {package['license'] or 'see the text'} - {where}")
        for text in texts(package):
            same.setdefault(text, []).append(name)
    for text, users in same.items():
        lines += ["", "=" * 80, ", ".join(dict.fromkeys(users)), "-" * 80, text]
    return "\n".join(lines) + "\n"


def main(target, folder):
    packages = built_in(metadata(target))
    folder = pathlib.Path(folder)
    (folder / OTHERS).write_text(notices(packages), encoding="utf-8", newline="\n")
    shutil.copyfile(TOP / OWN, folder / OWN)
    print(f"{len(packages)} packages for {target}: {folder / OTHERS}")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main(*sys.argv[1:])
