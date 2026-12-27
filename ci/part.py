#!/usr/bin/env python3
"""Runs a test program if it belongs to this part of the tests, for checks.yml.

The tests that drive real terminals take minutes on Windows, one program after the other, so three
machines share them. All build the same; `cargo test` starts every test program through this:

    CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUNNER="python <here>/ci/part.py 1" cargo test --workspace

A package that is not named below is in part 2, so a new one is never left out.
"""

import os
import subprocess
import sys

NAMED = {"weavr-session": "1", "weavr-core": "3"}
# weavr-core alone takes most of the time (2026-12-27: 336 of 473 seconds): two long programs of it go to the others.
LONG = {"continuing": "1", "agents": "2"}


def of(package, program):
    if package == "weavr-core" and program.split("-")[0] in LONG:
        return LONG[program.split("-")[0]]
    return NAMED.get(package, "2")


def main(number, *program):
    if number not in ("1", "2", "3"):
        sys.exit(f"there is no part {number}")
    package = os.environ.get("CARGO_PKG_NAME") or sys.exit("cargo did not say whose test this is")
    name = os.path.basename(program[0])
    if of(package, name) != number:
        print(f"in another part: {package}, {name}")
        return 0
    return subprocess.run(program).returncode


if __name__ == "__main__":
    sys.exit(main(*sys.argv[1:]))
