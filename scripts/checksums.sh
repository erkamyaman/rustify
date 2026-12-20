#!/bin/sh
# Writes and verifies SHA256SUMS for the desktop archives in a folder.
#   scripts/checksums.sh write DIR    hash every rustify-ra-*.tar.gz and .zip, then verify the list
#   scripts/checksums.sh verify DIR   check SHA256SUMS against the archives in DIR
# verify fails on a changed archive, a missing one, or an archive the list does not name.
set -eu

mode="${1:-}"
dir="${2:-}"
if [ -z "$dir" ] || [ ! -d "$dir" ]; then
  echo "usage: $0 write|verify DIR" >&2
  exit 2
fi
cd "$dir"

hash_files() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$@"; else shasum -a 256 "$@"; fi
}
check_list() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum -c SHA256SUMS; else shasum -a 256 -c SHA256SUMS; fi
}

archives() {
  for f in rustify-ra-*.tar.gz rustify-ra-*.zip; do
    [ -f "$f" ] && printf '%s\n' "$f"
  done
}

verify() {
  [ -s SHA256SUMS ] || { echo "SHA256SUMS is missing or empty" >&2; return 1; }
  found="$(archives | sort)"
  [ -n "$found" ] || { echo "no rustify-ra-* archives to check" >&2; return 1; }
  listed="$(sed 's/^[^ ]*[ *]*//' SHA256SUMS | sort)"
  if [ "$found" != "$listed" ]; then
    echo "SHA256SUMS does not list exactly these archives:" >&2
    echo "$found" >&2
    return 1
  fi
  check_list
}

case "$mode" in
  write)
    [ -n "$(archives)" ] || { echo "no rustify-ra-* archives in $dir" >&2; exit 1; }
    archives | sort | while IFS= read -r f; do hash_files "$f"; done >SHA256SUMS
    verify
    ;;
  verify) verify ;;
  *) echo "usage: $0 write|verify DIR" >&2; exit 2 ;;
esac
