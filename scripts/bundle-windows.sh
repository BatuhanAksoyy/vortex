#!/usr/bin/env bash
# Packs a release build of Vortex for Windows into two release assets:
#   Vortex-<version>-windows-<arch>.zip        vortex.exe at its top; the
#                                              in-app updater looks for it
#   Vortex-<version>-windows-<arch>-setup.exe  the installer
#                                              (scripts/windows-setup.iss)
# Runs in Git Bash; the zip is made with Windows' own PowerShell, the
# installer with Inno Setup 6 (`iscc` on PATH, or set ISCC).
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

iscc="${ISCC:-$(command -v iscc || true)}"
for candidate in "${LOCALAPPDATA:-}/Programs/Inno Setup 6/ISCC.exe" \
  "${PROGRAMFILES:-}/Inno Setup 6/ISCC.exe" "${PROGRAMFILES:-} (x86)/Inno Setup 6/ISCC.exe"; do
  [ -n "$iscc" ] && break
  [ -f "$candidate" ] && iscc="$candidate"
done
[ -n "$iscc" ] || { echo "install Inno Setup 6 or set ISCC" >&2; exit 1; }

mkdir -p "$out"
archive="$out/Vortex-$version-windows-$arch.zip"
rm -f "$archive"
powershell.exe -NoProfile -NonInteractive -Command \
  "Compress-Archive -Path '$(cygpath -w "$binary")' -DestinationPath '$(cygpath -w "$archive")'"
echo "$archive"

"$iscc" -Q "-DVersion=$version" "-DArch=$arch" "-DBinary=$(cygpath -wa "$binary")" \
  "-O$(cygpath -wa "$out")" "$(cygpath -w scripts/windows-setup.iss)"
echo "$out/Vortex-$version-windows-$arch-setup.exe"
