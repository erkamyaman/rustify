#!/bin/sh
# Notarizes a Developer ID signed Rustify.app and writes the zip to publish:
#   scripts/notarize-mac.sh Rustify.app OUT.zip
# Build the app first with RUSTIFY_SIGN_IDENTITY set (see package-mac.sh). The script uploads a zip
# of the app to Apple's notary service and waits, prints Apple's log and fails unless the result is
# Accepted, staples the ticket to the app and zips the stapled app to OUT.zip. Then it extracts
# OUT.zip into a temporary folder and checks that copy with codesign, stapler and Gatekeeper.
# Environment: an App Store Connect API key, NOTARY_KEY_PATH (the .p8 file), NOTARY_KEY_ID and
# NOTARY_ISSUER_ID. There is no unsigned mode: without them the script stops before doing anything.
set -eu

: "${NOTARY_KEY_PATH:?Set NOTARY_KEY_PATH to the App Store Connect API key file (.p8)}"
: "${NOTARY_KEY_ID:?Set NOTARY_KEY_ID to the API key ID}"
: "${NOTARY_ISSUER_ID:?Set NOTARY_ISSUER_ID to the API key issuer ID}"
app="${1:-}"
out="${2:-}"
if [ -z "$app" ] || [ -z "$out" ]; then
  echo "usage: $0 Rustify.app OUT.zip" >&2
  exit 2
fi
fail() {
  echo "FAIL: $*" >&2
  exit 1
}
[ -d "$app/Contents" ] || fail "$app is not an app bundle"
[ ! -e "$out" ] || fail "$out exists; choose an unused zip path"
[ -s "$NOTARY_KEY_PATH" ] || fail "NOTARY_KEY_PATH does not name a key file"

# Apple rejects ad hoc and self-signed apps; say so before uploading anything.
codesign --verify --deep --strict "$app"
codesign -dvv "$app" 2>&1 | grep -q '^Authority=Developer ID Application:' ||
  fail "$app is not signed with a Developer ID Application identity; set RUSTIFY_SIGN_IDENTITY and run package-mac.sh"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
notary() {
  xcrun notarytool "$@" --key "$NOTARY_KEY_PATH" --key-id "$NOTARY_KEY_ID" --issuer "$NOTARY_ISSUER_ID"
}

ditto -c -k --keepParent "$app" "$tmp/upload.zip"
notary submit "$tmp/upload.zip" --wait --timeout 1h --output-format json >"$tmp/submit.json" || true
id="$(plutil -extract id raw -o - "$tmp/submit.json" 2>/dev/null || true)"
status="$(plutil -extract status raw -o - "$tmp/submit.json" 2>/dev/null || true)"
echo "Notarization ${id:-(no submission id)}: ${status:-no status}"
if [ "$status" != Accepted ]; then
  cat "$tmp/submit.json" >&2
  [ -z "$id" ] || notary log "$id" >&2 || true
  fail "notarization was not accepted"
fi

xcrun stapler staple "$app"
ditto -c -k --keepParent "$app" "$out"

# Check what a user gets: the app as extracted from the published zip.
mkdir "$tmp/extracted"
ditto -x -k "$out" "$tmp/extracted"
copy="$tmp/extracted/$(basename "$app")"
codesign --verify --deep --strict --verbose=2 "$copy"
xcrun stapler validate "$copy"
spctl --assess --type execute -vv "$copy"
echo "OK: $out holds a notarized, stapled app that Gatekeeper accepts"
