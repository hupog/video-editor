#!/usr/bin/env bash
set -euo pipefail
[[ $# -ge 2 ]] || { printf 'usage: %s <crate-dir> <powershell command>\n' "$(basename "$0")" >&2; exit 2; }
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
crate="$1"
shift
source "$root/tools/environment.sh"
mirror="$VE_WINDOWS_DIR/video-editor"
mkdir -p "$mirror"
rsync -a --delete --exclude target --exclude out --exclude .git --exclude media "$root/spikes/" "$mirror/spikes/"
cd "$mirror/spikes/$crate"
ffmpeg_root="$(wslpath -w "$VE_FFMPEG_DIR")"
prelude="\$ErrorActionPreference='Continue'; [Console]::OutputEncoding=[Text.Encoding]::UTF8; \$env:FFMPEG_DIR='$ffmpeg_root'; \$env:LIBCLANG_PATH=\"\$env:ProgramFiles\\LLVM\\bin\"; \$env:PATH=\"$ffmpeg_root\\bin;\$env:USERPROFILE\\.cargo\\bin;\$env:PATH\";"
exec powershell.exe -NoProfile -Command "$prelude $*; exit \$LASTEXITCODE"
