#!/usr/bin/env bash
# Packs a release build of Vortex as the release asset the in-app updater
# looks for: Vortex-<version>-linux-<arch>.tar.gz, with the program at its
# top.
#
#   scripts/bundle-linux.sh <target> <version> <out-dir>
#   e.g. scripts/bundle-linux.sh x86_64-unknown-linux-gnu 0.2.0 dist
set -euo pipefail

target="$1"
version="$2"
out="$3"

case "$target" in
  x86_64-unknown-linux-gnu) arch=x86_64 ;;
  aarch64-unknown-linux-gnu) arch=arm64 ;;
  *) echo "unsupported target: $target" >&2; exit 1 ;;
esac

binary="target/$target/release/vortex"
[ -x "$binary" ] || { echo "build $binary first" >&2; exit 1; }

mkdir -p "$out"
archive="$out/Vortex-$version-linux-$arch.tar.gz"
tar -czf "$archive" -C "$(dirname "$binary")" vortex
echo "$archive"
