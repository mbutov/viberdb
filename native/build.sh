#!/bin/bash
# Build viber_see against the Qt libraries shipped with Viber.
#   native/build.sh [VIBER_DIR [OUTPUT]]     defaults: /opt/viber, native/build/viber_see
# VIBERSEE_RPATH overrides the rpath (default VIBER_DIR/lib); empty - no rpath, as in the released build,
# which finds the Qt of Viber through LD_LIBRARY_PATH set by viberdb.
# Needs g++ and the Qt 6 headers of the distribution (Arch: qt6-base, Debian/Ubuntu: qt6-base-dev).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
viber=${1:-/opt/viber}
out=${2:-$here/build/viber_see}
inc=${QT6_INCLUDE:-}
if [ -z "$inc" ]; then
  for d in /usr/include/qt6 /usr/include/x86_64-linux-gnu/qt6 /usr/include/aarch64-linux-gnu/qt6; do
    [ -f "$d/QtSql/QSqlDatabase" ] && inc=$d && break
  done
fi
[ -n "$inc" ] || { echo "Qt 6 headers not found (install qt6-base / qt6-base-dev or set QT6_INCLUDE)" >&2; exit 1; }
[ -f "$viber/lib/libQt6Sql.so.6" ] || { echo "Viber Qt libraries not found in $viber/lib" >&2; exit 1; }
mkdir -p "$(dirname "$out")"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
ln -s "$viber/lib/libQt6Core.so.6" "$tmp/libQt6Core.so"
ln -s "$viber/lib/libQt6Sql.so.6" "$tmp/libQt6Sql.so"
rpath=${VIBERSEE_RPATH-$viber/lib}
g++ -std=c++17 -O2 -fPIC -DQT_NO_VERSION_TAGGING \
  -I"$inc" -I"$inc/QtCore" -I"$inc/QtSql" \
  -o "$out" "$here/viber_see.cpp" \
  -L"$tmp" -Wl,-rpath-link,"$viber/lib" ${rpath:+-Wl,-rpath,"$rpath"} -lQt6Core -lQt6Sql
echo "$out"
