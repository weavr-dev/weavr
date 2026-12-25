#!/usr/bin/env python3
"""Runs a test program if it belongs to this part of the tests, for checks.yml.

The tests that drive real terminals take minutes on Windows, one program after the other, so two
machines share them. Both build the same; `cargo test` starts every test program through this:

    CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUNNER="python <here>/ci/part.py 1" cargo test --workspace

A package that is not named below is in part 2, so a new one is never left out.
"""

import os
import subprocess
import sys

# About half of the time (2026-12-25: 148 of 291 seconds).
FIRST = {"weavr-core", "weavr-session"}


def of(package):
    return "1" if package in FIRST else "2"


def main(number, *program):
    if number not in ("1", "2"):
        sys.exit(f"there is no part {number}")
    package = os.environ.get("CARGO_PKG_NAME") or sys.exit("cargo did not say whose test this is")
    if of(package) != number:
        print(f"in the other part: {package}, {os.path.basename(program[0])}")
        return 0
    return subprocess.run(program).returncode


if __name__ == "__main__":
    sys.exit(main(*sys.argv[1:]))
