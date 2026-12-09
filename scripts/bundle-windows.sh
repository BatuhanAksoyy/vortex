#!/usr/bin/env bash
# Packs a release build of Vortex as the release asset the in-app updater
# looks for: Vortex-<version>-windows-<arch>.zip, with vortex.exe at its
# top. Runs in Git Bash; the zip is made with Windows' own PowerShell.
#
#   scripts/bundle-windows.sh <target> <version> <out-dir>
#   e.g. scripts/bundle-windows.sh x86_64-pc-windows-msvc 0.2.0 dist
set -euo pipefail

target="$1"
version="$2"
out="$3"

case "$target" in
  x86_64-pc-windows-msvc) arch=x86_64 ;;
  aarch64-pc-windows-msvc) arch=arm64 ;;
  *) echo "unsupported target: $target" >&2; exit 1 ;;
esac

binary="target/$target/release/vortex.exe"
[ -f "$binary" ] || { echo "build $binary first" >&2; exit 1; }

mkdir -p "$out"
archive="$out/Vortex-$version-windows-$arch.zip"
rm -f "$archive"
powershell.exe -NoProfile -NonInteractive -Command \
  "Compress-Archive -Path '$(cygpath -w "$binary")' -DestinationPath '$(cygpath -w "$archive")'"
echo "$archive"
