#!/bin/sh
# Checks a built desktop package against scripts/package-manifest.txt:
#   scripts/check-package.sh ARCHIVE        a .tar.gz or .zip from the desktop workflow; extracted first
#   scripts/check-package.sh FOLDER [exe]   an extracted archive ("exe" for the Windows layout)
#   scripts/check-package.sh Rustify.app    a Mac bundle made by package-mac.sh
# It fails if a listed file is missing or empty, a copied file differs from its repository source,
# an archive holds a file the manifest does not list, or the bundled rust-anything --version is not
# the version .github/workflows/desktop.yml downloads.
# Environment: PINNED_CLI_VERSION overrides the version read from the workflow; SOURCE_ROOT is the
# repository the copies are compared with (default: this checkout).
set -eu

root="$(cd "$(dirname "$0")/.." && pwd)"
source_root="${SOURCE_ROOT:-$root}"
manifest="$root/scripts/package-manifest.txt"
workflow="$root/.github/workflows/desktop.yml"

fail() {
  echo "FAIL: $*" >&2
  exit 1
}

target="${1:-}"
[ -n "$target" ] || fail "usage: $0 ARCHIVE|FOLDER [exe]|APP"
[ -e "$target" ] || fail "$target does not exist"

exe=""
tmp=""
trap '[ -z "$tmp" ] || rm -rf "$tmp"' EXIT
if [ -f "$target" ]; then
  tmp="$(mktemp -d)"
  case "$target" in
    *.tar.gz) tar xzf "$target" -C "$tmp" ;;
    *.zip)
      exe=".exe"
      if command -v 7z >/dev/null 2>&1; then 7z x -y "-o$tmp" "$target" >/dev/null; else unzip -q "$target" -d "$tmp"; fi
      ;;
    *) fail "$target is not a .tar.gz or .zip archive" ;;
  esac
  pkg="$tmp"
  section="archive"
else
  pkg="$target"
  case "$target" in
    *.app | *.app/) section="mac-app" ;;
    *)
      section="archive"
      [ "${2:-}" != exe ] || exe=".exe"
      ;;
  esac
fi

pin="${PINNED_CLI_VERSION:-}"
if [ -z "$pin" ]; then
  pin="$(grep -oE 'releases/download/v[0-9]+\.[0-9]+\.[0-9]+' "$workflow" | head -1 | sed 's|.*/v||')"
fi
[ -n "$pin" ] || fail "could not read the pinned Rust Anything version from $workflow"

# The manifest's lines for this section: "path [source]" with {exe} filled in.
entries="$(tr -d '\r' <"$manifest" | awk -v want="[$section]" '
  /^\[/ { on = ($0 == want); next }
  on && NF && $1 !~ /^#/ { print }
' | sed "s/{exe}/$exe/g")"
[ -n "$entries" ] || fail "$manifest has no [$section] entries"

problems=0
problem() {
  echo "FAIL: $*" >&2
  problems=$((problems + 1))
}

entry_file="$(mktemp)"
trap '[ -z "$tmp" ] || rm -rf "$tmp"; rm -f "$entry_file"' EXIT
printf '%s\n' "$entries" >"$entry_file"
count=0
while read -r path src; do
  count=$((count + 1))
  file="$pkg/$path"
  if [ ! -f "$file" ]; then
    problem "missing $path"
    continue
  fi
  [ -s "$file" ] || problem "$path is empty"
  if [ -n "$src" ]; then
    if [ ! -f "$source_root/$src" ]; then
      problem "$path should match $src, which does not exist"
    elif ! cmp -s "$file" "$source_root/$src"; then
      problem "$path differs from $src"
    fi
  fi
done <"$entry_file"

# An archive must not hold anything the manifest does not name.
if [ "$section" = archive ]; then
  (cd "$pkg" && find . -type f | sed 's|^\./||' | LC_ALL=C sort) >"$entry_file.found"
  awk '{ print $1 }' "$entry_file" | LC_ALL=C sort >"$entry_file.listed"
  extra="$(LC_ALL=C comm -23 "$entry_file.found" "$entry_file.listed")"
  rm -f "$entry_file.found" "$entry_file.listed"
  for path in $extra; do problem "$path is not in the manifest"; done
fi

# The bundled engine must be the version the desktop workflow downloads.
case "$section" in
  archive) cli="$pkg/rust-anything$exe" ;;
  *) cli="$pkg/Contents/MacOS/rust-anything" ;;
esac
if [ -f "$cli" ]; then
  [ "$exe" = .exe ] || [ -x "$cli" ] || problem "$cli is not executable"
  if reported="$("$cli" --version 2>&1)"; then
    found="$(printf '%s\n' "$reported" | grep -oE '[0-9]+\.[0-9]+\.[0-9]+' | head -1)"
    [ "$found" = "$pin" ] || problem "bundled rust-anything reports \"$reported\", expected version $pin"
  else
    problem "bundled rust-anything --version failed: $reported"
  fi
fi

[ "$problems" -eq 0 ] || fail "$problems problem(s) in $target"
echo "OK: $count manifest entries present in $target, bundled rust-anything is $pin"
