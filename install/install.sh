#!/bin/sh
# Installs the weavr command on Linux and macOS (x86_64 and ARM64):
#
#   curl -fsSL https://weavr.dev/install.sh | sh
#
# weavr and weavr-core, the local service that keeps your sessions, go into ~/.local/bin
# (WEAVR_INSTALL_DIR to choose). No root. The download is checked against
# the SHA-256 in the release manifest before anything changes. Running it again updates weavr;
# a running local service keeps the old version until it restarts.
#
#   WEAVR_VERSION        a release (default: latest)
#   WEAVR_INSTALL_DIR    where the two programs go
#   WEAVR_NO_AUTO_UPDATE 1 turns off the daily look for a new version (weavr update --off):
#                        curl -fsSL https://weavr.dev/install.sh | WEAVR_NO_AUTO_UPDATE=1 sh
#   WEAVR_RELEASES_URL   where releases come from (tests)

set -eu

case "${LC_ALL:-${LC_MESSAGES:-${LANG:-}}}" in
    tr*) turkish=1 ;;
    *) turkish=0 ;;
esac
say() { if [ "$turkish" = 1 ]; then echo "weavr: $2"; else echo "weavr: $1"; fi; }
fail() { say "$1" "$2" >&2; exit 1; }

releases="${WEAVR_RELEASES_URL:-https://weavr.dev/releases}"
releases="${releases%/}"
case "$releases" in
    https://*) ;;
    http://127.0.0.1:* | http://127.0.0.1/* | http://localhost:* | http://localhost/*) ;;
    *) fail "downloads must use HTTPS: $releases" "indirme HTTPS ile yapılmalı: $releases" ;;
esac
version="${WEAVR_VERSION:-latest}"
case "$version" in
    latest) ;;
    *[!0-9A-Za-z.+-]* | "") fail "unknown version: $version" "bilinmeyen sürüm: $version" ;;
esac

os="$(uname -s)"
arch="$(uname -m)"
case "$os" in
    Linux) system="linux" ;;
    Darwin) system="macos" ;;
    *) fail "no build for $os yet" "$os için henüz derleme yok" ;;
esac
case "$arch" in
    x86_64 | amd64) cpu="x86_64" ;;
    aarch64 | arm64) cpu="aarch64" ;;
    *) fail "no build for $arch yet (x86_64 and ARM64 only)" "$arch için henüz derleme yok (yalnızca x86_64 ve ARM64)" ;;
esac
# A shell running under Rosetta says x86_64 on an Apple silicon Mac.
if [ "$system" = macos ] && [ "$(sysctl -n sysctl.proc_translated 2>/dev/null || true)" = 1 ]; then
    cpu="aarch64"
fi
target="$system-$cpu"

dir="${WEAVR_INSTALL_DIR:-$HOME/.local/bin}"
dir="${dir%/}"

fetch() {
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL --connect-timeout 20 "$1" -o "$2"
    elif command -v wget >/dev/null 2>&1; then
        wget -q -T 20 -t 3 "$1" -O "$2"
    else
        fail "needs curl or wget" "curl ya da wget gerekli"
    fi
}

sha256() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | cut -d' ' -f1
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$1" | cut -d' ' -f1
    else
        fail "needs sha256sum or shasum" "sha256sum ya da shasum gerekli"
    fi
}

tmp="$(mktemp -d 2>/dev/null || mktemp -d -t weavr-install)"
trap 'rm -rf "$tmp"; rm -f "$dir/.weavr-core.new" "$dir/.weavr.new" 2>/dev/null || true' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

fetch "$releases/$version.json" "$tmp/manifest.json" \
    || fail "cannot download $releases/$version.json" "$releases/$version.json indirilemedi"

# The manifest is written by Weavr's release job, one key per line; no JSON tool is needed.
field() {
    sed -n "/\"$target\"/,/}/p" "$tmp/manifest.json" \
        | sed -n "s/.*\"$1\": *\"\\([^\"]*\\)\".*/\\1/p" | head -n 1
}
url="$(field url)"
expected="$(field sha256)"
# A target may carry an older build than the release, and then names its version itself.
release_version="$(field version)"
[ -n "$release_version" ] || release_version="$(sed -n 's/.*"version": *"\([^"]*\)".*/\1/p' "$tmp/manifest.json" | head -n 1)"
if [ -z "$url" ] || [ -z "$expected" ]; then
    fail "no build for $target in release $version" "$version sürümünde $target için derleme yok"
fi
case "$url" in
    https://*) ;;
    "$releases"/*) ;;
    *) fail "the manifest points outside HTTPS: $url" "manifest HTTPS dışını gösteriyor: $url" ;;
esac

say "installing weavr $release_version ($target)..." "weavr $release_version kuruluyor ($target)..."
# Before anything changes, so that whoever does not want it can stop here.
if [ "${WEAVR_NO_AUTO_UPDATE:-}" != 1 ]; then
    say "unless you turn it off, Weavr looks on weavr.dev once a day for a new version and installs it. To turn it off: weavr update --off" \
        "sen kapatmadıkça Weavr günde bir kez weavr.dev'de yeni sürüme bakar ve onu kurar. Kapatmak için: weavr update --off"
fi
# The file may be at GitHub, which some networks block. A copy is beside the list, and is compared
# like the file itself.
copy="$releases/files/${url##*/}"
if ! fetch "$url" "$tmp/weavr.tar.gz"; then
    [ "$url" != "$copy" ] || fail "cannot download $url" "$url indirilemedi"
    say "cannot download $url; taking the copy at $copy" "$url indirilemedi; $copy adresindeki kopyası alınıyor"
    fetch "$copy" "$tmp/weavr.tar.gz" || fail "cannot download $copy" "$copy indirilemedi"
fi
actual="$(sha256 "$tmp/weavr.tar.gz")"
if [ "$actual" != "$expected" ]; then
    fail "the download is damaged or was changed (checksum mismatch); nothing was installed" \
        "indirilen dosya bozuk ya da değiştirilmiş (sağlama toplamı tutmuyor); hiçbir şey kurulmadı"
fi
mkdir -p "$tmp/unpacked"
tar -xzf "$tmp/weavr.tar.gz" -C "$tmp/unpacked"
[ -f "$tmp/unpacked/weavr" ] || fail "the download holds no weavr" "indirilen dosyada weavr yok"

mkdir -p "$dir"
# Both new files are copied into the folder first, so that only two renames are left. A rename
# replaces the file even while a weavr runs; the running one keeps its old copy. The service
# first: if this stops halfway, a weavr is still there and finds a service it can start.
# Releases from before the two were split have only weavr.
for name in weavr-core weavr; do
    [ -f "$tmp/unpacked/$name" ] || continue
    cp "$tmp/unpacked/$name" "$dir/.$name.new"
    chmod 755 "$dir/.$name.new"
done
if [ -f "$tmp/unpacked/weavr-core" ]; then mv -f "$dir/.weavr-core.new" "$dir/weavr-core"; fi
mv -f "$dir/.weavr.new" "$dir/weavr"

installed="$("$dir/weavr" --version)"
say "installed $installed at $dir/weavr" "$installed kuruldu: $dir/weavr"

case ":$PATH:" in
    *":$dir:"*) ;;
    *)
        # zsh, the usual shell of a Mac, does not read ~/.profile.
        profile=".profile"
        case "$system:${SHELL:-}" in macos:*/zsh) profile=".zprofile" ;; esac
        say "add $dir to your PATH, for example: echo 'export PATH=\"$dir:\$PATH\"' >> ~/$profile" \
            "$dir klasörünü PATH'ine ekle, örneğin: echo 'export PATH=\"$dir:\$PATH\"' >> ~/$profile"
        ;;
esac
first="$(command -v weavr 2>/dev/null || true)"
if [ -n "$first" ] && [ "$first" != "$dir/weavr" ]; then
    say "note: another weavr comes first on your PATH and was not changed: $first" \
        "not: PATH'te önce başka bir weavr var ve değiştirilmedi: $first"
fi
if [ "${WEAVR_NO_AUTO_UPDATE:-}" = 1 ]; then
    # The command asks the service, which alone may change this, and says that it is done. Its
    # input is not this script.
    "$dir/weavr" update --off </dev/null \
        || say "looking for new versions is still on. To turn it off, in a terminal outside Weavr: weavr update --off" \
            "yeni sürümlere bakma hâlâ açık. Kapatmak için Weavr'ın dışındaki bir terminalde: weavr update --off"
fi
say "done. Run: weavr" "tamam. Çalıştır: weavr"
