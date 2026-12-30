#!/usr/bin/env python3
"""Tests ci/release.py against a GitHub that lives in memory."""

import base64
import collections
import copy
import datetime
import hashlib
import io
import json
import os
import pathlib
import re
import shutil
import tarfile
import tempfile
import unittest
from unittest import mock

import manifest
import release

ARM = manifest.LATER
UNIX = ("linux-aarch64", "linux-x86_64", "macos-x86_64")
BOT, PERSON = "github-actions[bot]", "deniz"
SHOP = "example/shop"


def sha(content):
    return hashlib.sha256(content).hexdigest()


def source(core, command, day):
    """The files that say whether the two programs lock messages, and until which day they take others."""
    features = lambda on: f"[package]\nname = 'x'\n\n[features]\n{'default = ["lock-messages"]' if on else ''}\nlock-messages = []\n"
    said = f'Some("{day}")' if day else "None"
    return {"apps/core/Cargo.toml": features(core), "apps/weavr/Cargo.toml": features(command),
            "apps/core/src/talk/last_day.rs": f"/// The last day.\nconst LAST_DAY: Option<&str> = {said};\n"}


class GitHub:
    """What `gh` does for ci/release.py, with the errors GitHub gives. After every change it looks
    at what people can see: a list never names a file that is not there, and no build changes."""

    def __init__(self):
        self.commits, self.tags, self.releases, self.edits = {}, {}, {}, []
        self.last_id, self.latest, self.seen, self.calls = 0, None, {}, 0
        self.fail_at = self.fail_how = None
        self.slow = 0
        # What people's downloads are counted by: how often each file was fetched. And what GitHub shows no hash of.
        self.fetched, self.unhashed = collections.Counter(), set()
        # What the source of a commit says of messages that are locked: (whether each program does, the day).
        self.sources = {}

    # What the tests put there and look at.

    def add(self, tag, files, commit=None, draft=False, author=BOT):
        self.last_id = made = self.last_id + 1
        self.releases[made] = {"tag": tag, "draft": draft, "author": author, "title": f"weavr {tag[1:]}",
                               "prerelease": "-" in tag, "notes": "", "assets": {}}
        for name, content in files.items():
            self.attach(made, name, content)
        if commit:
            self.tags[tag] = commit
        self.look()
        return made

    def attach(self, release_id, name, content, state="uploaded"):
        assets = self.releases[release_id]["assets"]
        if any(asset["name"] == name for asset in assets.values()):
            raise SystemExit(f"gh: {name} already_exists (HTTP 422)")
        self.last_id += 1
        assets[self.last_id] = {"name": name, "content": content, "state": state}

    def out(self, tag):
        found = [r for r in self.releases.values() if r["tag"] == tag and not r["draft"]]
        assert len(found) < 2, f"{tag} is out twice"
        return found[0] if found else None

    def files(self, tag):
        return {a["name"]: a["content"] for a in self.out(tag)["assets"].values()}

    def look(self):
        for found in self.releases.values():
            if found["draft"]:
                continue
            tag = found["tag"]
            there = {a["name"]: a["content"] for a in found["assets"].values() if a["state"] == "uploaded"}
            assert tag in self.tags, f"{tag} is out without its tag"
            if "manifest.json" in there:
                for build in json.loads(there["manifest.json"])["targets"].values():
                    assert sha(there.get(build["file"], b"")) == build["sha256"], f"{tag}: {build['file']}"
            for line in there.get("SHA256SUMS", b"").decode().splitlines():
                hashed, name = line.split("  ")
                assert sha(there.get(name, b"")) == hashed, f"{tag}: {name} in SHA256SUMS"
            if tag != "edge":
                before = self.seen.setdefault(tag, {})
                for name, content in before.items():
                    assert there.get(name) == content, f"{tag}: {name} was replaced"
                before.update({n: c for n, c in there.items() if n.startswith("weavr-") and not n.endswith(".new")})

    # The commands.

    def __call__(self, *args):
        self.calls += 1
        failing = self.calls == self.fail_at
        if failing and self.fail_how == "before":
            raise SystemExit("gh: HTTP 502")
        if failing and self.fail_how == "half" and args[:2] in (("release", "create"), ("release", "upload")):
            self.half = True
        said = self.do(list(args))
        self.look()
        if failing:
            raise SystemExit("gh: the answer was lost")
        return said

    def do(self, args):
        kind = args.pop(0)
        if kind == "release":
            return getattr(self, args.pop(0))(args)
        assert kind == "api", kind
        method, path, jq, fields = "GET", None, None, {}
        while args:
            part = args.pop(0)
            if part == "--method":
                method = args.pop(0)
            elif part == "--jq":
                jq = args.pop(0)
            elif part in ("-f", "-F"):
                name, _, value = args.pop(0).partition("=")
                fields[name] = json.loads(value) if part == "-F" else value
            elif part != "--paginate":
                path = part
        assert path.startswith(f"repos/{SHOP}/"), path
        return self.api(method, path.split("/", 3)[3], jq, fields)

    def described(self, release_id):
        found = self.releases[release_id]
        late = self.slow > 0 and bool(found["assets"])
        self.slow -= late
        assets = [{"id": i, "name": a["name"], "state": a["state"],
                   "digest": "sha256:" + sha(a["content"])
                   if a["state"] == "uploaded" and not late and a["name"] not in self.unhashed else None}
                  for i, a in found["assets"].items()]
        return json.dumps({"id": release_id, "tag": found["tag"], "draft": found["draft"],
                           "author": found["author"], "assets": assets}) + "\n"

    def api(self, method, path, jq, fields):
        if (method, path) == ("GET", "releases?per_page=100"):
            assert jq == f".[] | {release.FIELDS}", jq
            return "".join(self.described(i) for i in sorted(self.releases, reverse=True))
        if method == "GET" and (found := re.fullmatch(r"releases/(\d+)", path)):
            assert jq == release.FIELDS, jq
            return self.described(int(found[1]))
        if method == "GET" and (found := re.fullmatch(r"releases/tags/(.+)", path)):
            assert jq == release.FIELDS, jq
            for number, one in self.releases.items():
                if one is self.out(found[1]):
                    return self.described(number)
            raise SystemExit("gh: Not Found (HTTP 404)")
        if method == "GET" and (found := re.fullmatch(r"contents/(.+)\?ref=(.+)", path)):
            assert jq == ".content", jq
            commit = self.tags.get(found[2], found[2])
            assert commit in self.commits, commit
            text = source(*self.sources.get(commit, (False, False, None)))[found[1]]
            return "\n".join(re.findall(".{1,60}", base64.b64encode(text.encode()).decode())) + "\n"
        if method == "GET" and (found := re.fullmatch(r"commits/tags/(.+)", path)):
            return self.tags[found[1]] + "\n"
        if method == "GET" and (found := re.fullmatch(r"commits/([0-9a-f]{7,40})", path)):
            return next(c for c in self.commits if c.startswith(found[1])) + "\n"
        if method == "GET" and (found := re.fullmatch(r"git/matching-refs/tags/(.+)", path)):
            return "".join(f"refs/tags/{t}\n" for t in self.tags if t.startswith(found[1]))
        if (method, path) == ("POST", "releases/generate-notes"):
            assert fields["previous_tag_name"] in self.tags and fields["target_commitish"] in self.commits
            return f"## What's Changed\n* since {fields['previous_tag_name']}\n"
        if (method, path) == ("POST", "git/refs"):
            tag = fields["ref"].removeprefix("refs/tags/")
            assert tag not in self.tags and fields["sha"] in self.commits
            self.tags[tag] = fields["sha"]
            return fields["ref"] + "\n"
        found = re.fullmatch(r"releases/(assets/)?(\d+)", path)
        assert found, (method, path)
        number = int(found[2])
        if found[1]:
            assets = next(r["assets"] for r in self.releases.values() if number in r["assets"])
            if method == "DELETE":
                del assets[number]
            else:
                assert method == "PATCH" and all(a["name"] != fields["name"] for a in assets.values())
                assets[number]["name"] = fields["name"]
            return ""
        if method == "DELETE":
            assert self.releases[number]["draft"], "a release that is out is never deleted"
            del self.releases[number]
            return ""
        assert method == "PATCH" and fields["draft"] is False, fields
        there = self.releases[number]
        assert not self.out(there["tag"]) and there["tag"] in self.tags, "GitHub would tag the tip of main"
        there["draft"] = False
        if fields["make_latest"] == "true":
            assert not there["prerelease"]
            self.latest = there["tag"]
        return ""

    def create(self, args):
        tag, files, options = args.pop(0), [], {}
        while args:
            part = args.pop(0)
            if part in ("--draft", "--prerelease"):
                options[part] = True
            elif part in ("--title", "--notes-file"):
                options[part] = args.pop(0)
            else:
                assert not part.startswith("-"), part
                files.append(pathlib.Path(part))
        assert options["--draft"]
        made = self.add(tag, {}, draft=True)
        self.releases[made].update(title=options["--title"], prerelease="--prerelease" in options,
                                   notes=pathlib.Path(options["--notes-file"]).read_text(encoding="utf-8"))
        for file in files[:2] if self.__dict__.pop("half", False) else files:
            self.attach(made, file.name, file.read_bytes())
        return "https://example.org/untagged\n"

    def upload(self, args):
        tag, file = args
        release_id = next(i for i, r in self.releases.items() if r["tag"] == tag and not r["draft"])
        content = pathlib.Path(file).read_bytes()
        half = self.__dict__.pop("half", False)
        self.attach(release_id, pathlib.Path(file).name, content[:3] if half else content, "starter" if half else "uploaded")
        return ""

    def download(self, args):
        tag, options = args[0], dict(zip(args[1::2], args[2::2]))
        there = {n: c for n, c in self.files(tag).items() if options.get("--pattern", n) == n} if self.out(tag) else {}
        if not there:
            raise SystemExit("gh: no assets match the file pattern")
        self.fetched.update((tag, name) for name in there)
        for name, content in there.items():
            with open(pathlib.Path(options["--dir"]) / name, "xb") as file:
                file.write(content)
        return ""


class Case(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = pathlib.Path(folder.name)
        self.github = GitHub()
        for patch in (mock.patch.object(release, "gh", lambda *args: self.github(*args)),
                      mock.patch.object(release.time, "sleep"), mock.patch.dict(os.environ, {"GH_REPO": SHOP}),
                      mock.patch("sys.stdout", io.StringIO())):
            patch.start()
            self.addCleanup(patch.stop)

    def commit(self, short):
        whole = short.ljust(40, "0")
        self.github.commits[whole] = True
        return whole

    def build(self, version, commit, targets=(*UNIX, "windows-x86_64"), made="first"):
        """The folder that the build leaves, with the list of ci/manifest.py."""
        self.commit(commit)
        folder = self.folder / f"{version}-{commit}-{made}"
        (folder / "files").mkdir(parents=True)
        listed = {}
        for target in targets:
            ending = "zip" if target.startswith("windows") else "tar.gz"
            file = f"weavr-{version}-{target}.{ending}"
            content = f"{file} {commit} {made}".encode()
            (folder / "files" / file).write_bytes(content)
            listed[target] = {"version": version, "commit": commit, "date": "2026-12-26T10:00:00Z", "file": file,
                              "sha256": sha(content), "programs": {"weavr-core": "1" * 64, "weavr": "2" * 64}}
        whole = {"version": version, "commit": commit, "date": "2026-12-26T10:00:00Z", "targets": dict(sorted(listed.items()))}
        (folder / "manifest.json").write_text(manifest.text(whole), encoding="utf-8", newline="\n")
        return folder


class Publish(Case):
    def test_a_release_holds_its_builds_and_both_lists(self):
        folder = self.build("1.0.37", "aaaaaaa")
        release.publish(folder)
        there = self.github.files("v1.0.37")
        builds = {file.name: file.read_bytes() for file in (folder / "files").iterdir()}
        self.assertEqual({n: there[n] for n in builds}, builds)
        self.assertEqual(set(there) - set(builds), {"SHA256SUMS", "manifest.json"})
        self.assertEqual(there["manifest.json"], (folder / "manifest.json").read_bytes())
        self.assertEqual(there["SHA256SUMS"].decode(), "".join(f"{sha(c)}  {n}\n" for n, c in sorted(builds.items())))
        self.assertEqual(self.github.tags["v1.0.37"], self.commit("aaaaaaa"))
        self.assertEqual(self.github.latest, "v1.0.37")
        self.assertEqual(self.github.out("v1.0.37")["title"], "weavr 1.0.37")

    def test_a_release_that_is_out_keeps_its_files(self):
        release.publish(self.build("1.0.37", "aaaaaaa"))
        before = copy.deepcopy(self.github.releases)
        release.publish(self.build("1.0.37", "aaaaaaa", made="again"))
        self.assertEqual(self.github.releases, before)

    def test_what_broke_off_anywhere_ends_whole_when_it_is_run_again(self):
        folder = self.build("1.0.37", "aaaaaaa")
        release.publish(folder)
        want, calls = self.github.files("v1.0.37"), self.github.calls
        self.assertGreater(calls, 5)
        for number in range(1, calls + 1):
            for how in ("before", "half", "after"):
                with self.subTest(call=number, how=how):
                    self.github = GitHub()
                    self.commit("aaaaaaa")
                    self.github.fail_at, self.github.fail_how = number, how
                    with self.assertRaises(SystemExit):
                        release.publish(folder)
                    release.publish(folder)
                    self.assertEqual(self.github.files("v1.0.37"), want)
                    self.assertEqual(self.github.latest, "v1.0.37")
                    self.assertEqual(len(self.github.releases), 1, "a draft was left")

    def test_nothing_is_fetched_only_to_compare_it(self):
        """The founder wants to know how often people download it, and GitHub counts us, too."""
        folder = self.build("1.0.37", "aaaaaaa")
        release.publish(folder)
        release.publish(folder)
        self.assertEqual(self.github.fetched, {})
        release.publish(self.build("1.0.37", "aaaaaaa", made="again"))
        self.assertEqual(self.github.fetched, {("v1.0.37", "manifest.json"): 1})

    def test_a_file_without_a_hash_is_an_error(self):
        folder = self.build("1.0.37", "aaaaaaa")
        for name in ("weavr-1.0.37-linux-x86_64.tar.gz", "SHA256SUMS", "manifest.json"):
            with self.subTest(name):
                self.github = GitHub()
                self.commit("aaaaaaa")
                self.github.unhashed.add(name)
                with self.assertRaises(SystemExit):
                    release.publish(folder)
                self.assertIsNone(self.github.out("v1.0.37"))
                self.github.unhashed.clear()
                release.publish(folder)
                self.github.unhashed.add(name)
                with self.assertRaisesRegex(SystemExit, re.escape(name)):
                    release.publish(folder)

    def test_a_hash_that_github_shows_a_moment_later_is_waited_for(self):
        self.github.slow = 2
        release.publish(self.build("1.0.37", "aaaaaaa"))
        self.assertTrue(self.github.out("v1.0.37"))

    def test_the_draft_of_a_person_is_left_alone(self):
        theirs = self.github.add("v1.0.37", {}, draft=True, author=PERSON)
        ours = self.github.add("v1.0.37", {"weavr-1.0.37-linux-x86_64.tar.gz": b"broken off"}, draft=True)
        other = self.github.add("v1.0.38", {}, draft=True)
        release.publish(self.build("1.0.37", "aaaaaaa"))
        self.assertTrue(self.github.out("v1.0.37"))
        self.assertIn(theirs, self.github.releases)
        self.assertIn(other, self.github.releases)
        self.assertNotIn(ours, self.github.releases)

    def test_a_tag_that_somebody_pushed_is_used_and_never_moved(self):
        self.github.tags["v1.1.0"] = self.commit("aaaaaaa")
        release.publish(self.build("1.1.0", "aaaaaaa"))
        self.assertTrue(self.github.out("v1.1.0"))

        self.github.tags["v1.2.0"] = self.commit("ccccccc")
        with self.assertRaisesRegex(SystemExit, "next number"):
            release.publish(self.build("1.2.0", "bbbbbbb"))
        self.assertIsNone(self.github.out("v1.2.0"), "it would have shown the source of another build")
        self.assertEqual(self.github.tags["v1.2.0"], self.commit("ccccccc"))

    def test_a_number_that_another_commit_has_is_an_error(self):
        """`edge` comes after this and must not offer anything else under that number."""
        release.publish(self.build("1.1.0", "aaaaaaa"))
        before = copy.deepcopy(self.github.releases)
        with self.assertRaisesRegex(SystemExit, "next number"):
            release.publish(self.build("1.1.0", "bbbbbbb"))
        self.assertEqual(self.github.releases, before)

    def test_installed_copies_find_every_system_by_its_name(self):
        """They ask for v<number>/SHA256SUMS and the line of weavr-<number>-<system>.<ending>."""
        release.publish(self.build("1.0.37", "aaaaaaa", (*UNIX, "windows-x86_64", ARM)))
        said = self.github.files("v1.0.37")["SHA256SUMS"].decode()
        for system, ending in ((ARM, "tar.gz"), *((unix, "tar.gz") for unix in UNIX), ("windows-x86_64", "zip")):
            self.assertRegex(said, rf"(?m)^[0-9a-f]{{64}}  weavr-1\.0\.37-{system}\.{ending}$")
        self.assertEqual(said.count("\n"), 5)

    def test_another_name_is_refused(self):
        folder = self.build("1.0.37", "aaaaaaa")
        listed = manifest.read(folder / "manifest.json")
        file = listed["targets"]["windows-x86_64"]["file"]
        listed["targets"]["windows-x86_64"]["file"] = "weavr-v1.0.37-windows-x86_64.zip"
        manifest.write(folder / "manifest.json", listed)
        (folder / "files" / file).rename(folder / "files" / "weavr-v1.0.37-windows-x86_64.zip")
        with self.assertRaisesRegex(SystemExit, "installed copies"):
            release.publish(folder)
        self.assertEqual(self.github.releases, {})

    def test_only_the_highest_number_is_the_latest(self):
        for version, commit in (("1.0.38", "bbbbbbb"), ("1.0.37", "aaaaaaa"), ("1.0.9", "ddddddd")):
            release.publish(self.build(version, commit))
            self.assertEqual(self.github.latest, "v1.0.38", "an older run came to its end later")
        release.publish(self.build("1.1.0-rc.1", "ccccccc"))
        self.assertTrue(self.github.out("v1.1.0-rc.1")["prerelease"])
        self.assertEqual(self.github.latest, "v1.0.38")
        release.publish(self.build("1.0.100", "eeeeeee"))
        self.assertEqual(self.github.latest, "v1.0.100")

    def test_files_that_are_not_those_of_the_list_are_refused(self):
        changed, more, less, mixed = (self.build("1.0.37", "aaaaaaa", made=made) for made in "abcd")
        file = "weavr-1.0.37-linux-x86_64.tar.gz"
        (changed / "files" / file).write_bytes(b"something else")
        (more / "files" / "notes.txt").write_bytes(b"")
        (less / "files" / file).unlink()
        listed = manifest.read(mixed / "manifest.json")
        listed["targets"]["linux-x86_64"]["version"] = "1.0.36"
        manifest.write(mixed / "manifest.json", listed)
        for folder in (changed, more, less, mixed):
            with self.assertRaises(SystemExit):
                release.publish(folder)
        self.assertEqual((self.github.releases, self.github.tags), ({}, {}))

    def test_a_release_that_somebody_made_by_hand_is_an_error(self):
        self.github.add("v1.1.0", {}, commit=self.commit("aaaaaaa"), author=PERSON)
        with self.assertRaisesRegex(SystemExit, "by hand"):
            release.publish(self.build("1.1.0", "aaaaaaa"))


class LastDay(Case):
    """conversation-10 3.5, AC-21: until which day a release takes messages that are not locked."""

    TODAY = datetime.date(2027, 1, 4)

    def setUp(self):
        super().setUp()
        patch = mock.patch.object(release, "today", lambda: self.TODAY)
        patch.start()
        self.addCleanup(patch.stop)

    def after(self, days):
        return (self.TODAY + datetime.timedelta(days)).isoformat()

    def goes_out(self, number, core=True, command=True, day=None):
        """A release of a source that says this; or why there is none."""
        short = f"{number:07x}"
        folder = self.build(f"1.0.{number}", short)
        self.github.sources[self.commit(short)] = (core, command, day)
        try:
            release.publish(folder)
        except SystemExit as why:
            self.assertIsNone(self.github.out(f"v1.0.{number}"), "nothing of it is out")
            self.assertNotIn(f"v1.0.{number}", self.github.tags)
            return str(why)
        return "out"

    def test_ac_21_the_first_release_leaves_at_least_ten_days(self):
        self.assertEqual(self.goes_out(61, False, False), "out")
        self.assertIn("9 days", self.goes_out(62, day=self.after(9)))
        self.assertIn("-3 days", self.goes_out(63, day=self.after(-3)))
        self.assertEqual(self.goes_out(64, day=self.after(10)), "out")

    def test_ac_21_the_first_release_leaves_at_most_three_weeks(self):
        self.assertIn("22 days", self.goes_out(61, day=self.after(22)))
        self.assertIn("month and the year", self.goes_out(62, day=self.after(14 + 730)))
        self.assertEqual(self.goes_out(63, day=self.after(21)), "out")

    def test_ac_21_the_day_stands_once_in_its_file(self):
        good = f'const LAST_DAY: Option<&str> = Some("{self.after(14)}");\n'
        for more in ("// const LAST_DAY: a day\n", f"/*\n{good}*/\n", good, "pub const  LAST_DAY: u8 = 1;\n"):
            files = source(True, True, self.after(14))
            files[release.DAY_IN] = more + good
            with self.assertRaisesRegex(SystemExit, "stands 2 times"):
                release.last_day(files.__getitem__)
        files[release.DAY_IN] = "// nothing\n"
        with self.assertRaisesRegex(SystemExit, "stands 0 times"):
            release.last_day(files.__getitem__)

    def test_ac_21_a_release_without_a_day_is_refused(self):
        self.assertIn("no last day", self.goes_out(61))
        self.assertIn("no last day", self.goes_out(62, day="soon"))
        self.assertIn("no last day", self.goes_out(63, day="2027-02-30"))
        self.goes_out(64, day=self.after(14))
        self.assertIn("no last day", self.goes_out(65))

    def test_ac_21_a_later_release_has_no_later_day(self):
        self.goes_out(61, day=self.after(14))
        self.assertIn("later than", self.goes_out(62, day=self.after(15)))
        # The same one, an earlier one, and one that is over by now.
        self.assertEqual(self.goes_out(63, day=self.after(14)), "out")
        self.assertEqual(self.goes_out(64, day=self.after(3)), "out")
        self.assertIn("later than", self.goes_out(65, day=self.after(14)))
        self.TODAY = self.TODAY + datetime.timedelta(30)
        self.assertEqual(self.goes_out(66, day=self.after(-27)), "out")

    def test_ac_21_a_day_does_not_become_one_that_is_over(self):
        self.goes_out(61, day=self.after(14))
        for number, day in ((67, -1), (68, 14 - 365)):
            self.assertIn("over already", self.goes_out(number, day=self.after(day)))
        # Today is still part of it.
        self.assertEqual(self.goes_out(63, day=self.after(0)), "out")
        self.TODAY = self.TODAY + datetime.timedelta(5)
        self.assertIn("stays as it is", self.goes_out(64, day=self.after(-6)))
        self.assertIn("later than", self.goes_out(65, day=self.after(0)))
        self.assertEqual(self.goes_out(66, day=self.after(-5)), "out")

    def test_a_release_that_locks_messages_is_followed_by_no_other_kind(self):
        self.goes_out(61, day=self.after(14))
        self.assertIn("does not lock", self.goes_out(62, False, False))
        for one in (True, False):
            self.assertIn("only one of the two", self.goes_out(63 + one, one, not one, self.after(14)))

    def test_a_change_is_compared_with_the_newest_release_before_it_is_merged(self):
        self.goes_out(61, False, False)
        here = lambda *said: mock.patch.object(release, "here", source(*said).__getitem__)
        with here(False, False, None):
            release.main("day")
        with here(True, True, self.after(9)), self.assertRaisesRegex(SystemExit, "9 days"):
            release.main("day")
        with here(True, True, None), self.assertRaisesRegex(SystemExit, "no last day"):
            release.main("day")
        with here(True, True, self.after(14)):
            release.main("day")

    def test_the_source_of_this_repository_can_be_read(self):
        for path in source(True, True, None):
            self.assertTrue(release.here(path), path)


class Out(Case):
    def test_only_a_release_with_its_list_is_out(self):
        self.assertFalse(release.is_out("1.0.37"))
        self.github.add("v1.0.37", {"manifest.json": b'{"targets": {}}'}, draft=True)
        self.github.add("v1.0.3", {}, commit=self.commit("bbbbbbb"), author=PERSON)
        self.assertFalse(release.is_out("1.0.37"))
        self.assertFalse(release.is_out("1.0.3"), "made by hand, without builds")
        release.publish(self.build("1.0.37", "aaaaaaa"))
        self.assertTrue(release.is_out("1.0.37"))

    def test_an_answer_that_did_not_come_is_not_a_no(self):
        self.github.fail_at, self.github.fail_how = 1, "before"
        with self.assertRaises(SystemExit):
            release.is_out("1.0.37")


class Notes(Case):
    def notes(self, version, commit="aaaaaaa"):
        release.publish(self.build(version, commit))
        return self.github.out(f"v{version}")["notes"]

    def test_they_say_what_it_is_and_how_to_install_and_check_it(self):
        notes = self.notes("1.0.37")
        for part in ("aaaaaaa", "irm https://weavr.dev/install.ps1 | iex", "https://weavr.dev/install.sh | WEAVR_VERSION=1.0.37 sh",
                     "sha256sum --check --ignore-missing SHA256SUMS", "Get-FileHash", "not signed", "Apple silicon",
                     f"gh attestation verify <file> --repo {SHOP}", "not a Windows signature"):
            self.assertIn(part, notes)
        self.assertNotIn("\n ", notes, "an indented line is shown as code")

    def test_the_first_one_says_that_there_is_none_before(self):
        self.github.add("edge", {}, commit=self.commit("ddddddd"), author=PERSON)
        notes = self.notes("1.0.37")
        self.assertIn("first release", notes)
        self.assertNotIn("edge", notes)
        self.assertNotIn("* since", notes)

    def test_changes_are_counted_from_the_numbered_release_before(self):
        """By its number, not by its date, never from `edge` and never from one with a suffix."""
        self.github.add("edge", {}, commit=self.commit("ddddddd"), author=PERSON)
        self.notes("1.0.9", "1111111")
        self.notes("1.0.10", "2222222")
        self.notes("1.1.0", "3333333")
        self.github.add("v1.0.12", {}, draft=True)
        self.assertIn("* since v1.0.10\n", self.notes("1.0.11", "4444444"))
        self.assertIn("* since v1.1.0\n", self.notes("1.2.0-rc.1", "5555555"))
        self.assertIn("* since v1.1.0\n", self.notes("1.2.0", "6666666"))


class Take(Case):
    def out(self, made=None):
        """The folder of the job, with what the run built, or empty."""
        folder = pathlib.Path(tempfile.mkdtemp(dir=self.folder)) / "out"
        if made:
            shutil.copytree(made, folder)
        return folder

    def taken(self, folder, first):
        for name in ("manifest.json", *(f"files/{file.name}" for file in (first / "files").iterdir())):
            self.assertEqual((folder / name).read_bytes(), (first / name).read_bytes(), name)
        self.assertEqual(len(list((folder / "files").iterdir())), 5)

    def test_edge_gets_what_this_run_built_without_fetching_it(self):
        first = self.build("1.1.0", "aaaaaaa", (*UNIX, "windows-x86_64", ARM))
        release.publish(first)
        folder = self.out(first)
        release.take("1.1.0", folder)
        self.taken(folder, first)
        self.assertEqual(self.github.fetched, {})

    def test_edge_gets_the_very_files_of_the_release(self):
        """Also when the run of a tag with this number was quicker than that of main, and without an artifact."""
        first = self.build("1.1.0", "aaaaaaa", (*UNIX, "windows-x86_64", ARM), made="the run of the tag")
        ours = self.build("1.1.0", "aaaaaaa", made="the run of main")
        release.publish(first)
        release.publish(ours)
        for made in (ours, None):
            with self.subTest(made):
                self.github.fetched.clear()
                folder = self.out(made)
                release.take("1.1.0", folder)
                self.taken(folder, first)
                self.assertEqual(max(self.github.fetched.values()), 1)
                self.assertNotIn(("v1.1.0", "SHA256SUMS"), self.github.fetched)

    def test_only_what_differs_is_fetched(self):
        first = self.build("1.1.0", "aaaaaaa")
        release.publish(first)
        folder = self.out(first)
        (folder / "files" / "weavr-1.1.0-linux-x86_64.tar.gz").write_bytes(b"broken off")
        (folder / "files" / "weavr-1.1.0-macos-x86_64.tar.gz").unlink()
        (folder / "files" / "left-over").write_bytes(b"")
        release.take("1.1.0", folder)
        self.assertEqual({f.name: f.read_bytes() for f in (folder / "files").iterdir()},
                         {f.name: f.read_bytes() for f in (first / "files").iterdir()})
        self.assertEqual(self.github.fetched, {("v1.1.0", "weavr-1.1.0-linux-x86_64.tar.gz"): 1,
                                               ("v1.1.0", "weavr-1.1.0-macos-x86_64.tar.gz"): 1})

    def test_the_build_of_one_system(self):
        first = self.build("1.1.0", "aaaaaaa", (*UNIX, "windows-x86_64", ARM))
        release.publish(first)
        name = f"weavr-1.1.0-{ARM}.tar.gz"
        for content, fetched in ((None, 1), (b"of another run", 1), ((first / "files" / name).read_bytes(), 0)):
            with self.subTest(content):
                self.github.fetched.clear()
                folder = self.out()
                if content:
                    (folder / "files").mkdir(parents=True)
                    (folder / "files" / name).write_bytes(content)
                release.take("1.1.0", folder, ARM)
                self.assertEqual({f.name: f.read_bytes() for f in (folder / "files").iterdir()},
                                 {name: (first / "files" / name).read_bytes()})
                self.assertEqual(self.github.fetched.pop(("v1.1.0", "manifest.json")), 1)
                self.assertEqual(sum(self.github.fetched.values()), fetched)
        release.publish(self.build("1.1.1", "aaaaaaa"))
        with self.assertRaisesRegex(SystemExit, ARM):
            release.take("1.1.1", self.out(), ARM)

    def test_a_release_that_is_not_there_or_not_whole_gives_nothing(self):
        first = self.build("1.0.37", "aaaaaaa")
        with self.assertRaises(SystemExit):
            release.take("1.0.37", self.out(first))
        release.publish(first)
        self.github.look = lambda: None
        there = self.github.out("v1.0.37")["assets"]
        kept = copy.deepcopy(there)
        for name in ("weavr-1.0.37-windows-x86_64.zip", "SHA256SUMS", "manifest.json"):
            for how in ("other", "away", "without a hash"):
                with self.subTest(name, how=how):
                    number = next(i for i, asset in there.items() if asset["name"] == name)
                    if how == "other":
                        there[number]["content"] = there[number]["content"].replace(b"1.0.37", b"1.0.36")
                    elif how == "away":
                        del there[number]
                    else:
                        self.github.unhashed.add(name)
                    for folder in (self.out(first), self.out()):
                        with self.assertRaises(SystemExit):
                            release.take("1.0.37", folder)
                    self.github.unhashed.clear()
                    there.clear()
                    there.update(copy.deepcopy(kept))
        release.take("1.0.37", self.out(first))

    def test_a_download_is_compared_with_the_list(self):
        first = self.build("1.0.37", "aaaaaaa")
        release.publish(first)
        real = self.github.download

        def broken(args):
            real(args)
            for file in pathlib.Path(args[args.index("--dir") + 1]).iterdir():
                file.write_bytes(file.read_bytes() + b"\n")

        self.github.download = broken
        with self.assertRaisesRegex(SystemExit, "manifest.json"):
            release.take("1.0.37", self.out())
        folder = self.out(first)
        (folder / "files" / "weavr-1.0.37-linux-x86_64.tar.gz").unlink()
        with self.assertRaisesRegex(SystemExit, "linux-x86_64"):
            release.take("1.0.37", folder)


class Later(Case):
    file = f"weavr-1.0.37-{ARM}.tar.gz"

    def setUp(self):
        super().setUp()
        self.one = self.build("1.0.37", "aaaaaaa")
        self.archives = {made: self.archive(made) for made in ("first", "second")}

    def archive(self, made):
        folder = self.folder / f"apple-{made}"
        folder.mkdir()
        with tarfile.open(folder / self.file, "w:gz") as packed:
            for name in ("weavr-core", "weavr"):
                member = tarfile.TarInfo(name)
                member.size = len(made)
                packed.addfile(member, io.BytesIO(made.encode()))
        return folder / self.file

    def start(self):
        self.github = GitHub()
        self.commit("aaaaaaa")
        release.publish(self.one)
        self.github.calls = 0

    def later(self, made="first", version="1.0.37", commit="aaaaaaa"):
        release.later(version, commit, self.archives[made])

    def test_its_build_comes_in_and_no_other_line_changes(self):
        self.start()
        before = self.github.files("v1.0.37")
        self.later()
        there, content = self.github.files("v1.0.37"), self.archives["first"].read_bytes()
        self.assertEqual(there[self.file], content)
        self.assertEqual(set(there) - set(before), {self.file})
        lines = there["SHA256SUMS"].decode().splitlines()
        lines.remove(f"{sha(content)}  {self.file}")
        self.assertEqual(lines, before["SHA256SUMS"].decode().splitlines())
        listed = json.loads(there["manifest.json"])
        build = listed["targets"].pop(ARM)
        self.assertEqual((build["version"], build["commit"], build["sha256"]), ("1.0.37", "aaaaaaa", sha(content)))
        self.assertEqual(listed, manifest.read(self.one / "manifest.json"), "the date of the list, too")

    def test_what_broke_off_anywhere_ends_whole_with_one_build(self):
        """The next hour comes with another build. Once the first was to be seen, it stays."""
        self.start()
        self.later()
        want, calls = self.github.files("v1.0.37"), self.github.calls
        self.assertGreater(calls, 10)
        for number in range(1, calls + 1):
            for how in ("before", "half", "after"):
                for made in ("first", "second"):
                    with self.subTest(call=number, how=how, then=made):
                        self.start()
                        self.github.fail_at, self.github.fail_how = number, how
                        with self.assertRaises(SystemExit):
                            self.later()
                        self.later(made)
                        there = self.github.files("v1.0.37")
                        self.assertEqual(set(there), set(want))
                        self.assertIn(f"{sha(there[self.file])}  {self.file}\n", there["SHA256SUMS"].decode())
                        self.assertIn(ARM, json.loads(there["manifest.json"])["targets"])
                        self.assertIn(there[self.file], [self.archives[m].read_bytes() for m in ("first", made)])

    def test_only_the_list_is_fetched(self):
        """Not SHA256SUMS either: it is what installed copies ask for."""
        self.start()
        self.later()
        self.later("second")
        self.assertEqual(self.github.fetched, {("v1.0.37", "manifest.json"): 2})

    def test_what_broke_off_is_ended_without_a_new_build(self):
        """Without SHA256SUMS nobody is updated, on no system, and a machine for a build can take hours."""
        self.start()
        self.later()
        calls = self.github.calls
        for number in range(1, calls + 1):
            for how in ("before", "half", "after"):
                with self.subTest(call=number, how=how):
                    self.start()
                    self.github.fail_at, self.github.fail_how = number, how
                    with self.assertRaises(SystemExit):
                        self.later()
                    left = {a["name"] for a in self.github.out("v1.0.37")["assets"].values() if a["state"] == "uploaded"}
                    came = self.file in left or "manifest.json.new" in left
                    release.publish(self.build("1.0.38", "bbbbbbb", made=f"{number}-{how}"))
                    release.mend()
                    there = self.github.files("v1.0.37")
                    self.assertEqual({n for n in there if not n.startswith("weavr-")}, {"SHA256SUMS", "manifest.json"})
                    self.assertEqual((ARM in release.whole("v1.0.37")["targets"], self.file in there), (came, came))
                    before = copy.deepcopy(self.github.releases)
                    release.mend()
                    self.assertEqual(self.github.releases, before)

    def test_a_build_that_is_there_stays(self):
        self.start()
        self.later()
        before = copy.deepcopy(self.github.releases)
        self.later("second")
        self.assertEqual(self.github.releases, before)

    def test_a_line_that_is_missing_is_not_passed_over(self):
        self.start()
        before = self.github.files("v1.0.37")["SHA256SUMS"]
        self.later()
        next(a for a in self.github.out("v1.0.37")["assets"].values() if a["name"] == "SHA256SUMS")["content"] = before
        with self.assertRaisesRegex(SystemExit, "SHA256SUMS"):
            self.later()

    def test_what_cannot_come_in_is_an_error(self):
        """Not a word in the log only: without it the update for these Macs never comes."""
        with self.assertRaisesRegex(SystemExit, "no release v1.0.37"):
            self.later()
        self.start()
        with self.assertRaises(SystemExit):
            self.later(commit="bbbbbbb")
        wrong = self.archives["first"].rename(self.folder / f"weavr-v1.0.37-{ARM}.tar.gz")
        with self.assertRaisesRegex(SystemExit, "installed copies"):
            release.later("1.0.37", "aaaaaaa", wrong)
        self.assertNotIn(self.file, self.github.files("v1.0.37"))


if __name__ == "__main__":
    unittest.main()
