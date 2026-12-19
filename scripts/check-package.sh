#!/usr/bin/env bash
# Checks a built desktop archive against packaging/manifest.txt: every listed file is
# present and not empty, the programs are executable, and the bundled Rust Anything
# reports the pinned version.
# Usage: scripts/check-package.sh ARCHIVE [.exe]
set -euo pipefail
archive="$1"
exe="${2:-}"
root="$(cd "$(dirname "$0")/.." && pwd)"
manifest="$root/packaging/manifest.txt"
dir="$(mktemp -d)"
trap 'rm -rf "$dir"' EXIT
case "$archive" in
  *.zip) unzip -q "$archive" -d "$dir" ;;
  *.tar.gz) tar xzf "$archive" -C "$dir" ;;
  *) echo "Unknown archive type: $archive" >&2; exit 2 ;;
esac
fail=0
want=""
while IFS= read -r line; do
  line="${line%$'\r'}"
  case "$line" in
    '' | '#'*) continue ;;
    'cli-version '*) want="${line#cli-version }"; continue ;;
  esac
  path="${line//\{exe\}/$exe}"
  if [[ ! -f "$dir/$path" || ! -s "$dir/$path" ]]; then
    echo "missing or empty: $path" >&2
    fail=1
  fi
done < "$manifest"
for program in "rustify-ra$exe" "rust-anything$exe"; do
  if [[ -z "$exe" && -f "$dir/$program" && ! -x "$dir/$program" ]]; then
    echo "not executable: $program" >&2
    fail=1
  fi
done
if [[ -f "$dir/rust-anything$exe" && -n "$want" ]]; then
  got="$("$dir/rust-anything$exe" --version 2>&1 || true)"
  if [[ "$got" != *"$want"* ]]; then
    echo "bundled rust-anything reports \"$got\", expected $want" >&2
    fail=1
  fi
fi
if [[ "$fail" != 0 ]]; then
  exit 1
fi
echo "$(basename "$archive"): all files in packaging/manifest.txt present, Rust Anything $want."
