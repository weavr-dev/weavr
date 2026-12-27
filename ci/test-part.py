#!/usr/bin/env python3
"""Tests ci/part.py."""

import glob
import os
import subprocess
import sys
import unittest

import part

HERE = os.path.dirname(os.path.abspath(__file__))


def packages():
    found = set()
    for manifest in glob.glob(os.path.join(os.path.dirname(HERE), "*", "*", "Cargo.toml")):
        with open(manifest, encoding="utf-8") as file:
            found.add(next(line.split('"')[1] for line in file if line.startswith("name = ")))
    return found


class Part(unittest.TestCase):
    def test_every_package_is_in_one_part_and_no_part_is_empty(self):
        self.assertEqual({part.of(p, "any") for p in packages()}, {"1", "2", "3"})
        self.assertLessEqual(set(part.NAMED), packages(), "a package that is named here is gone")

    def run_as(self, number, package):
        program = [sys.executable, "-c", "import sys; print('it', 'ran'); sys.exit(101)"]
        environment = {**os.environ, "CARGO_PKG_NAME": package}
        if package is None:
            del environment["CARGO_PKG_NAME"]
        done = subprocess.run([sys.executable, os.path.join(HERE, "part.py"), number, *program],
                              env=environment, capture_output=True, text=True)
        return done.returncode, "it ran" in done.stdout

    def test_a_program_runs_in_its_own_part_only_and_its_result_counts(self):
        self.assertEqual(self.run_as("3", "weavr-core"), (101, True))
        self.assertEqual(self.run_as("1", "weavr-core"), (0, False))
        self.assertEqual(self.run_as("1", "weavr-session"), (101, True))
        self.assertEqual(self.run_as("2", "weavr-core"), (0, False))
        self.assertEqual(self.run_as("1", "weavr-cli"), (0, False))
        self.assertEqual(self.run_as("2", "weavr-cli"), (101, True))

    # The name that cargo gives a test program: that of its file, and sixteen signs.
    def test_a_long_program_of_the_core_is_in_the_part_that_names_it(self):
        self.assertEqual(part.of("weavr-core", "continuing-0123456789abcdef.exe"), "1")
        self.assertEqual(part.of("weavr-core", "agents-0123456789abcdef"), "2")
        self.assertEqual(part.of("weavr-core", "requests-0123456789abcdef.exe"), "3")
        self.assertEqual(part.of("weavr-cli", "agents-0123456789abcdef.exe"), "2")
        for name in part.LONG:
            self.assertTrue(os.path.exists(os.path.join(HERE, "..", "apps", "core", "tests", name + ".rs")), name)

    def test_a_program_of_nobody_or_a_part_that_does_not_exist_is_an_error(self):
        self.assertEqual(self.run_as("1", None)[1], False)
        self.assertNotEqual(self.run_as("1", None)[0], 0)
        self.assertNotEqual(self.run_as("4", "weavr-core")[0], 0)


if __name__ == "__main__":
    unittest.main()
