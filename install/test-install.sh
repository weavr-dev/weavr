#!/bin/sh
# Tests site/install.sh the way people run it ("curl … | sh") against a local web server.
# Never touches $HOME/.local/bin: everything happens in a temporary folder.
#   sh site/test-install.sh path/to/linux/weavr
# Needs python3 (for its built-in web server), curl and tar.
set -eu

exe="$1"
here="$(cd "$(dirname "$0")" && pwd)"
root="$(mktemp -d)"
serve="$root/serve"
bin="$root/bin"
failures=0
mkdir -p "$serve/releases/files" "$bin"
cp "$here/install.sh" "$serve/install.sh"

port=$(( 20000 + $$ % 20000 ))
base="http://127.0.0.1:$port"

release() { # name sha-or-empty url-or-empty
    stage="$root/stage-$1"
    mkdir -p "$stage"
    cp "$exe" "$stage/weavr"
    tarball="$serve/releases/files/weavr-$1-linux-x86_64.tar.gz"
    tar -czf "$tarball" -C "$stage" weavr
    sha="${2:-$(sha256sum "$tarball" | cut -d' ' -f1)}"
    url="${3:-$base/releases/files/weavr-$1-linux-x86_64.tar.gz}"
    cat > "$serve/releases/$1.json" <<EOF
{
  "version": "0.1.0",
  "commit": "test",
  "targets": {
    "windows-x86_64": {
      "url": "$base/releases/files/not-this-one.zip",
      "sha256": "0000000000000000000000000000000000000000000000000000000000000000"
    },
    "linux-x86_64": {
      "url": "$url",
      "sha256": "$sha"
    }
  }
}
EOF
}

release latest "" ""
release 9.9.9 "0000000000000000000000000000000000000000000000000000000000000000" ""
release 9.9.8 "" "http://example.com/weavr.tar.gz"

python3 -m http.server "$port" --bind 127.0.0.1 --directory "$serve" >/dev/null 2>&1 &
server=$!
daemon=""
cleanup() {
    [ -n "$daemon" ] && kill "$daemon" 2>/dev/null || true
    kill "$server" 2>/dev/null || true
    rm -rf "$root"
}
trap cleanup EXIT
sleep 1

install() { # extra environment assignments, then runs the installer as people do
    env WEAVR_RELEASES_URL="$base/releases" WEAVR_INSTALL_DIR="$bin" LANG=C "$@" \
        sh -c "curl -fsSL $base/install.sh | sh" 2>&1 || true
}

check() { # name condition-result output
    if [ "$2" = 0 ]; then echo "PASS $1"; else echo "FAIL $1"; echo "$3"; failures=$((failures + 1)); fi
}

out="$(install)"
echo "$out" | grep -q "installed weavr " && [ -x "$bin/weavr" ]
check "fresh install" $? "$out"

# Update while the installed weavr runs as a local service: it keeps running.
WEAVR_HOME="$root/home" "$bin/weavr" daemon run >/dev/null 2>&1 &
daemon=$!
sleep 1
out="$(install)"
kill -0 "$daemon" 2>/dev/null && echo "$out" | grep -q "installed weavr "
check "update while running" $? "$out"

before="$(sha256sum "$bin/weavr" | cut -d' ' -f1)"
out="$(install WEAVR_VERSION=9.9.9)"
after="$(sha256sum "$bin/weavr" | cut -d' ' -f1)"
echo "$out" | grep -q "checksum" && [ "$before" = "$after" ]
check "checksum mismatch installs nothing" $? "$out"

out="$(install WEAVR_VERSION=9.9.8)"
echo "$out" | grep -q "HTTPS"
check "a manifest pointing to plain HTTP is refused" $? "$out"

out="$(env WEAVR_RELEASES_URL=http://example.com/releases WEAVR_INSTALL_DIR="$bin" LANG=C sh "$here/install.sh" 2>&1 || true)"
echo "$out" | grep -q "HTTPS"
check "plain HTTP releases are refused" $? "$out"

out="$(install LANG=tr_TR.UTF-8)"
echo "$out" | grep -q "kuruldu"
check "Turkish messages" $? "$out"

if [ "$failures" -gt 0 ]; then echo "$failures failed"; exit 1; fi
echo "all passed"
