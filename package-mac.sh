#!/bin/sh
set -eu
: "${RUST_ANYTHING_BIN:?Set RUST_ANYTHING_BIN to the tested local CLI}"
app="${1:-$PWD/target/Rustify.app}"
if test -e "$app"; then echo "Choose an unused .app path" >&2; exit 1; fi
cargo build --release --locked
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "${CARGO_TARGET_DIR:-target}/release/rustify-ra" "$app/Contents/MacOS/"
cp "$RUST_ANYTHING_BIN" "$app/Contents/MacOS/rust-anything"
cp assets/Rustify.icns "$app/Contents/Resources/"
cp LICENSE RUST-ANYTHING-LICENSE.txt "$app/Contents/Resources/"
cp assets/fonts/OFL-*.txt "$app/Contents/Resources/"
cp assets/tools/LICENSE.txt "$app/Contents/Resources/LobeHub-LICENSE.txt"
cat >"$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Rustify</string>
<key>CFBundleIdentifier</key><string>dev.erkamyaman.rustify.preview</string>
<key>CFBundleExecutable</key><string>rustify-ra</string>
<key>CFBundleIconFile</key><string>Rustify.icns</string>
<key>CFBundleVersion</key><string>7</string>
<key>CFBundleShortVersionString</key><string>0.4.0</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
plutil -lint "$app/Contents/Info.plist"
# Ad hoc signing needs no credentials. For a download that opens on other Macs, set
# RUSTIFY_SIGN_IDENTITY to a "Developer ID Application" identity in your keychain (name or SHA-1):
# the hardened runtime and a secure timestamp are required for notarization.
if test -n "${RUSTIFY_SIGN_IDENTITY:-}"; then
  set -- --options runtime --timestamp --sign "$RUSTIFY_SIGN_IDENTITY"
else
  set -- --sign -
fi
# Nested code first: signing the app seals the signatures of everything inside it.
codesign --force "$@" "$app/Contents/MacOS/rust-anything"
codesign --force "$@" "$app"
codesign --verify --deep --strict --verbose=2 "$app"
