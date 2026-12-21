#!/bin/sh
# Install or update viberdb for the current user:
#   curl -fsSL https://raw.githubusercontent.com/mbutov/viberdb/master/install.sh | sh
# Puts the command into ~/.local/bin/viberdb: the binary of the latest v* release (x86_64 Linux,
# checked by sha256), or, when there is no release for this machine or VIBERDB_REF is set, built
# from the sources with cargo.
# Without an installed Viber (/opt/viber) it runs `viberdb get-viber` (downloads the Viber .deb,
# about 150 MB, keeps only its SQLite driver and Qt).
# Variables:
#   VIBERDB_VERSION  release tag to install, e.g. v0.3.0 (default: the latest v* release)
#   VIBERDB_REF      build this branch, tag or commit from the sources instead (needs cargo and a C compiler)
#   VIBERDB_BIN      where the command goes (default ${XDG_BIN_HOME:-~/.local/bin})
#   VIBERDB_NO_VIBER=1  do not download Viber
set -eu

REPO=mbutov/viberdb
BIN=${VIBERDB_BIN:-${XDG_BIN_HOME:-$HOME/.local/bin}}
ASSET=viberdb-linux-x86_64

fail() {
    echo "viberdb install: $*" >&2
    exit 1
}

[ "$(uname -s)" = Linux ] || fail "Viber Desktop database is read on Linux only"
command -v curl >/dev/null 2>&1 || fail "curl is needed"

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

# the newest release tagged v*; helper-N releases of the native helper are skipped
latest_release() {
    curl -fsSL "https://api.github.com/repos/$REPO/releases?per_page=50" 2>/dev/null |
        sed -n 's/.*"tag_name": *"\(v[^"]*\)".*/\1/p' | head -n 1
}

install_release() {
    tag=$1
    base="https://github.com/$REPO/releases/download/$tag"
    echo "downloading viberdb $tag"
    curl -fsSL -o "$TMP/$ASSET" "$base/$ASSET" || return 1
    curl -fsSL -o "$TMP/SHA256SUMS" "$base/SHA256SUMS" || return 1
    (cd "$TMP" && grep " $ASSET\$" SHA256SUMS | sha256sum -c --quiet -) || fail "wrong sha256 of $ASSET $tag"
    chmod 755 "$TMP/$ASSET"
    mv "$TMP/$ASSET" "$TMP/viberdb"
}

install_source() {
    ref=$1
    command -v cargo >/dev/null 2>&1 || fail "no release for this machine: cargo is needed to build viberdb (https://rustup.rs)"
    # the exact commit of the ref, so that the build is reproducible; the ref itself if the API is not reachable
    sha=$(curl -fsSL -H 'Accept: application/vnd.github.sha' "https://api.github.com/repos/$REPO/commits/$ref" 2>/dev/null) || sha=
    case $sha in
        *[!0-9a-f]* | '') sha=$ref ;;
    esac
    echo "building viberdb $ref ($sha) with cargo"
    curl -fsSL -o "$TMP/src.tar.gz" "https://github.com/$REPO/archive/$sha.tar.gz" || fail "cannot download $ref"
    mkdir "$TMP/src"
    tar -xzf "$TMP/src.tar.gz" -C "$TMP/src" --strip-components=1
    cargo install --locked --quiet --path "$TMP/src" --root "$TMP/root" || fail "cargo build failed"
    mv "$TMP/root/bin/viberdb" "$TMP/viberdb"
}

if [ -n "${VIBERDB_REF:-}" ]; then
    install_source "$VIBERDB_REF"
elif [ "$(uname -m)" != x86_64 ]; then
    echo "note: no release binary for $(uname -m), building from the sources"
    install_source master
else
    tag=${VIBERDB_VERSION:-$(latest_release)}
    if [ -z "$tag" ] || ! install_release "$tag"; then
        echo "note: no viberdb release to download, building from the sources"
        install_source master
    fi
fi

mkdir -p "$BIN"
rm -f "$BIN/viberdb" # also a symlink of the former Python version
mv "$TMP/viberdb" "$BIN/viberdb"
# the former Python version kept its sources here
old=${XDG_DATA_HOME:-$HOME/.local/share}/viberdb
[ -f "$old/.installed-commit" ] && rm -rf "$old"
echo "installed viberdb $("$BIN/viberdb" --version) as $BIN/viberdb"

if [ -f /opt/viber/plugins/sqldrivers/libqsqlite.so ]; then
    echo "Viber found in /opt/viber"
elif [ -n "${VIBERDB_NO_VIBER:-}" ]; then
    echo "Viber is not installed: run viberdb get-viber before use"
else
    echo "Viber is not installed: downloading its libraries (viberdb get-viber)"
    "$BIN/viberdb" get-viber </dev/null || echo "get-viber failed: run viberdb get-viber later"
fi

case ":$PATH:" in
    *":$BIN:"* | *":$BIN/:"*) echo "done: viberdb info" ;;
    *) echo "done; $BIN is not in PATH: add it to the shell settings or run $BIN/viberdb info" ;;
esac
