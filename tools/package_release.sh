#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
# Packs the exported builds in build/ into release/ archives:
#   war-sandbox-<ver>-linux-x86_64.tar.gz, war-sandbox-<ver>-windows-x86_64.zip,
#   war-sandbox-<ver>-debug-symbols.zip (stripped debug info, for reading crash reports), SHA256SUMS.txt
#
#   tools/package_release.sh <version>
set -euo pipefail
version=${1:?usage: package_release.sh <version>}
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
out=release
rm -rf "$out"
mkdir -p "$out/symbols"

# Moves debug info out of a shared library into symbols/, keeping the symbol table for crash stacks.
split_debug() {  # <objcopy> <strip> <library>
  local objcopy=$1 strip=$2 lib=$3 dbg
  dbg=$(basename "$lib").debug
  "$objcopy" --only-keep-debug "$lib" "$out/symbols/$dbg"
  "$strip" --strip-debug "$lib"
  "$objcopy" --add-gnu-debuglink="$out/symbols/$dbg" "$lib"
}

docs() {  # <dir>
  cp LICENSE README.md THIRD_PARTY_NOTICES.md "$1/"
}

lin=war-sandbox-$version-linux-x86_64
mkdir -p "$out/$lin"
cp build/linux/* "$out/$lin/"
split_debug objcopy strip "$out/$lin/libwarsim_gdext.linux.release.x86_64.so"
docs "$out/$lin"
tar -C "$out" -czf "$out/$lin.tar.gz" "$lin"

win=war-sandbox-$version-windows-x86_64
mkdir -p "$out/$win"
cp build/windows/* "$out/$win/"
split_debug x86_64-w64-mingw32-objcopy x86_64-w64-mingw32-strip "$out/$win/warsim_gdext.windows.release.x86_64.dll"
docs "$out/$win"
(cd "$out" && zip -qr "$win.zip" "$win")

(cd "$out/symbols" && zip -q "../war-sandbox-$version-debug-symbols.zip" ./*)
rm -rf "${out:?}/$lin" "${out:?}/$win" "${out:?}/symbols"
(cd "$out" && sha256sum ./*.tar.gz ./*.zip | sed 's| \./| |' > SHA256SUMS.txt)
ls -la "$out"
