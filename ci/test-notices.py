#!/usr/bin/env python3
"""Tests ci/notices.py, and that every archive of a release gets what it writes."""

import pathlib
import re
import tempfile
import unittest

import notices

WORKFLOWS = notices.TOP / ".github" / "workflows"


def package(name, licence="MIT", folder=".", ours=False, authors=()):
    return {"id": name, "name": name, "version": "1.0.0", "license": licence, "authors": list(authors),
            "repository": None, "manifest_path": str(pathlib.Path(folder) / "Cargo.toml"),
            "source": None if ours else "registry"}


def workspace(needs):
    """As cargo describes it. `needs`: of each package what it needs, and for what."""
    ours = ("weavr-cli", "weavr-core", "weavr-tool")
    nodes = [{"id": of, "deps": [{"pkg": name, "dep_kinds": [{"kind": k} for k in kinds]}
                                 for name, kinds in its.items()]} for of, its in needs.items()]
    return {"packages": [package(n, ours=n in ours) for n in needs], "workspace_members": list(ours),
            "resolve": {"nodes": nodes}}


class Notices(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = pathlib.Path(folder.name)

    def holds(self, name, files, licence="MIT", authors=()):
        folder = self.folder / name
        folder.mkdir()
        for file, text in files.items():
            (folder / file).write_bytes(text.encode())
        return package(name, licence, folder, authors=authors)

    def test_what_is_built_into_the_two_programs_and_nothing_else(self):
        meta = workspace({
            "weavr-cli": {"clap": [None]},
            "weavr-core": {"tokio": [None], "cc": ["build"], "axum": ["dev"], "both": ["dev", None]},
            "weavr-tool": {"only-the-tool": [None]},
            "tokio": {"mio": [None], "autocfg": ["build"]},
            **{name: {} for name in ("clap", "cc", "axum", "both", "only-the-tool", "mio", "autocfg")},
        })
        found = [p["name"] for p in notices.built_in(meta)]
        self.assertEqual(found, ["both", "clap", "mio", "tokio"])
        with self.assertRaises(SystemExit):
            notices.built_in(meta, ("weavr-cli", "weavr-gone"))

    def test_the_texts_of_a_package_are_its_own(self):
        two = self.holds("two", {"LICENSE-MIT": "one\r\ntext\r\n", "license.txt": "other", "README": "no"})
        self.assertEqual(sorted(notices.texts(two)), ["one\ntext", "other"])

    def test_the_standard_text_stands_in_only_where_it_is_known(self):
        either = self.holds("either", {"LICENSE": " \n"}, "MIT OR Apache-2.0")
        self.assertIn("Apache License", notices.texts(either)[0])
        mit = self.holds("mit", {}, authors=["deniz"])
        self.assertIn("Copyright (c) deniz", notices.texts(mit)[0])
        for licence in ("BSD-3-Clause", None):
            with self.assertRaises(SystemExit):
                notices.texts(self.holds(f"without-{licence}", {}, licence))

    def test_every_package_is_named_and_the_same_text_stands_there_once(self):
        a, b = (self.holds(name, {"LICENSE": "the same"}) for name in "ab")
        c = self.holds("c", {"LICENSE": "another"})
        text = notices.notices([a, b, c])
        for name in "abc":
            self.assertIn(f"{name} 1.0.0 - MIT - https://crates.io/crates/{name}\n", text)
        self.assertEqual((text.count("the same"), text.count("another")), (1, 1))
        self.assertIn("a 1.0.0, b 1.0.0\n", text)
        with self.assertRaises(SystemExit):
            notices.notices([])

    def test_every_archive_holds_both_files_for_its_own_target(self):
        packed = []
        for workflow in ("publish.yml", "build-apple-silicon.yml", "checks.yml"):
            steps = re.split(r"\n      - ", (WORKFLOWS / workflow).read_text(encoding="utf-8"))
            for step in steps:
                makes = [line for line in step.splitlines()
                         if re.search(r"tar -czf|zip -j|zipfile -c", line) and "weavr-core" in line]
                if not makes:
                    continue
                self.assertIn("ci/notices.py", step, workflow)
                for line in makes:
                    self.assertIn(notices.OWN, line, workflow)
                    self.assertIn(notices.OTHERS, line, workflow)
                packed += re.findall(r'-(windows|linux|macos)-([\w${}. ]+?)\.(?:zip|tar\.gz)"', step)
        # Linux stands there once for both of its machines.
        self.assertEqual(sorted(system for system, _ in packed), ["linux", "macos", "macos", "windows"])


if __name__ == "__main__":
    unittest.main()
