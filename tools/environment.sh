#!/usr/bin/env bash
tools_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
[[ ! -f "$tools_dir/local.env" ]] || source "$tools_dir/local.env"

required_vulkan='1.4.328.1'

missing() {
  printf '%s was not found; set %s in %s/local.env\n' "$1" "$2" "$tools_dir" >&2
  exit 1
}

newest_with() {
  local marker="$1"
  shift
  [[ -d "$1" ]] || return 0
  find "$1" -mindepth 1 -maxdepth 2 -type d -exec test -e "{}/$marker" \; -print | sort -V | tail -n 1
}

if [[ -z "${VE_WINDOWS_DIR:-}" ]]; then
  profile="$(cd / && powershell.exe -NoProfile -Command '[Console]::Write($env:USERPROFILE)')"
  VE_WINDOWS_DIR="$(wslpath -u "$profile")/video-editor-build"
fi
windows_drive="$(wslpath -u "$(cd / && powershell.exe -NoProfile -Command '[Console]::Write($env:SystemDrive)')\\")"
VE_FFMPEG_DIR="${VE_FFMPEG_DIR:-$(newest_with include/libavcodec "$VE_WINDOWS_DIR/ffmpeg")}"
VE_VULKAN_DIR="${VE_VULKAN_DIR:-${windows_drive%/}/VulkanSDK/$required_vulkan}"
VE_TARGET="${VE_TARGET:-target}"
[[ -d "$VE_FFMPEG_DIR" ]] || missing 'The FFmpeg shared build' VE_FFMPEG_DIR
[[ -d "$VE_VULKAN_DIR" ]] || missing "The Vulkan SDK $required_vulkan" VE_VULKAN_DIR
VE_TARGET_DIR="$VE_WINDOWS_DIR/$VE_TARGET"
VE_PACKAGE_DIR="${VE_PACKAGE_DIR:-$VE_WINDOWS_DIR/package}"
