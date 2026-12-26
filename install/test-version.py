#!/usr/bin/env python3
"""Tests install/version.py."""

import pathlib
import subprocess
import sys
import tempfile
import unittest

import version

LOCK = """version = 4

[[package]]
name = "serde"
version = "0.1.0"
source = "registry+https://example.org"

[[package]]
name = "shop"
version = "0.1.0"
dependencies = [
 "serde",
]

[[package]]
name = "copied"
version = "0.1.0"
"""


class Version(unittest.TestCase):
    def test_a_higher_number_in_the_source_is_taken(self):
        self.assertEqual(version.following("1.0.1", "0.1.0"), "1.0.1")
        self.assertEqual(version.following("1.1.0", "1.0.9"), "1.1.0")
        self.assertEqual(version.following("1.0.1", ""), "1.0.1")

    def test_else_the_one_before_is_raised(self):
        self.assertEqual(version.following("1.0.1", "1.0.1"), "1.0.2")
        self.assertEqual(version.following("1.0.1", "1.0.9"), "1.0.10")
        self.assertEqual(version.following("1.0.9", "1.0.10"), "1.0.11")

    def test_a_number_that_a_tag_has_is_not_given_again(self):
        """Somebody tagged v1.1.0; the merge that follows must not become 1.1.0 or less."""
        tags = ["v1.0.9", "v1.0.10", "v1.1.0"]
        self.assertEqual(version.following("1.1.0", version.highest("1.0.36", tags)), "1.1.1")
        self.assertEqual(version.following("1.0.1", version.highest("1.0.36", tags)), "1.1.1", "tagged on a branch")
        self.assertEqual(version.following("1.2.0", version.highest("1.0.36", tags)), "1.2.0", "raised since")
        self.assertEqual(version.following("1.0.1", version.highest("1.1.5", tags)), "1.1.6", "a repair of an old one")
        self.assertEqual(version.highest("", tags), "1.1.0")
        self.assertEqual(version.highest("", []), "")

    def test_a_tag_that_is_no_plain_number_counts_for_nothing(self):
        for tag in ("v1.1.0-rc.1", "v2", "v1.1", "vacation", "1.1.0", "xv1.1.0", ""):
            self.assertEqual(version.highest("1.0.36", [tag]), "1.0.36", tag)

    def test_next_takes_the_tags_as_they_come(self):
        here = pathlib.Path(__file__).resolve().parent
        with tempfile.TemporaryDirectory() as folder:
            (pathlib.Path(folder) / "Cargo.toml").write_text('version = "1.0.1"\n', encoding="utf-8")
            for given, number in ((["1.0.36", "v1.1.0", "v1.1.1-rc.1"], "1.1.1"), (["1.0.36"], "1.0.37"),
                                  ([""], "1.0.1"), (["", "v1.0.1"], "1.0.2")):
                said = subprocess.run([sys.executable, str(here / "version.py"), "next", *given],
                                      cwd=folder, capture_output=True, text=True)
                self.assertEqual((said.stdout, said.returncode), (number + "\n", 0), said.stderr)

    def test_what_is_no_number_stops_the_release(self):
        for wrong in ("latest", "1.0", "1.0.1-rc.1", "<html>"):
            with self.assertRaises(SystemExit):
                version.following("1.0.1", wrong)

    def test_only_our_own_packages_get_the_number(self):
        changed = version.in_lock(LOCK, {"shop", "serde"}, "1.0.2")
        self.assertEqual(changed, LOCK.replace('"shop"\nversion = "0.1.0"', '"shop"\nversion = "1.0.2"'))


if __name__ == "__main__":
    unittest.main()
