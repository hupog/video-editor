#!/usr/bin/env bash
set -euo pipefail
[[ $# -ge 1 ]] || { printf 'usage: %s <powershell command>\n' "$(basename "$0")" >&2; exit 2; }
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
mirror='/mnt/c/Users/hugog/dev/video-editor/app'
mkdir -p "$mirror"
rsync -a --delete --exclude target --exclude .git --exclude spikes --exclude graphify-out "$root/" "$mirror/"
cd "$mirror"
ffmpeg_root="$(wslpath -w "$(find /mnt/c/Users/hugog/tools/ffmpeg-9.1-lgpl-shared -mindepth 1 -maxdepth 1 -type d | head -n 1)")"
vulkan_root="$(wslpath -w "$(find /mnt/c/VulkanSDK -mindepth 1 -maxdepth 1 -type d | sort -V | tail -n 1)")"
prelude="\$ErrorActionPreference='Continue'; [Console]::OutputEncoding=[Text.Encoding]::UTF8;"
prelude+=" \$env:FFMPEG_DIR='$ffmpeg_root'; \$env:VULKAN_SDK='$vulkan_root';"
prelude+=" \$env:LIBCLANG_PATH=\"\$env:ProgramFiles\\LLVM\\bin\"; \$env:CARGO_TARGET_DIR='C:\\Users\\hugog\\dev\\${VE_TARGET:-ve-target}';"
prelude+=" \$tools=\"\${env:ProgramFiles(x86)}\\Microsoft Visual Studio\\2022\\BuildTools\\Common7\\IDE\\CommonExtensions\\Microsoft\\CMake\";"
prelude+=" \$env:CMAKE_GENERATOR='Ninja';"
prelude+=" \$env:PATH=\"$ffmpeg_root\\bin;$vulkan_root\\Bin;\$tools\\CMake\\bin;\$tools\\Ninja;\$env:USERPROFILE\\.cargo\\bin;\$env:PATH\";"
exec powershell.exe -NoProfile -Command "$prelude $*; exit \$LASTEXITCODE"
