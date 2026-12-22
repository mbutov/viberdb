#!/bin/bash
# Build viberdb-unsee against the Qt libraries shipped with Viber.
#   unsee/build.sh [VIBER_DIR [OUTPUT]]     defaults: /opt/viber, unsee/build/viberdb-unsee
# VIBERSEE_RPATH overrides the rpath (default VIBER_DIR/lib); empty - no rpath, as in the released build,
# which finds the Qt of Viber through LD_LIBRARY_PATH set by viberdb.
# Needs g++ and the Qt 6 headers of the distribution (Arch: qt6-base, Debian/Ubuntu: qt6-base-dev).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)

if [ "$(uname -s)" = Darwin ]; then
  # macOS: headers and frameworks of a Qt 6 SDK (the oldest Qt among the supported Viber versions, so that
  # viberdb-unsee also runs with older Viber; Qt is backward compatible), at run time the frameworks of Viber.
  #   unsee/build.sh [VIBER_APP [OUTPUT]]     defaults: /Applications/Viber.app, unsee/build/viberdb-unsee
  # QT_DIR is the SDK (default: the newest ~/Qt/6.*/macos), e.g.
  #   aqt install-qt mac desktop 6.10.2 clang_64 --outputdir ~/Qt --archives qtbase
  viber=${1:-/Applications/Viber.app}
  out=${2:-$here/build/viberdb-unsee}
  qt=${QT_DIR:-$(ls -d "$HOME"/Qt/6.*/macos 2>/dev/null | sort -V | tail -n 1)}
  [ -n "$qt" ] && [ -d "$qt/lib/QtCore.framework" ] ||
    { echo "Qt 6 SDK not found (set QT_DIR or: aqt install-qt mac desktop 6.10.2 clang_64 --outputdir ~/Qt --archives qtbase)" >&2; exit 1; }
  mkdir -p "$(dirname "$out")"
  rpath=${VIBERSEE_RPATH-$viber/Contents/Frameworks}
  # newer clang refuses the implicit __yield in qyieldcpu.h of Qt 6.10 on arm64: declare it
  acle=; [ "$(uname -m)" = arm64 ] && acle="-include arm_acle.h"
  clang++ -std=c++17 -O2 $acle -F"$qt/lib" \
    -I"$qt/lib/QtCore.framework/Headers" -I"$qt/lib/QtSql.framework/Headers" \
    -o "$out" "$here/unsee.cpp" -framework QtCore -framework QtSql ${rpath:+-Wl,-rpath,"$rpath"}
  echo "$out"
  exit 0
fi

viber=${1:-/opt/viber}
out=${2:-$here/build/viberdb-unsee}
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
  -o "$out" "$here/unsee.cpp" \
  -L"$tmp" -Wl,-rpath-link,"$viber/lib" ${rpath:+-Wl,-rpath,"$rpath"} -lQt6Core -lQt6Sql
echo "$out"
