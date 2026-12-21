#!/bin/sh
# Install or update viberdb for the current user:
#   curl -fsSL https://raw.githubusercontent.com/mbutov/viberdb/master/install.sh | sh
# Puts the sources into ~/.local/share/viberdb and the command into ~/.local/bin/viberdb.
# Without an installed Viber (/opt/viber) it runs `viberdb get-viber` (downloads the Viber .deb,
# about 150 MB, keeps only its SQLite driver and Qt).
# Variables:
#   VIBERDB_REF      branch, tag or commit to install (default master)
#   VIBERDB_HOME     where the sources go (default ${XDG_DATA_HOME:-~/.local/share}/viberdb)
#   VIBERDB_BIN      where the command goes (default ${XDG_BIN_HOME:-~/.local/bin})
#   VIBERDB_NO_VIBER=1  do not download Viber
set -eu

REPO=mbutov/viberdb
REF=${VIBERDB_REF:-master}
DEST=${VIBERDB_HOME:-${XDG_DATA_HOME:-$HOME/.local/share}/viberdb}
BIN=${VIBERDB_BIN:-${XDG_BIN_HOME:-$HOME/.local/bin}}

fail() {
    echo "viberdb install: $*" >&2
    exit 1
}

[ "$(uname -s)" = Linux ] || fail "Viber Desktop database is read on Linux only"
command -v python3 >/dev/null 2>&1 || fail "python3 is needed (3.9 or newer)"
python3 -c 'import sys; sys.exit(sys.version_info < (3, 9))' || fail "python3 3.9 or newer is needed"
command -v curl >/dev/null 2>&1 || fail "curl is needed"
command -v tar >/dev/null 2>&1 || fail "tar is needed"
[ "$(uname -m)" = x86_64 ] || echo "note: not x86_64 - the helper is built locally, g++ and Qt 6 headers are needed"

# the exact commit of REF, so that the installed version is known; the ref itself if the API is not reachable
SHA=$(curl -fsSL -H 'Accept: application/vnd.github.sha' "https://api.github.com/repos/$REPO/commits/$REF" 2>/dev/null) || SHA=
case $SHA in
    *[!0-9a-f]* | '') SHA=$REF ;;
esac

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
echo "downloading $REPO $REF ($SHA)"
curl -fsSL -o "$TMP/src.tar.gz" "https://github.com/$REPO/archive/$SHA.tar.gz" || fail "cannot download $REF"
mkdir "$TMP/src"
tar -xzf "$TMP/src.tar.gz" -C "$TMP/src" --strip-components=1
[ -x "$TMP/src/bin/viberdb" ] || fail "the archive has no bin/viberdb"
echo "$SHA" > "$TMP/src/.installed-commit"

# replace the previous installation as a whole
mkdir -p "$(dirname "$DEST")" "$BIN"
rm -rf "$DEST.new" "$DEST.old"
mv "$TMP/src" "$DEST.new"
[ -e "$DEST" ] && mv "$DEST" "$DEST.old"
mv "$DEST.new" "$DEST"
rm -rf "$DEST.old"
ln -sf "$DEST/bin/viberdb" "$BIN/viberdb"
echo "installed $("$BIN/viberdb" --version) into $DEST, command $BIN/viberdb"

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
