#!/usr/bin/env python3
"""The release with a number, v1.0.37: every build of main gets one, and it stays.

    python3 ci/release.py out <version>              prints its tag if that release is out
    python3 ci/release.py publish <folder>           makes the release of the builds in it
    python3 ci/release.py take <version> <folder> [<system>]
                                                     makes the folder hold what that release holds,
                                                     or its build for one system
    python3 ci/release.py later <version> <commit> <archive>
                                                     adds the build for Apple silicon to it
    python3 ci/release.py mend                       ends what `later` began before it broke off
    python3 ci/release.py day                        says whether this source could follow the newest
                                                     release, by its last day (conversation-10 3.5)

A folder holds the builds in files/ and their list, manifest.json (ci/manifest.py). Needs `gh`,
signed in, and the repository in GH_REPO.

A release begins as a draft, which nobody sees, and comes out when GitHub holds every file of it. So
one that is out is whole, and what broke off is made anew.

Nothing is downloaded only to compare it: GitHub names the SHA-256 of every file it holds, and it
counts our downloads with those of people. A file without that is an error.

INSTALLED COPIES DEPEND ON THIS. From the version with update-3 on, one installs an update only if
v<number>/SHA256SUMS here has a line for weavr-<number>-<system>.zip or .tar.gz with the SHA-256 that
weavr.dev names. So:
 - the names of tags and files stay as they are: with others, no copy out there is updated again;
 - one number has one build for each system. It is never replaced. weavr.dev takes its versions from
   here, and `edge` gets its files from here. Two builds would look like an attack.
"""

import base64
import datetime
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import time
import tomllib

import manifest

LIST, SUMS = "manifest.json", "SHA256SUMS"
# The end of a name until the file is whole and takes the place of the one before.
NEW = ".new"
# Whose releases the workflows make. A draft of a person is not touched.
WORKFLOW = "github-actions[bot]"
# Both programs of a release lock messages, or none does. And where the source says until which day it
# takes messages that are not locked.
LOCKS, PROGRAMS = "lock-messages", ("apps/core/Cargo.toml", "apps/weavr/Cargo.toml")
DAY_IN = "apps/core/src/talk/last_day.rs"
# The first release that locks them leaves people so many days to update: two weeks, or some fewer where
# it was late. More would be a wrong month or year.
DAYS_LEFT, DAYS_MOST = 10, 21
FIELDS = ("{id, tag: .tag_name, draft, author: .author.login, "
          "assets: [.assets[] | {id, name, state, digest}]} | @json")


def gh(*args):
    done = subprocess.run(["gh", *args], capture_output=True, text=True, encoding="utf-8")
    if done.returncode:
        sys.exit(f"gh {' '.join(args[:4])}: {done.stderr.strip()}")
    return done.stdout


def api(path, jq=None, method="GET", **fields):
    given = []
    for name, value in fields.items():
        given += ["-F", f"{name}=false"] if value is False else ["-f", f"{name}={value}"]
    shown = ["--jq", jq] if jq else []
    return gh("api", "--method", method, f"repos/{os.environ['GH_REPO']}/{path}", *given, *shown).strip()


def releases():
    said = gh("api", "--paginate", f"repos/{os.environ['GH_REPO']}/releases?per_page=100", "--jq", f".[] | {FIELDS}")
    return [json.loads(line) for line in said.splitlines()]


def reread(release):
    return json.loads(api(f"releases/{release['id']}", FIELDS))


def seen(look):
    """What GitHub was sent, once it shows that it holds exactly that."""
    for wait in (0, 5, 15, 45):
        time.sleep(wait)
        for found in look():
            return found
    sys.exit("GitHub does not hold what it was sent: run this again")


def published(tag, there):
    return next((r for r in there if r["tag"] == tag and not r["draft"]), None)


def drafts(tag, there):
    return [r for r in there if r["tag"] == tag and r["draft"] and r["author"] == WORKFLOW]


def names(release):
    return {asset["name"] for asset in release["assets"]}


def today():
    return datetime.datetime.now(datetime.timezone.utc).date()


def here(path):
    """A file of the source that this program lies in."""
    return (pathlib.Path(__file__).parent.parent / path).read_text(encoding="utf-8")


def there_at(ref):
    """The files of a commit or a tag."""
    return lambda path: base64.b64decode(api(f"contents/{path}?ref={ref}", ".content")).decode()


def last_day(read):
    """Until which day the source behind `read` takes messages that are not locked. None: it locks none."""
    locks = [LOCKS in tomllib.loads(read(path)).get("features", {}).get("default", []) for path in PROGRAMS]
    if not any(locks):
        return None
    if not all(locks):
        sys.exit(f"only one of the two programs is built with {LOCKS}: {' and '.join(PROGRAMS)} have to agree")
    text = read(DAY_IN)
    # Also one in a comment counts: nobody has to find out which of two is built.
    lines = len(re.findall(r"\bconst\s+LAST_DAY\b", text))
    if lines != 1:
        sys.exit(f"LAST_DAY stands {lines} times in {DAY_IN}, and has to stand there once")
    said = re.search(r'^const LAST_DAY: Option<&str> = Some\("(\d{4}-\d\d-\d\d)"\);', text, re.MULTILINE)
    try:
        return datetime.date.fromisoformat(said[1])
    except (TypeError, ValueError):
        sys.exit(f"this source locks messages and has no last day: LAST_DAY in {DAY_IN} has to be the planned day of "
                 'the first release and fourteen days, as Some("2027-01-31")')


def check_day(read, previous):
    """AC-21. A release must not take from people the days they were told, nor give a server that holds
    releases back more of them."""
    day, before = last_day(read), last_day(there_at(previous)) if previous else None
    if day is None:
        if before:
            sys.exit(f"{previous} locks messages and this source does not lock them: whoever has it could read nothing "
                     "that others write. A fault is repaired in a version that goes on locking")
    elif before is None:
        left = (day - today()).days
        if left < DAYS_LEFT:
            sys.exit(f"the first release that locks messages would leave {left} days until {day}, and has to leave "
                     f"{DAYS_LEFT}: write a new day into {DAY_IN}")
        if left > DAYS_MOST:
            sys.exit(f"the first release that locks messages would leave {left} days until {day}, and may leave "
                     f"{DAYS_MOST}: no later release can take that back. Look at the month and the year in {DAY_IN}")
    elif day > before:
        sys.exit(f"the last day {day} is later than that of {previous}, {before}: it can only stay or come earlier")
    elif day < before < today():
        sys.exit(f"the last day of {previous}, {before}, is over, so it stays as it is and does not become {day}")
    elif day < before and day < today():
        sys.exit(f"the last day {day} is over already: it would end at once for whoever updates, and for good. "
                 f"That of {previous} is {before}")
    return day


def is_out(version):
    release = published(f"v{version}", releases())
    # While a list is replaced it is there under its new name only.
    return bool(release and names(release) & {LIST, LIST + NEW})


def name_of(version, target):
    return f"weavr-{version}-{target}.{'zip' if target.startswith('windows-') else 'tar.gz'}"


def check_name(version, target, file):
    if file != name_of(version, target):
        sys.exit(f"installed copies look for {name_of(version, target)}, not for {file}")


def number(version):
    """Of a version with a suffix (1.1.0-rc.1) the number it leads to."""
    return manifest.number(version.split("-")[0])


def numbered(there):
    return {number(r["tag"][1:]): r["tag"] for r in there
            if not r["draft"] and re.fullmatch(r"v\d+\.\d+\.\d+", r["tag"])}


def before(version, there):
    """The tag of the numbered release before this one, by number: a repeated run comes late."""
    lower = {n: tag for n, tag in numbered(there).items() if n < number(version)}
    return lower[max(lower)] if lower else None


def is_latest(version, there):
    return "-" not in version and all(n < number(version) for n in numbered(there))


def hash_of(what):
    """Of a file or its content, as GitHub shows it."""
    return f"sha256:{manifest.hash_of(what if isinstance(what, bytes) else what.read_bytes())}"


def sums(listed):
    """As sha256sum writes and reads it."""
    builds = sorted(listed["targets"].values(), key=lambda build: build["file"])
    return "".join(f"{build['sha256']}  {build['file']}\n" for build in builds)


def write_lists(folder, listed):
    (folder / SUMS).write_text(sums(listed), encoding="utf-8", newline="\n")
    manifest.write(folder / LIST, listed)


def notes(listed, commit, changes):
    version, page = listed["version"], f"https://github.com/{os.environ['GH_REPO']}"
    return f"""\
The `weavr` command and its local service for Windows, Linux and macOS, built from [{listed['commit']}]({page}/commit/{commit}).

## Install

Windows, in PowerShell:

```powershell
$env:WEAVR_VERSION = "{version}"; irm https://weavr.dev/install.ps1 | iex
```

Linux:

```sh
curl -fsSL https://weavr.dev/install.sh | WEAVR_VERSION={version} sh
```

Without `WEAVR_VERSION` you get the newest version. weavr.dev offers a version within a few hours of this page. An installed Weavr goes on to newer versions by itself; `weavr update --off` ends that.

For macOS, take an archive from this page and keep `weavr` and `weavr-core` in one folder. The build for Macs with Apple silicon comes later than the others, and not at all if a newer release was quicker: if it is missing here, take a newer one.

## Check a download

The installers do this by themselves. For a file from this page, `SHA256SUMS` holds the SHA-256 of each build:

- Linux: `sha256sum --check --ignore-missing SHA256SUMS`
- macOS: `shasum -a 256 --check --ignore-missing SHA256SUMS`
- Windows: compare its line with what `Get-FileHash <file>` prints

With the [GitHub CLI](https://cli.github.com) you can also check who built it:

```sh
gh attestation verify <file> --repo {os.environ['GH_REPO']}
```

This proves where the file was built, by the workflow of this repository, and is not a Windows signature. The programs for Windows are not signed, so Windows may ask before it starts one.

{changes}
"""


def changes(tag, commit, previous):
    if not previous:
        return ("## What's Changed\n\nThis is the first release with a number that stays, so there is none before it to "
                f"compare it with. [All commits up to it](https://github.com/{os.environ['GH_REPO']}/commits/{tag})")
    return api("releases/generate-notes", ".body", "POST", tag_name=tag, target_commitish=commit,
               previous_tag_name=previous)


def commit_of(tag):
    """The commit that a tag names, also one with a message of its own; None without that tag."""
    if f"refs/tags/{tag}" not in api(f"git/matching-refs/tags/{tag}", ".[].ref").splitlines():
        return None
    return api(f"commits/tags/{tag}", ".sha")


def builds_in(folder, listed):
    """The builds, if they are those of the list and nothing else."""
    files = {file.name: file for file in (folder / "files").iterdir()}
    wanted = {build["file"]: f"sha256:{build['sha256']}" for build in listed["targets"].values()}
    if {name: hash_of(file) for name, file in files.items()} != wanted:
        sys.exit(f"{folder} does not hold the builds that its list names")
    for target, build in listed["targets"].items():
        check_name(listed["version"], target, build["file"])
        if (build["version"], build["commit"]) != (listed["version"], listed["commit"]):
            sys.exit(f"the list of {listed['version']} names a build of another release")
    return [files[name] for name in sorted(files)]


def download(tag, name, folder, want):
    """A file of a release that is out, if it has the hash that is wanted."""
    if not want:
        sys.exit(f"{tag} holds no {name}, or GitHub shows no hash of it")
    gh("release", "download", tag, "--pattern", name, "--dir", str(folder))
    if hash_of(folder / name) != want:
        sys.exit(f"{name} came from {tag} with another content than GitHub names")
    return folder / name


def whole(tag, ours=None):
    """The list of a release that is out, if it holds what that names. `ours` is the list it should
    have: if it has, not even that is downloaded."""
    release = json.loads(api(f"releases/tags/{tag}", FIELDS))
    there = {asset["name"]: asset["digest"] for asset in release["assets"]}
    if ours and there.get(LIST) == hash_of(manifest.text(ours).encode()):
        listed = ours
    else:
        with tempfile.TemporaryDirectory() as folder:
            listed = manifest.read(download(tag, LIST, pathlib.Path(folder), there.get(LIST)))
    want = {build["file"]: f"sha256:{build['sha256']}" for build in listed["targets"].values()}
    want[SUMS] = hash_of(sums(listed).encode())
    for name, one in want.items():
        if there.get(name) != one:
            sys.exit(f"{tag} does not hold {name} as {LIST} names it: that is {one}, GitHub shows {there.get(name)}")
    return listed


def take(version, folder, system=None):
    """What the run built is in the folder already, as an artifact. It is kept only where it is what
    the release holds: the run of a tag can have been quicker with this number."""
    tag, ours, files = f"v{version}", folder / LIST, folder / "files"
    listed = whole(tag, manifest.read(ours) if ours.exists() else None)
    builds = [build for target, build in listed["targets"].items() if system in (None, target)]
    if not builds:
        sys.exit(f"{tag} holds no build for {system}")
    files.mkdir(parents=True, exist_ok=True)
    wanted = {build["file"]: f"sha256:{build['sha256']}" for build in builds}
    for file in list(files.iterdir()):
        if hash_of(file) != wanted.get(file.name):
            file.unlink()
    for name, want in wanted.items():
        if not (files / name).exists():
            print(f"{name} comes from {tag}")
            download(tag, name, files, want)
    manifest.write(ours, listed)
    print(f"{folder} holds {len(builds)} of the {len(listed['targets'])} builds of {tag}")


def taken(tag, theirs, ours):
    return (f"the tag {tag} names {theirs}, not {ours}, which was built. Run all jobs again, not the failed ones "
            "only: then this commit gets the next number")


def publish(folder):
    listed = manifest.read(folder / LIST)
    builds = builds_in(folder, listed)
    version, there = listed["version"], releases()
    tag = f"v{version}"
    release = published(tag, there)
    if release:
        if LIST not in names(release):
            sys.exit(f"{tag} is out without {LIST}. If it was made by hand, delete that release, not its tag, and run this again")
        theirs = whole(tag, listed)
        if theirs["commit"] != listed["commit"]:
            sys.exit(taken(tag, theirs["commit"], listed["commit"]))
        print(f"{tag} is out already and stays as it is")
        return
    commit = api(f"commits/{listed['commit']}", ".sha")
    tagged = commit_of(tag)
    if tagged not in (None, commit):
        sys.exit(taken(tag, tagged[:7], listed["commit"]))
    check_day(there_at(commit), before(version, there))
    for left in drafts(tag, there):
        api(f"releases/{left['id']}", method="DELETE")
    with tempfile.TemporaryDirectory() as made:
        made = pathlib.Path(made)
        write_lists(made, listed)
        text = made / "notes.md"
        text.write_text(notes(listed, commit, changes(tag, commit, before(version, there))), encoding="utf-8", newline="\n")
        files = [*builds, made / SUMS, made / LIST]
        gh("release", "create", tag, *map(str, files), "--draft", "--title", f"weavr {version}",
           "--notes-file", str(text), *(["--prerelease"] if "-" in version else []))
        want = {file.name: hash_of(file) for file in files}
    draft = seen(lambda: (r for r in drafts(tag, releases()) if {a["name"]: a["digest"] for a in r["assets"]} == want))
    # The tag comes first and by itself. Making it by publishing is refused when main has changed a
    # workflow since this commit, and a tag made here starts no run.
    if not tagged:
        api("git/refs", ".ref", "POST", ref=f"refs/tags/{tag}", sha=commit)
    api(f"releases/{draft['id']}", ".html_url", "PATCH", draft=False,
        make_latest="true" if is_latest(version, there) else "false")
    whole(tag, listed)
    print(f"{tag} is out")


def stage(release, file):
    """Sends a file to a release that is out, under a name that nobody looks for."""
    want, sent = hash_of(file), file.rename(file.with_name(file.name + NEW))
    gh("release", "upload", release["tag"], str(sent))
    seen(lambda: (a for a in reread(release)["assets"] if (a["name"], a["digest"]) == (sent.name, want)))


def settle(release):
    """Puts what `stage` sent in its place: the build first, then the lists that name it. The list of
    the release is sent last. With it all is there, and what broke off after that is ended; without
    it nothing was changed yet, and what was sent is taken away."""
    release = reread(release)
    there = {asset["name"]: asset["id"] for asset in release["assets"]}
    sent = {a["name"].removesuffix(NEW): a for a in release["assets"] if a["name"].endswith(NEW)}
    all_there = LIST in sent and sent[LIST]["state"] == "uploaded"
    for name in sorted(sent, key=lambda name: (name == LIST, name == SUMS)):
        if not all_there:
            api(f"releases/assets/{sent[name]['id']}", method="DELETE")
            continue
        if name in there:
            api(f"releases/assets/{there[name]}", method="DELETE")
        api(f"releases/assets/{sent[name]['id']}", ".name", "PATCH", name=name)


def mend():
    """Needs no new build: while a list is away, installed copies of every system wait for it."""
    there = releases()
    for tag in numbered(there).values():
        release = published(tag, there)
        if any(name.endswith(NEW) for name in names(release)):
            settle(release)
            whole(tag)
            print(f"{tag} is whole again")


def later(version, commit, archive):
    tag = f"v{version}"
    check_name(version, manifest.LATER, archive.name)
    release = published(tag, releases())
    if not release:
        sys.exit(f"there is no release {tag} for {archive.name}")
    settle(release)
    listed = whole(tag)
    if manifest.LATER in listed["targets"]:
        print(f"{tag} holds a build for Apple silicon already, and it stays")
        return
    with tempfile.TemporaryDirectory() as folder:
        folder = pathlib.Path(folder)
        file = pathlib.Path(shutil.copy(archive, folder))
        build = manifest.new(version, commit, str(file))["targets"][manifest.LATER]
        listed = manifest.complete(listed, build)
        write_lists(folder, listed)
        for name in (archive.name, SUMS, LIST):
            stage(release, folder / name)
    settle(release)
    whole(tag, listed)
    print(f"{tag} holds its build for Apple silicon now")


def main(todo="", *args):
    if todo == "out" and len(args) == 1:
        if is_out(args[0]):
            print(f"v{args[0]}")
    elif todo == "publish" and len(args) == 1:
        publish(pathlib.Path(args[0]))
    elif todo == "take" and len(args) in (2, 3):
        take(args[0], pathlib.Path(args[1]), *args[2:])
    elif todo == "later" and len(args) == 3:
        later(args[0], args[1], pathlib.Path(args[2]))
    elif todo == "mend" and not args:
        mend()
    elif todo == "day" and not args:
        there = numbered(releases())
        day = check_day(here, there[max(there)] if there else None)
        print(f"messages that are not locked are taken until {day}" if day else "this source locks no messages")
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(*sys.argv[1:])
