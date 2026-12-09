#!/usr/bin/env bash
# Builds assets/windows/Vortex.ico from the app icon's PNGs. An icon file
# may hold PNG images as they are: a header, one entry per size, then the
# images.
#
#   scripts/windows-icon.sh
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
sizes=(16 32 48 64 128 256)
out=assets/windows/Vortex.ico
mkdir -p "$(dirname "$out")"

# `value` as `bytes` little-endian bytes.
le() {
  local value=$1 bytes=$2 i
  for ((i = 0; i < bytes; i++)); do
    printf "\x$(printf %02x $(((value >> (8 * i)) & 255)))"
  done
}

{
  le 0 2
  le 1 2
  le "${#sizes[@]}" 2
  offset=$((6 + 16 * ${#sizes[@]}))
  for size in "${sizes[@]}"; do
    png=assets/brand/app-icon-dark/$size.png
    length=$(wc -c < "$png")
    # 256 is written as 0.
    le $((size % 256)) 1
    le $((size % 256)) 1
    le 0 1
    le 0 1
    le 1 2
    le 32 2
    le "$length" 4
    le "$offset" 4
    offset=$((offset + length))
  done
  for size in "${sizes[@]}"; do
    cat "assets/brand/app-icon-dark/$size.png"
  done
} > "$out"
echo "$out"
