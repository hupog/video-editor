#!/usr/bin/env bash
set -euo pipefail
[[ $# -eq 1 ]] || { printf 'usage: %s <log file>\n' "$(basename "$0")" >&2; exit 2; }
[[ -f "$1" ]] || { printf 'there is no log to explain\n'; exit 0; }
publish() {
  local text
  text="$(tr -d '\r' | cut -c1-300)"
  text="${text:0:3600}"
  text="${text//'%'/%25}"
  printf '::error title=%s::%s\n' "$1" "${text//$'\n'/%0A}"
}
{ grep -aiE '(^|[^a-z_-])(error|fatal|panicked|cannot|not found|no such|unresolved|failed)([^a-z_-]|$)' "$1" || true; } | awk '!seen[$0]++' | head -n 30 | publish 'What failed'
tail -n 30 "$1" | publish 'End of the log'
