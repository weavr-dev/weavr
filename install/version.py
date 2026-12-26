#!/usr/bin/env python3
"""The number of a release (update-2, V-1 and V-2).

    python3 install/version.py next <number of the release before, or nothing> [<tag>...]
    python3 install/version.py set <number>

`next` prints the number in Cargo.toml if that is higher than the one before, else the one before
with its last part raised by one. A tag vX.Y.Z has its number for good, whoever made it: the
highest of them counts as the one before, too. `set` writes a number into Cargo.toml and
Cargo.lock, for the build of that release only: nothing commits it.
"""

import json
import pathlib
import re
import subprocess
import sys

IN_TOML = re.compile(r'^version = "([^"]*)"', re.M)


def parts(number):
    if not re.fullmatch(r"\d+\.\d+\.\d+", number):
        sys.exit(f"not a version number: {number!r}")
    return tuple(int(part) for part in number.split("."))


def highest(before, tags):
    """A tag with a suffix (v1.1.0-rc.1) is no release of its number."""
    numbers = [found[1] for tag in tags if (found := re.fullmatch(r"v(\d+\.\d+\.\d+)", tag))]
    return max([before, *numbers] if before else numbers, key=parts, default="")


def following(ours, before):
    if not before or parts(ours) > parts(before):
        return ".".join(map(str, parts(ours)))
    major, minor, last = parts(before)
    return f"{major}.{minor}.{last + 1}"


def in_lock(lock, names, number):
    """The lock file with that number for the packages `names` of this repository."""
    def one(block):
        name = re.search(r'^name = "([^"]*)"', block, re.M)
        if name and name[1] in names and "\nsource = " not in block:
            return IN_TOML.sub(f'version = "{number}"', block, count=1)
        return block

    return "[[package]]".join(one(block) for block in lock.split("[[package]]"))


def main(todo, number="", *tags):
    toml = pathlib.Path("Cargo.toml")
    text = toml.read_text(encoding="utf-8")
    if todo == "next":
        print(following(IN_TOML.search(text)[1], highest(number, tags)))
    elif todo == "set" and not tags:
        number = ".".join(map(str, parts(number)))
        toml.write_text(IN_TOML.sub(f'version = "{number}"', text, count=1), encoding="utf-8", newline="\n")
        said = subprocess.run(["cargo", "metadata", "--no-deps", "--offline", "--format-version", "1"],
                              capture_output=True, text=True, encoding="utf-8", check=True).stdout
        names = {package["name"] for package in json.loads(said)["packages"]}
        lock = pathlib.Path("Cargo.lock")
        lock.write_text(in_lock(lock.read_text(encoding="utf-8"), names, number), encoding="utf-8", newline="\n")
        print(f"this build is {number}")
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(*sys.argv[1:])
