#!/usr/bin/env bash
set -euo pipefail
[[ $# -eq 2 ]] || { printf 'usage: %s <built programs folder> <output folder>\n' "$(basename "$0")" >&2; exit 2; }
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
built="$1"
output="$2"
version="$("$root/tools/version.sh")"
app="$output/Video Editor.app"
contents="$app/Contents"
rm -rf "$app"
mkdir -p "$contents/MacOS" "$contents/Frameworks" "$contents/Resources/licenses"
cp "$built/video-editor-desktop" "$built/video-editor" "$contents/MacOS/"
cp -a "$FFMPEG_DIR"/lib/*.dylib "$contents/Frameworks/"
cp "$FFMPEG_DIR/LICENSE.txt" "$contents/Resources/licenses/FFmpeg.txt"
cp "$root"/tools/licenses/*.txt "$contents/Resources/licenses/"
cp "$root/crates/render/fonts/OFL.txt" "$contents/Resources/licenses/Poppins.txt"
cp "$root/crates/media-analysis/models/LICENSE-yunet.txt" "$contents/Resources/licenses/YuNet.txt"
(cd "$root" && cargo xtask licenses aarch64-apple-darwin) > "$contents/Resources/licenses/Rust.txt"
sed "s/@VERSION@/$version/g" "$root/tools/Info.plist" > "$contents/Info.plist"
plutil -lint "$contents/Info.plist"
for program in "$contents"/MacOS/*; do
  install_name_tool -add_rpath '@executable_path/../Frameworks' "$program"
done
codesign --force --deep --sign - "$app"
codesign --verify --deep --strict "$app"
"$contents/MacOS/video-editor" --version
disk="$output/video-editor-v$version-macos-arm64.dmg"
rm -f "$disk"
hdiutil create -quiet -volname 'Video Editor' -srcfolder "$app" -format UDZO "$disk"
(cd "$output" && shasum -a 256 "$(basename "$disk")" > "$(basename "$disk").sha256")
printf '%s\n' "$disk"
