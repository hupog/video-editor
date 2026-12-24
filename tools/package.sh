#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
target="${VE_TARGET:-ve-target-ai}"
app='/mnt/c/Users/hugog/dev/video-editor-app'
VE_TARGET="$target" "$root/tools/windows.sh" 'cargo build --quiet --release -p app-desktop -p app-cli'
mkdir -p "$app"
cp "/mnt/c/Users/hugog/dev/$target/release/video-editor-desktop.exe" "/mnt/c/Users/hugog/dev/$target/release/video-editor.exe" "$app/"
find /mnt/c/Users/hugog/tools/ffmpeg-9.1-lgpl-shared -path '*/bin/*.dll' -exec cp {} "$app/" \;
cat > "$app/iniciar.cmd" <<'CMD'
@echo off
set VIDEO_EDITOR_DATA_DIR=C:\Users\hugog\dev\video-editor-data
set VIDEO_EDITOR_SPEECH_MODEL=C:\Users\hugog\dev\video-editor-models\ggml-large-v3-turbo-q5_0.bin
if not defined VIDEO_EDITOR_ASSISTANT set VIDEO_EDITOR_ASSISTANT=ollama
start "" "%~dp0video-editor-desktop.exe"
CMD
sed -i 's/$/\r/' "$app/iniciar.cmd"
printf 'packaged in %s\n' "$app"
