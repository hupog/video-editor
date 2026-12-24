#!/usr/bin/env bash
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
video='--video MEDIA\proxy1080.mp4'
layers='--layers MEDIA\layer1.mp4,MEDIA\layer2.mp4'
declare -A cases=(
  [as]="$video --clips 50 --seek-storm 100 --seconds 24"
  [a1]="--clips 500 --scroll --seconds 20"
  [a2]="--clips 2000 --scroll --seconds 15"
  [a3]="$video --seconds 60"
  [a4]="$video --clips 500 --scroll --seconds 30"
  [a6]="$video --clips 500 --disturb --seconds 30 --screenshot out\a6.png"
  [a8]="$video $layers --clips 500 --seconds 30"
  [a9]="$video --clips 2000 --drag --seconds 15"
)
for name in "$@"; do
  "$here/../tools/win.sh" ui-iced "powershell -ExecutionPolicy Bypass -File .\\run.ps1 -Name $name -Arguments '${cases[$name]}' | Select-String 'exit|underruns|timeout'"
done
