#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
version="$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml")"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]] || { printf 'the version in Cargo.toml is not SemVer: %s\n' "$version" >&2; exit 1; }
if [[ "${1:-}" == --require-new ]]; then
  newest="$(git -C "$root" tag --list 'v*' | sed 's/^v//' | sort -V | tail -n 1)"
  if [[ -n "$newest" && ( "$version" == "$newest" || "$(printf '%s\n' "$version" "$newest" | sort -V | tail -n 1)" != "$version" ) ]]; then
    printf 'version %s is not newer than %s; raise it in Cargo.toml\n' "$version" "$newest" >&2
    exit 1
  fi
fi
printf '%s\n' "$version"
