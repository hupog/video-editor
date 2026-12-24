#!/usr/bin/env bash
set -euo pipefail
quoted=''
for argument in "$@"; do
  quoted+=" '${argument//\'/\'\'}'"
done
export SKIP_SYNC=1
exec "$(dirname "${BASH_SOURCE[0]}")/windows.sh" \
  "\$env:VIDEO_EDITOR_DATA_DIR='C:\\Users\\hugog\\dev\\video-editor-data';" \
  "\$env:VIDEO_EDITOR_SPEECH_MODEL='C:\\Users\\hugog\\dev\\video-editor-models\\ggml-large-v3-turbo-q5_0.bin';" \
  "\$env:VIDEO_EDITOR_ASSISTANT='${VIDEO_EDITOR_ASSISTANT:-ollama}'; \$env:VIDEO_EDITOR_ASSISTANT_MODEL='${VIDEO_EDITOR_ASSISTANT_MODEL:-gemma4:12b}';" \
  "\$env:VIDEO_EDITOR_LOG='${VIDEO_EDITOR_LOG:-warn}';" \
  "& 'C:\\Users\\hugog\\dev\\${VE_TARGET:-ve-target-ai}\\release\\${APP:-video-editor}.exe'$quoted"
