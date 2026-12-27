#!/usr/bin/env bash
set -euo pipefail
[[ $# -eq 1 ]] || { printf 'usage: %s <install folder>\n' "$(basename "$0")" >&2; exit 2; }
target="$1"
version='9.1'
checksum='1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433'
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
curl -fsSL --retry 3 -o "$work/ffmpeg.tar.xz" "https://ffmpeg.org/releases/ffmpeg-$version.tar.xz"
printf '%s  %s\n' "$checksum" "$work/ffmpeg.tar.xz" | shasum -a 256 -c -
tar -xf "$work/ffmpeg.tar.xz" -C "$work"
cd "$work/ffmpeg-$version"
./configure --prefix="$target" --install-name-dir='@rpath' --enable-shared --disable-static \
  --disable-programs --disable-doc --disable-network --disable-autodetect \
  --enable-videotoolbox --enable-audiotoolbox --enable-zlib --extra-cflags='-mmacosx-version-min=13.0' \
  --extra-ldflags='-mmacosx-version-min=13.0'
make -j"$(sysctl -n hw.ncpu)"
make install
cp COPYING.LGPLv2.1 "$target/LICENSE.txt"
