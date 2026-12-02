#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
# Builds the Rust GDExtension and copies it into game/bin where warsim.gdextension expects it.
#
#   tools/build_native.sh [debug|release|all] [linux|windows|all]
#
# debug   = editor and debug exports;  release = release exports.
# Windows builds cross-compile with MinGW (x86_64-pc-windows-gnu).
set -euo pipefail

profiles=${1:-debug}
platforms=${2:-linux}
[[ $profiles == all ]] && profiles="debug release"
[[ $platforms == all ]] && platforms="linux windows"

root=$(cd "$(dirname "$0")/.." && pwd)
export PATH="$HOME/.cargo/bin:$PATH"  # rustup's cargo, which honours native/rust-toolchain.toml
cd "$root/native"
mkdir -p "$root/game/bin"

for platform in $platforms; do
  for profile in $profiles; do
    args=(build -p warsim-gdext)
    [[ $profile == release ]] && args+=(--release)
    case $platform in
      linux)
        triple=""; src=libwarsim_gdext.so
        dst=libwarsim_gdext.linux.$profile.x86_64.so ;;
      windows)
        triple=x86_64-pc-windows-gnu; args+=(--target "$triple"); src=warsim_gdext.dll
        dst=warsim_gdext.windows.$profile.x86_64.dll ;;
      *) echo "unknown platform: $platform" >&2; exit 2 ;;
    esac
    cargo "${args[@]}" ${CARGO_JOBS:+-j "$CARGO_JOBS"}
    out=target/${triple:+$triple/}$profile
    cp "$out/$src" "$root/game/bin/$dst"
    echo "built game/bin/$dst"
  done
done
