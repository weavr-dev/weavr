#!/usr/bin/env python3
"""Tests install/version.py."""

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

    def test_what_is_no_number_stops_the_release(self):
        for wrong in ("latest", "1.0", "1.0.1-rc.1", "<html>"):
            with self.assertRaises(SystemExit):
                version.following("1.0.1", wrong)

    def test_only_our_own_packages_get_the_number(self):
        changed = version.in_lock(LOCK, {"shop", "serde"}, "1.0.2")
        self.assertEqual(changed, LOCK.replace('"shop"\nversion = "0.1.0"', '"shop"\nversion = "1.0.2"'))


if __name__ == "__main__":
    unittest.main()
