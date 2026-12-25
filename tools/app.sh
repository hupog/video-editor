#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
source "$root/tools/environment.sh"
quoted=''
for argument in "$@"; do
  quoted+=" '${argument//\'/\'\'}'"
done
settings=''
for name in VIDEO_EDITOR_CONFIG_DIR VIDEO_EDITOR_DATA_DIR VIDEO_EDITOR_SPEECH_MODEL VIDEO_EDITOR_OLLAMA_URL VIDEO_EDITOR_LOG; do
  [[ -z "${!name:-}" ]] || settings+="\$env:$name='${!name//\'/\'\'}'; "
done
export SKIP_SYNC=1 VE_TARGET
exec "$root/tools/windows.sh" "$settings& '$(wslpath -w "$VE_TARGET_DIR")\\release\\${APP:-video-editor}.exe'$quoted"
