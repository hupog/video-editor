#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
source "$root/tools/environment.sh"
export VE_TARGET
"$root/tools/windows.sh" 'cargo build --quiet --release -p app-desktop -p app-cli'
mkdir -p "$VE_PACKAGE_DIR"
cp "$VE_TARGET_DIR/release/video-editor-desktop.exe" "$VE_TARGET_DIR/release/video-editor.exe" "$VE_FFMPEG_DIR"/bin/*.dll "$VE_PACKAGE_DIR/"
mkdir -p "$VE_PACKAGE_DIR/licenses"
cp "$VE_FFMPEG_DIR/LICENSE.txt" "$VE_PACKAGE_DIR/licenses/FFmpeg.txt"
cp "$root"/tools/licenses/*.txt "$VE_PACKAGE_DIR/licenses/"
cp "$root/crates/media-analysis/models/LICENSE-yunet.txt" "$VE_PACKAGE_DIR/licenses/YuNet.txt"
cp "$root/crates/render/fonts/OFL.txt" "$VE_PACKAGE_DIR/licenses/Poppins.txt"
(cd "$root" && cargo xtask licenses) > "$VE_PACKAGE_DIR/licenses/Rust.txt"
printf 'packaged in %s\n' "$VE_PACKAGE_DIR"
