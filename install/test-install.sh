#!/bin/sh
# Tests install/install.sh the way people run it ("curl … | sh") against a local web server.
# Never touches $HOME/.local/bin: everything happens in a temporary folder.
#   sh install/test-install.sh path/to/weavr      (built for this machine: Linux or macOS)
# weavr-core, the local service, is taken from the same folder.
# Needs python3 (for its built-in web server), curl and tar.
set -eu

exe="$1"
core="$(dirname "$1")/weavr-core"
[ -x "$core" ] || { echo "weavr-core is not next to $exe"; exit 1; }
here="$(cd "$(dirname "$0")" && pwd)"
root="$(mktemp -d)"
serve="$root/serve"
bin="$root/bin"
failures=0
mkdir -p "$serve/releases/files" "$bin"
case "$(uname -s)" in Darwin) target=macos ;; *) target=linux ;; esac
case "$(uname -m)" in aarch64 | arm64) target="$target-aarch64" ;; *) target="$target-x86_64" ;; esac
sha256() {
    if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1
}
cp "$here/install.sh" "$serve/install.sh"

port=$(( 20000 + $$ % 20000 ))
base="http://127.0.0.1:$port"

release() { # name sha-or-empty url-or-empty [a release from before weavr-core]
    stage="$root/stage-$1"
    mkdir -p "$stage"
    cp "$exe" "$stage/weavr"
    programs=weavr
    # Later ones hold weavr-core and the licences (ci/notices.py), too.
    if [ -z "${4:-}" ]; then
        cp "$core" "$stage/weavr-core"
        cp "$here/../LICENSE" "$stage/LICENSE"
        echo "a licence" > "$stage/THIRD-PARTY-NOTICES"
        programs="weavr weavr-core LICENSE THIRD-PARTY-NOTICES"
    fi
    tarball="$serve/releases/files/weavr-$1-$target.tar.gz"
    # shellcheck disable=SC2086
    tar -czf "$tarball" -C "$stage" $programs
    sha="${2:-$(sha256 "$tarball")}"
    url="${3:-$base/releases/files/weavr-$1-$target.tar.gz}"
    cat > "$serve/releases/$1.json" <<EOF
{
  "version": "0.1.0",
  "commit": "test",
  "targets": {
    "windows-x86_64": {
      "url": "$base/releases/files/not-this-one.zip",
      "sha256": "0000000000000000000000000000000000000000000000000000000000000000"
    },
    "$target": {
      "version": "0.1.0-$1",
      "url": "$url",
      "sha256": "$sha",
      "programs": {
        "weavr-core": "1111111111111111111111111111111111111111111111111111111111111111",
        "weavr": "2222222222222222222222222222222222222222222222222222222222222222"
      }
    }
  }
}
EOF
    # GitHub's half: the same SHA-256 under the tag of that version.
    there="$serve/releases/github/weavr-dev/weavr/releases/download/v0.1.0-$1"
    mkdir -p "$there"
    echo "$sha  weavr-0.1.0-$1-$target.tar.gz" > "$there/SHA256SUMS"
}
at_github() { echo "$serve/releases/github/weavr-dev/weavr/releases/download/v0.1.0-$1/SHA256SUMS"; }

release latest "" ""
# What the site offers is whole by its own list, but GitHub knows another file, or none.
release 9.9.4 "" ""
echo "3333333333333333333333333333333333333333333333333333333333333333  weavr-0.1.0-9.9.4-$target.tar.gz" > "$(at_github 9.9.4)"
release 9.9.3 "" ""
rm "$(at_github 9.9.3)"
release 9.9.2 "" ""
echo "4444444444444444444444444444444444444444444444444444444444444444  weavr-0.1.0-9.9.2-other.tar.gz" > "$(at_github 9.9.2)"
# A network that blocks GitHub answers with a page of its own.
release 9.9.1 "" ""
echo "<html>blocked</html>" > "$(at_github 9.9.1)"
release 9.9.9 "0000000000000000000000000000000000000000000000000000000000000000" ""
release 9.9.8 "" "http://example.com/weavr.tar.gz"
release 0.0.1 "" "" single
# The files are elsewhere, as at GitHub: once behind a forwarding, and once nobody answers there.
release 9.9.7 "" "$base/releases/elsewhere/weavr-9.9.7-$target.tar.gz"
release 9.9.6 "" "$base/releases/nowhere/weavr-9.9.6-$target.tar.gz"
release 9.9.5 "0000000000000000000000000000000000000000000000000000000000000000" "$base/releases/nowhere/weavr-9.9.5-$target.tar.gz"

cat > "$root/server.py" <<'EOF'
import functools, http.server, sys


class Files(http.server.SimpleHTTPRequestHandler):
    def do_GET(self):
        if not self.path.startswith("/releases/elsewhere/"):
            return super().do_GET()
        self.send_response(302)
        self.send_header("Location", self.path.replace("/elsewhere/", "/files/"))
        self.end_headers()


http.server.ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1])), functools.partial(Files, directory=sys.argv[2])).serve_forever()
EOF
python3 "$root/server.py" "$port" "$serve" >"$root/asked" 2>&1 &
server=$!
daemon=""
cleanup() {
    [ -n "$daemon" ] && kill "$daemon" 2>/dev/null || true
    kill "$server" 2>/dev/null || true
    rm -rf "$root"
}
trap cleanup EXIT
# A busy machine takes more than a moment to start it.
tries=0
until curl -fs -o /dev/null "$base/install.sh"; do
    tries=$((tries + 1))
    if [ "$tries" -gt 300 ] || ! kill -0 "$server" 2>/dev/null; then
        echo "the web server of this test does not answer" >&2
        exit 1
    fi
    sleep 0.2
done

install() { # extra environment assignments, then runs the installer as people do
    env WEAVR_RELEASES_URL="$base/releases" WEAVR_INSTALL_DIR="$bin" LC_ALL=C "$@" \
        sh -c "curl -fsSL $base/install.sh | sh" 2>&1 || true
}

# From here a failed check is counted and shown instead of ending the script.
set +e
check() { # name condition-result output
    if [ "$2" = 0 ]; then echo "PASS $1"; else echo "FAIL $1"; echo "$3"; failures=$((failures + 1)); fi
}

out="$(install)"
echo "$out" | grep -q "installed weavr " && [ -x "$bin/weavr" ] && [ -x "$bin/weavr-core" ]
check "fresh install" $? "$out"
[ "$(ls -A "$bin" | sort | tr '\n' ' ')" = "weavr weavr-core " ]
check "nothing but the two programs is put there" $? "$(ls -A "$bin")"
echo "$out" | grep -q "installing weavr 0.1.0-latest ($target)"
check "this machine's build and its own version are named" $? "$out"

# Said before anything changes: that new versions come by themselves, and how to turn that off.
echo "$out" | sed '/installed weavr /,$d' | grep -q "weavr update --off"
check "it is said beforehand that new versions come" $? "$out"

# Without the daily look: the command turns it off, before the service would look a first time.
# With a home of its own, so that no other Weavr of this computer is asked. Inside a terminal of
# Weavr the service refuses this to everybody, and this check fails there.
out="$(install WEAVR_NO_AUTO_UPDATE=1 WEAVR_HOME="$root/quiet")"
WEAVR_HOME="$root/quiet" "$bin/weavr" daemon stop --yes >/dev/null 2>&1
grep -q '"off": true' "$root/quiet/update.json" && echo "$out" | grep -q "done" && ! echo "$out" | grep -q "still on"
check "it installs without the daily look" $? "$out"
# A service that cannot start: the file stands where its folder would be.
echo "a file" > "$root/blocked"
out="$(install WEAVR_NO_AUTO_UPDATE=1 WEAVR_HOME="$root/blocked")"
echo "$out" | grep -q "still on" && echo "$out" | grep -q "done"
check "if that did not work, it is said, and Weavr is installed all the same" $? "$out"

# Update while the installed weavr runs as a local service: it keeps running.
WEAVR_HOME="$root/home" "$bin/weavr" daemon run >/dev/null 2>&1 &
daemon=$!
sleep 1
out="$(install)"
kill -0 "$daemon" 2>/dev/null && echo "$out" | grep -q "installed weavr "
check "update while running" $? "$out"
out="$(WEAVR_HOME="$root/home" "$bin/weavr" sessions 2>&1)" && kill -0 "$daemon" 2>/dev/null
check "the running service answers the new weavr" $? "$out"

# A release from before the split has no service of its own; it goes in beside this one.
out="$(install WEAVR_VERSION=0.0.1)"
echo "$out" | grep -q "installed weavr " && [ -x "$bin/weavr-core" ]
check "an earlier release with one program installs" $? "$out"

before="$(sha256 "$bin/weavr") $(sha256 "$bin/weavr-core")"
out="$(install WEAVR_VERSION=9.9.9)"
after="$(sha256 "$bin/weavr") $(sha256 "$bin/weavr-core")"
echo "$out" | grep -q "checksum" && [ "$before" = "$after" ]
check "checksum mismatch installs nothing" $? "$out"

out="$(install WEAVR_VERSION=9.9.8)"
echo "$out" | grep -q "HTTPS"
check "a manifest pointing to plain HTTP is refused" $? "$out"

out="$(install WEAVR_VERSION=9.9.7)"
echo "$out" | grep -q "installed weavr " && grep -q "GET /releases/elsewhere/.* 302" "$root/asked" && ! echo "$out" | grep -q "copy"
check "a download that is forwarded is followed" $? "$out"

out="$(install WEAVR_VERSION=9.9.6)"
echo "$out" | grep -q "installed weavr " && echo "$out" | grep -q "taking the copy at $base/releases/files/weavr-9.9.6-"
check "if nobody answers there, the copy beside the list is taken" $? "$out"

out="$(install WEAVR_VERSION=9.9.5)"
echo "$out" | grep -q "checksum" && ! echo "$out" | grep -q "installed weavr "
check "and it is compared like any other" $? "$out"

out="$(install)"
! echo "$out" | grep -q "GitHub"
check "nothing is said of GitHub where it names the same file" $? "$out"
for none in 9.9.4 9.9.3 9.9.2; do
    out="$(install WEAVR_VERSION=$none)"
    echo "$out" | grep -q "GitHub" && ! echo "$out" | grep -q "installed weavr " && ! grep -q "GET /releases/files/weavr-$none-" "$root/asked"
    check "what GitHub does not name so is not even downloaded ($none)" $? "$out"
done
out="$(install WEAVR_VERSION=9.9.1)"
echo "$out" | grep -q "could not be compared with GitHub" && echo "$out" | grep -q "installed weavr "
check "where GitHub cannot be asked, that is said and it goes on" $? "$out"
out="$(install)"

# weavr cannot be copied into the folder: weavr-core is not replaced either.
printf 'an earlier copy' > "$bin/weavr-core"
mkdir -p "$bin/.weavr.new/weavr"
out="$(install)"
[ "$(cat "$bin/weavr-core")" = "an earlier copy" ] && [ ! -e "$bin/.weavr-core.new" ] && ! echo "$out" | grep -q "installed weavr "
check "a failed update leaves both programs" $? "$out"
rm -rf "$bin/.weavr.new"
out="$(install)"
[ "$(sha256 "$bin/weavr") $(sha256 "$bin/weavr-core")" = "$before" ]
check "the next update goes through" $? "$out"

out="$(env WEAVR_RELEASES_URL=http://example.com/releases WEAVR_INSTALL_DIR="$bin" LANG=C sh "$here/install.sh" 2>&1 || true)"
echo "$out" | grep -q "HTTPS"
check "plain HTTP releases are refused" $? "$out"

out="$(install LC_ALL=tr_TR.UTF-8)"
echo "$out" | grep -q "kuruldu"
check "Turkish messages" $? "$out"

# The line for the PATH has to name a file that the shell reads. This computer says it is a Mac.
mkdir -p "$root/mac"
printf '#!/bin/sh\ncase "$1" in -s) echo Darwin ;; *) echo %s ;; esac\n' "$(uname -m)" > "$root/mac/uname"
chmod +x "$root/mac/uname"
here_target="$target"
target="macos-${target#*-}"
release 0.0.2 "" ""
target="$here_target"
on_a_mac() { install WEAVR_VERSION=0.0.2 PATH="$root/mac:$PATH" "$@"; }
out="$(on_a_mac SHELL=/bin/zsh)"
echo "$out" | grep -q "for example: .* >> ~/\.zprofile$"
check "zsh on a Mac: ~/.zprofile" $? "$out"
out="$(on_a_mac SHELL=/bin/zsh LC_ALL=tr_TR.UTF-8)"
echo "$out" | grep -q "PATH'ine ekle.* >> ~/\.zprofile$"
check "the same in Turkish" $? "$out"
out="$(on_a_mac SHELL=/bin/bash)"
echo "$out" | grep -q "for example: .* >> ~/\.profile$"
check "another shell on a Mac: ~/.profile" $? "$out"
if [ "${target%%-*}" = linux ]; then
    out="$(install SHELL=/bin/zsh)"
    echo "$out" | grep -q "for example: .* >> ~/\.profile$"
    check "Linux: ~/.profile" $? "$out"
fi

if [ "$failures" -gt 0 ]; then echo "$failures failed"; exit 1; fi
echo "all passed"
