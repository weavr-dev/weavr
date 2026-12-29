#!/usr/bin/env python3
"""The list of a release, manifest.json: for every system the file, its version and its hashes.

    python3 ci/manifest.py new <version> <commit> <archive>...   prints the list of these archives
    python3 ci/manifest.py last <list> [<file name>...]          prints the last number given out
    python3 ci/manifest.py behind <list>       prints version and commit if Apple silicon lacks it
    python3 ci/manifest.py add <list> <list of one>    puts that build for Apple silicon into <list>
    python3 ci/manifest.py carry <list> <list before>  keeps the build for Apple silicon from before
    python3 ci/manifest.py files <list>...             prints the files they name

A release does not wait for a Mac with an Apple processor (apple-silicon.yml). Each build in the
list therefore says itself which version it is, and one of an earlier release may stand there.
"""

import datetime
import hashlib
import json
import os
import re
import sys
import tarfile
import zipfile

LATER = "macos-aarch64"
ARCHIVE = re.compile(r"-((?:windows|linux|macos)-(?:x86_64|aarch64))\.(?:zip|tar\.gz)$")
TIME = "%Y-%m-%dT%H:%M:%SZ"


def number(version):
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        sys.exit(f"not a version number: {version!r}")
    return tuple(int(part) for part in version.split("."))


def hash_of(content):
    return hashlib.sha256(content).hexdigest()


def programs(path):
    """The programs in it. An installed Weavr knows by these whether it has a release already."""
    names = ("weavr-core", "weavr")
    if path.endswith(".zip"):
        with zipfile.ZipFile(path) as packed:
            return {name: hash_of(packed.read(name + ".exe")) for name in names}
    with tarfile.open(path) as packed:
        return {name: hash_of(packed.extractfile(name).read()) for name in names}


def new(version, commit, *archives):
    release = {"version": version, "commit": commit,
               "date": datetime.datetime.now(datetime.timezone.utc).strftime(TIME)}
    targets = {}
    for path in archives:
        name = os.path.basename(path)
        target = ARCHIVE.search(name) or sys.exit(f"{name} does not say its system")
        with open(path, "rb") as file:
            sha = hash_of(file.read())
        # Last the programs: install.sh reads a system up to the first closing brace.
        targets[target[1]] = {**release, "file": name, "sha256": sha, "programs": programs(path)}
    return {**release, "targets": dict(sorted(targets.items()))}


def last(manifest, names):
    """Also the number of a file whose list never came: a file name is not used for two builds."""
    given = [found[1] for name in names if (found := re.match(r"weavr-(\d+\.\d+\.\d+)-", name))]
    return max([manifest["version"], *given], key=number)


def behind(manifest):
    return manifest["targets"].get(LATER, {}).get("commit") != manifest["commit"]


def with_later(manifest, build):
    return {**manifest, "targets": dict(sorted({**manifest["targets"], LATER: build}.items()))}


def after(date, before):
    """The date of a list that takes the place of `before`: whoever has that one takes a newer date only."""
    if "date" not in before:
        return date
    least = datetime.datetime.strptime(before["date"], TIME) + datetime.timedelta(seconds=1)
    return max(date, least.strftime(TIME))


def add(manifest, one):
    """The list with that build in it; None if the one there is as new. The release may have gone on
    meanwhile: its version and commit stay, and only the date says that the list is another one."""
    if set(one["targets"]) != {LATER}:
        sys.exit(f"only {LATER} is added later, not {', '.join(one['targets'])}")
    build, there = one["targets"][LATER], manifest["targets"].get(LATER)
    if number(build["version"]) > number(manifest["version"]):
        sys.exit(f"{build['version']} is not out: the list is that of {manifest['version']}")
    if there and number(there["version"]) >= number(build["version"]):
        return None
    return {**with_later(manifest, build), "date": after(build["date"], manifest)}


def complete(manifest, build):
    """The list of the release with that number, with that build in it; None if it holds one. Its
    date stays: it is older than that of every list `edge` had since, and the newest date wins."""
    if (build["version"], build["commit"]) != (manifest["version"], manifest["commit"]):
        sys.exit(f"{build['file']} ({build['commit']}) is no build of {manifest['version']} ({manifest['commit']})")
    return None if LATER in manifest["targets"] else with_later(manifest, build)


def carry(manifest, before):
    """The list of a release that takes the place of `before`. A run that is repeated after a newer
    release came out must not: its number was given again, or is lower."""
    if "version" in before:
        there, ours = number(before["version"]), number(manifest["version"])
        if there > ours or (there == ours and before["commit"] != manifest["commit"]):
            sys.exit(f"{before['version']} ({before['commit']}) is out: this older run releases nothing")
    manifest = {**manifest, "date": after(manifest["date"], before)}
    if LATER in manifest["targets"] or LATER not in before["targets"]:
        return manifest
    return with_later(manifest, before["targets"][LATER])


def read(path):
    with open(path, encoding="utf-8") as file:
        return json.load(file)


def text(manifest):
    return json.dumps(manifest, indent=2) + "\n"


def write(path, manifest):
    with open(path, "w", encoding="utf-8", newline="\n") as file:
        file.write(text(manifest))


def main(todo="", *args):
    if todo == "new" and len(args) > 2:
        print(text(new(*args)), end="")
    elif todo == "last" and args:
        print(last(read(args[0]), args[1:]))
    elif todo == "behind" and len(args) == 1:
        manifest = read(args[0])
        if behind(manifest):
            print(manifest["version"], manifest["commit"])
    elif todo == "add" and len(args) == 2:
        added = add(read(args[0]), read(args[1]))
        if added:
            write(args[0], added)
            print("added")
    elif todo == "carry" and len(args) == 2:
        write(args[0], carry(read(args[0]), read(args[1])))
    elif todo == "files" and args:
        print(*sorted({build["file"] for path in args for build in read(path)["targets"].values()}), sep="\n")
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(*sys.argv[1:])
