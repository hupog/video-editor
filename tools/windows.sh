#!/usr/bin/env bash
set -euo pipefail
[[ $# -ge 1 ]] || { printf 'usage: %s <powershell command>\n' "$(basename "$0")" >&2; exit 2; }
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
source "$root/tools/environment.sh"
mirror="$VE_WINDOWS_DIR/${VE_SOURCE:-video-editor-source}"
mkdir -p "$mirror"
[[ -n "${SKIP_SYNC:-}" ]] || rsync -a --delete --exclude target --exclude .git --exclude spikes --exclude graphify-out --exclude local.env "$root/" "$mirror/"
cd "$mirror"
ffmpeg_root="$(wslpath -w "$VE_FFMPEG_DIR")"
vulkan_root="$(wslpath -w "$VE_VULKAN_DIR")"
prelude="\$ErrorActionPreference='Continue'; [Console]::OutputEncoding=[Text.Encoding]::UTF8;"
prelude+=" \$env:FFMPEG_DIR='$ffmpeg_root'; \$env:VULKAN_SDK='$vulkan_root';"
prelude+=" \$env:LIBCLANG_PATH=\"\$env:ProgramFiles\\LLVM\\bin\"; \$env:CARGO_TARGET_DIR='$(wslpath -w "$VE_WINDOWS_DIR")\\$VE_TARGET';"
prelude+=" \$tools=\"\${env:ProgramFiles(x86)}\\Microsoft Visual Studio\\2022\\BuildTools\\Common7\\IDE\\CommonExtensions\\Microsoft\\CMake\";"
prelude+=" \$env:CMAKE_GENERATOR='Ninja';"
prelude+=" \$env:CARGO_ENCODED_RUSTFLAGS=(\"--remap-path-prefix=\$env:USERPROFILE\\.cargo=cargo\", '--remap-path-prefix=$(wslpath -w "$VE_WINDOWS_DIR")=build') -join [char]0x1f;"
prelude+=" \$env:PATH=\"$ffmpeg_root\\bin;$vulkan_root\\Bin;\$tools\\CMake\\bin;\$tools\\Ninja;\$env:USERPROFILE\\.cargo\\bin;\$env:PATH\";"
exec powershell.exe -NoProfile -Command "$prelude $*; exit \$LASTEXITCODE"
