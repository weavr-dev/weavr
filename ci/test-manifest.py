#!/usr/bin/env python3
"""Tests ci/manifest.py."""

import copy
import hashlib
import io
import json
import os
import pathlib
import subprocess
import sys
import tarfile
import tempfile
import unittest
import zipfile

import manifest

HERE = pathlib.Path(__file__).resolve().parent
ARM = "macos-aarch64"


def build(version, commit, target, date="2026-12-25T10:00:00Z"):
    return {"version": version, "commit": commit, "date": date,
            "file": f"weavr-{version}-{target}.tar.gz", "sha256": "0" * 64,
            "programs": {"weavr-core": "1" * 64, "weavr": "2" * 64}}


def release(version, commit, date="2026-12-25T10:00:00Z", arm=None):
    targets = {t: build(version, commit, t, date) for t in ("linux-x86_64", "macos-x86_64", "windows-x86_64")}
    if arm:
        targets[ARM] = arm
    return {"version": version, "commit": commit, "date": date, "targets": dict(sorted(targets.items()))}


OLD = build("1.0.7", "aaaaaaa", ARM, "2026-12-24T10:00:00Z")
NEW = build("1.0.8", "bbbbbbb", ARM, "2026-12-25T11:00:00Z")


class Behind(unittest.TestCase):
    def test_the_build_of_an_earlier_release_or_none_is_behind(self):
        self.assertTrue(manifest.behind(release("1.0.8", "bbbbbbb")))
        self.assertTrue(manifest.behind(release("1.0.8", "bbbbbbb", arm=OLD)))
        self.assertFalse(manifest.behind(release("1.0.8", "bbbbbbb", arm=NEW)))


class Add(unittest.TestCase):
    one = {**NEW, "targets": {ARM: NEW}}

    def test_only_its_entry_and_the_date_of_the_list_change(self):
        for before in (release("1.0.8", "bbbbbbb"), release("1.0.8", "bbbbbbb", arm=OLD)):
            kept = copy.deepcopy(before)
            after = manifest.add(before, self.one)
            self.assertEqual(before, kept, "what was given is left as it is")
            self.assertEqual(after["targets"].pop(ARM), NEW)
            self.assertGreater(after.pop("date"), kept.pop("date"))
            kept["targets"].pop(ARM, None)
            self.assertEqual(after, kept)

    def test_a_list_that_went_on_takes_it_and_stays_the_newer_release(self):
        after = manifest.add(release("1.0.9", "ccccccc", "2026-12-25T10:59:00Z", arm=OLD), self.one)
        self.assertEqual((after["version"], after["commit"]), ("1.0.9", "ccccccc"))
        self.assertEqual(after["targets"][ARM], NEW)
        self.assertTrue(manifest.behind(after))

    def test_the_date_of_the_list_never_goes_back_or_stays(self):
        """Whoever has the list already looks at its date only."""
        after = manifest.add(release("1.0.9", "ccccccc", "2026-12-25T12:00:00Z", arm=OLD), self.one)
        self.assertEqual(after["date"], "2026-12-25T12:00:01Z")

    def test_a_build_as_new_or_newer_stays(self):
        newer = build("1.0.10", "ddddddd", ARM)
        for there in (NEW, newer):
            self.assertIsNone(manifest.add(release("1.0.10", "ddddddd", arm=there), self.one))

    def test_a_build_of_a_release_that_is_not_out_is_refused(self):
        with self.assertRaises(SystemExit):
            manifest.add(release("1.0.7", "aaaaaaa"), self.one)

    def test_another_system_is_refused(self):
        with self.assertRaises(SystemExit):
            manifest.add(release("1.0.8", "bbbbbbb"), release("1.0.8", "bbbbbbb", arm=NEW))


class Complete(unittest.TestCase):
    """The list of the release with that number (ci/release.py), which holds its own builds only."""

    def test_its_build_comes_in_and_nothing_else_changes(self):
        """The date stays: whoever compares dates must never take this list for one after `edge`."""
        numbered = release("1.0.8", "bbbbbbb")
        kept = copy.deepcopy(numbered)
        self.assertEqual(manifest.complete(numbered, NEW), release("1.0.8", "bbbbbbb", arm=NEW))
        self.assertEqual(numbered, kept, "what was given is left as it is")

    def test_a_build_that_is_there_stays(self):
        self.assertIsNone(manifest.complete(release("1.0.8", "bbbbbbb", arm=NEW), {**NEW, "sha256": "3" * 64}))

    def test_a_build_of_another_release_or_commit_is_refused(self):
        for other in (OLD, build("1.0.8", "ddddddd", ARM), build("1.0.9", "bbbbbbb", ARM)):
            with self.assertRaises(SystemExit):
                manifest.complete(release("1.0.8", "bbbbbbb"), other)


class Carry(unittest.TestCase):
    def test_a_release_keeps_the_build_of_the_one_before(self):
        after = manifest.carry(release("1.0.8", "bbbbbbb"), release("1.0.7", "aaaaaaa", arm=OLD))
        self.assertEqual(after["targets"], release("1.0.8", "bbbbbbb", arm=OLD)["targets"])
        self.assertEqual(list(after["targets"]), sorted(after["targets"]))

    def test_nothing_else_is_kept_and_its_own_build_stays(self):
        alone = release("1.0.8", "bbbbbbb")
        before = release("1.0.7", "aaaaaaa", "2026-12-24T10:00:00Z")
        before["targets"]["plan9-mips"] = build("1.0.7", "aaaaaaa", "plan9-mips")
        self.assertEqual(manifest.carry(alone, before), alone)
        self.assertEqual(manifest.carry(alone, {"targets": {}}), alone)
        own = release("1.0.8", "bbbbbbb", arm=NEW)
        self.assertEqual(manifest.carry(own, release("1.0.7", "aaaaaaa", "2026-12-24T10:00:00Z", arm=OLD)), own)

    def test_an_older_run_that_is_repeated_does_not_take_the_place_of_a_newer_release(self):
        out = release("1.0.9", "ccccccc")
        for late in (release("1.0.8", "bbbbbbb"), release("1.0.9", "ddddddd")):
            with self.assertRaises(SystemExit):
                manifest.carry(late, out)
        self.assertEqual(manifest.carry(release("1.0.9", "ccccccc"), out)["targets"], out["targets"])

    def test_the_date_of_the_list_never_goes_back_or_stays(self):
        for theirs in ("2026-12-25T10:00:00Z", "2026-12-25T12:00:00Z"):
            before = release("1.0.7", "aaaaaaa", theirs, arm=OLD)
            after = manifest.carry(release("1.0.8", "bbbbbbb"), before)
            self.assertEqual(after["date"], theirs[:-2] + "1Z")
            self.assertEqual(after["targets"]["windows-x86_64"]["date"], "2026-12-25T10:00:00Z")


class Last(unittest.TestCase):
    def test_a_number_that_a_file_carries_already_is_not_given_again(self):
        there = release("1.0.9", "ccccccc")
        self.assertEqual(manifest.last(there, []), "1.0.9")
        self.assertEqual(manifest.last(there, ["manifest.json", "weavr-1.0.8-linux-x86_64.tar.gz"]), "1.0.9")
        self.assertEqual(manifest.last(there, ["weavr-1.0.10-windows-x86_64.zip"]), "1.0.10")


class Commands(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = pathlib.Path(folder.name)

    def run_it(self, *args, fine=True):
        done = subprocess.run([sys.executable, str(HERE / "manifest.py"), *map(str, args)],
                              capture_output=True, text=True, cwd=self.folder)
        self.assertEqual(done.returncode == 0, fine, done.stderr)
        return done.stdout

    def write(self, name, content):
        (self.folder / name).write_text(json.dumps(content), encoding="utf-8")
        return name

    def archives(self):
        programs = {"weavr-core": b"the service", "weavr": b"the program"}
        unix = self.folder / "weavr-1.0.8-macos-aarch64.tar.gz"
        with tarfile.open(unix, "w:gz") as packed:
            for name, content in programs.items():
                member = tarfile.TarInfo(name)
                member.size = len(content)
                packed.addfile(member, io.BytesIO(content))
        windows = self.folder / "weavr-1.0.8-windows-x86_64.zip"
        with zipfile.ZipFile(windows, "w") as packed:
            for name, content in programs.items():
                packed.writestr(name + ".exe", content)
        return programs, unix, windows

    def test_new_describes_the_archives(self):
        programs, unix, windows = self.archives()
        said = json.loads(self.run_it("new", "1.0.8", "bbbbbbb", windows, unix))
        self.assertEqual((said["version"], said["commit"]), ("1.0.8", "bbbbbbb"))
        self.assertRegex(said["date"], r"^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$")
        self.assertEqual(list(said["targets"]), [ARM, "windows-x86_64"])
        for file, target in ((unix, ARM), (windows, "windows-x86_64")):
            entry = said["targets"][target]
            self.assertEqual(entry["file"], file.name)
            self.assertEqual(entry["sha256"], hashlib.sha256(file.read_bytes()).hexdigest())
            self.assertEqual(entry["programs"], {n: hashlib.sha256(c).hexdigest() for n, c in programs.items()})
            self.assertEqual((entry["version"], entry["commit"], entry["date"]), ("1.0.8", "bbbbbbb", said["date"]))
            self.assertEqual(list(entry)[-1], "programs", "install.sh reads a system up to the first brace")

    def test_an_archive_of_no_known_system_is_an_error(self):
        (self.folder / "weavr-1.0.8.tar.gz").write_bytes(b"")
        self.run_it("new", "1.0.8", "bbbbbbb", "weavr-1.0.8.tar.gz", fine=False)

    def test_behind_says_which_release_to_build(self):
        self.assertEqual(self.run_it("behind", self.write("a", release("1.0.8", "bbbbbbb", arm=OLD))), "1.0.8 bbbbbbb\n")
        self.assertEqual(self.run_it("behind", self.write("a", release("1.0.8", "bbbbbbb", arm=NEW))), "")

    def test_add_and_carry_write_the_list_and_files_names_all_that_must_stay(self):
        there = self.write("there", release("1.0.8", "bbbbbbb", arm=OLD))
        one = self.write("one", Add.one)
        self.assertEqual(self.run_it("add", there, one), "added\n")
        self.assertEqual(json.loads((self.folder / there).read_text())["targets"][ARM], NEW)
        before = (self.folder / there).read_bytes()
        self.assertEqual(self.run_it("add", there, one), "")
        self.assertEqual((self.folder / there).read_bytes(), before)

        following = self.write("following", release("1.0.9", "ccccccc"))
        self.run_it("carry", following, there)
        self.assertEqual(json.loads((self.folder / following).read_text())["targets"][ARM], NEW)
        named = self.run_it("files", following, there).split()
        self.assertEqual(len(named), len(set(named)))
        self.assertEqual(set(named), {NEW["file"]} | {f"weavr-{v}-{t}.tar.gz" for v in ("1.0.8", "1.0.9")
                                                     for t in ("linux-x86_64", "macos-x86_64", "windows-x86_64")})

    def test_last_and_what_is_no_command(self):
        there = self.write("there", release("1.0.9", "ccccccc"))
        self.assertEqual(self.run_it("last", there, "weavr-1.0.10-linux-x86_64.tar.gz"), "1.0.10\n")
        self.run_it("lost", there, fine=False)
        self.run_it(fine=False)


if __name__ == "__main__":
    unittest.main()
