#!/usr/bin/env python3
"""Takes the release that is live to the next one, as it happens on a person's computer.

    python install/test-update.py <archive of the live release> <archive of the new one> <commit> [<number>]

A release is installed by the one before it, and its service opens what that one left. If either
fails, people cannot be helped by yet another release. So: the live release gets some state, looks
at a list on this computer, installs the new build, and that one has to start on the same state.
GitHub's half, which has to name the same SHA-256 (update-3), lies on this computer beside the list; a
release from before that does not ask for it.
<commit> is the one the release is listed under; its programs may come from others. <number> is the
same for the version: only a release is built with a number of its own, every other build says the one
in Cargo.toml, and a lower number than the live one is never installed (update-3).
"""

import datetime
import functools
import hashlib
import http.server
import json
import os
import pathlib
import platform
import shutil
import subprocess
import sys
import tempfile
import threading

WINDOWS = os.name == "nt"
EXE = ".exe" if WINDOWS else ""


class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass


def target():
    system = {"nt": "windows"}.get(os.name) or {"darwin": "macos"}.get(sys.platform, "linux")
    machine = platform.machine().lower()
    return f"{system}-{'aarch64' if machine in ('arm64', 'aarch64') else 'x86_64'}"


def main(live, new, commit, number=None):
    top = pathlib.Path(tempfile.mkdtemp(prefix="weavr-update-test-"))
    programs, web, home = top / "programs", top / "web", top / "home"
    for folder in (programs, web, home):
        folder.mkdir()
    shutil.unpack_archive(live, programs)
    build = web / pathlib.Path(new).name
    shutil.copy(new, build)
    fresh = top / "new"
    shutil.unpack_archive(new, fresh)

    serve = functools.partial(Quiet, directory=str(web))
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), serve)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    base = f"http://127.0.0.1:{server.server_port}"
    sha = hashlib.sha256(build.read_bytes()).hexdigest()
    inside = {name: hashlib.sha256((fresh / (name + EXE)).read_bytes()).hexdigest()
              for name in ("weavr-core", "weavr")}
    said = subprocess.run([str(fresh / f"weavr-core{EXE}"), "--version"], stdin=subprocess.DEVNULL,
                          capture_output=True, text=True, timeout=60, check=True).stdout
    core = said.split()[1]
    # Of a version with a suffix (1.1.0-rc.1) the number: a list names nothing else.
    version = number or core.split("+")[0].split("-")[0]
    now = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    offer = {"version": version, "commit": commit, "date": now,
             "targets": {target(): {"url": f"{base}/{build.name}", "sha256": sha, "programs": inside}}}
    (web / "latest.json").write_text(json.dumps(offer))
    github = web / "github/weavr-dev/weavr/releases/download" / f"v{version}"
    github.mkdir(parents=True)
    file = f"weavr-{version}-{target()}{'.zip' if WINDOWS else '.tar.gz'}"
    (github / "SHA256SUMS").write_text(f"{sha}  {file}\n")

    env = dict(os.environ, WEAVR_HOME=str(home), WEAVR_LANG="en", WEAVR_RELEASES_URL=base,
               WEAVR_CREDENTIAL_FILE=str(home / "credential.test"))

    def weavr(*args, fine=(0,)):
        done = subprocess.run([str(programs / f"weavr{EXE}"), *args], env=env, timeout=180,
                              stdin=subprocess.DEVNULL, capture_output=True, text=True, encoding="utf-8")
        print("$ weavr", *args, "->", done.returncode)
        print((done.stdout + done.stderr).rstrip())
        assert done.returncode in fine, f"weavr {args[0]} ended with {done.returncode}"
        return done

    def running():
        return json.loads((home / "daemon.json").read_text())["daemon_version"]

    try:
        stay = ["ping", "-n", "600", "127.0.0.1"] if WINDOWS else ["sleep", "600"]
        weavr("session", "start", "--name", "kept", "--", *stay)
        before = running()
        if weavr("update", "--help", fine=(0, 2)).returncode == 0:
            weavr("update")
        else:
            print("the live release cannot update itself yet: its programs are replaced by hand")
            weavr("daemon", "stop", "--yes")
            for name in ("weavr-core", "weavr"):
                shutil.copy(fresh / (name + EXE), programs / (name + EXE))
            weavr("session", "start", "--name", "kept", "--", *stay)
        for name in ("weavr-core", "weavr"):
            same = (programs / (name + EXE)).read_bytes() == (fresh / (name + EXE)).read_bytes()
            assert same, f"{name} is not the new one"
        assert "kept" in weavr("sessions").stdout, "the update ended a session"

        weavr("daemon", "stop", "--yes")
        weavr("sessions")
        after = running()
        print(f"{before} -> {after}")
        assert after == core, f"the new service ({core}) did not start on the old state"
        for _ in range(2):
            again = json.loads(weavr("update", "--check", "--json").stdout)
            assert again["available"] is None, "the release that is here is offered again"
        weavr("session", "start", "--name", "next", "--", *stay)
        assert "next" in weavr("sessions").stdout
        left = sorted(p.name for p in programs.iterdir() if p.name.startswith(".weavr"))
        assert not left, f"left behind: {left}"
        print("PASS: the live release becomes this one and keeps its state")
    finally:
        weavr("daemon", "stop", "--yes", fine=range(256))
        server.shutdown()
        shutil.rmtree(top, ignore_errors=True)


if __name__ == "__main__":
    main(*sys.argv[1:5])
