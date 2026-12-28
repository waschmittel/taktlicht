#!/usr/bin/env bash
set -euo pipefail

# Packages a self-contained macOS Taktlicht.app bundle at target/release/Taktlicht.app.
# By default, embeds the native TaktlichtSaver.appex screensaver extension linked to libtaktlicht_ffi.a.
# Pass --standalone-only to build a pure standalone (non-screensaver) Taktlicht.app without .appex.
#
# Usage:
#   ./scripts/package-macos-app.sh                    # Builds release binary, libtaktlicht_ffi.a, tap helper, and .app/.appex
#   ./scripts/package-macos-app.sh --no-build         # Packages existing release artifacts
#   ./scripts/package-macos-app.sh --standalone-only  # Packages standalone Taktlicht.app without TaktlichtSaver.appex
#   SIGN_ID="Developer ID Application: ..." ./scripts/package-macos-app.sh

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "Error: package-macos-app.sh can only be run on macOS." >&2
  exit 1
fi

NO_BUILD=0
STANDALONE_ONLY=0
for arg in "$@"; do
  case "$arg" in
    --no-build) NO_BUILD=1 ;;
    --standalone-only) STANDALONE_ONLY=1 ;;
    -h|--help)
      sed -n '4,12p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *)
      echo "Unknown option: $arg" >&2
      exit 1
      ;;
  esac
done

if [[ "$NO_BUILD" -eq 0 ]]; then
  "$ROOT_DIR/build.sh" --skip-tests
fi

BIN="target/release/taktlicht"
TAP="macos/taktlicht_tap"
NOWPLAYING="macos/libtaktlicht_nowplaying.dylib"
FFI_LIB="target/release/libtaktlicht_ffi.a"

if [[ "$STANDALONE_ONLY" -eq 0 ]]; then
  echo "==> Building libtaktlicht_ffi.a (release)..."
  cargo build --release -p taktlicht-ffi
  REQUIRED=("$BIN" "$TAP" "$NOWPLAYING" "$FFI_LIB")
else
  REQUIRED=("$BIN" "$TAP" "$NOWPLAYING")
fi

for req in "${REQUIRED[@]}"; do
  if [[ ! -f "$req" ]]; then
    echo "Error: $req not found. Run ./build.sh first." >&2
    exit 1
  fi
done

ARCH="$(uname -m)"
VERSION="$(awk -F'"' '/^version *=/{print $2; exit}' Cargo.toml)"
APP_DIR="target/release/Taktlicht.app"
APPEX_DIR="$APP_DIR/Contents/PlugIns/TaktlichtSaver.appex"
ASSET_TMP="target/release/taktlicht-assets-tmp"

rm -rf "$APP_DIR" "$ASSET_TMP"
mkdir -p \
  "$APP_DIR/Contents/MacOS" \
  "$APP_DIR/Contents/Resources" \
  "$ASSET_TMP"

echo "==> Generating OLED app icon and Screen Saver picker thumbnails..."
swiftc -O -warnings-as-errors \
  -module-cache-path /tmp/swift-module-cache \
  macos/saver/make-assets.swift -o "$ASSET_TMP/make-assets" \
  -framework AppKit -framework Foundation
"$ASSET_TMP/make-assets" "$ASSET_TMP" "$ROOT_DIR/assets/icon.png"

if [[ "$STANDALONE_ONLY" -eq 0 ]]; then
  mkdir -p "$APPEX_DIR/Contents/MacOS" "$APPEX_DIR/Contents/Resources"
  echo "==> Compiling native macOS Screen Saver extension (TaktlichtSaver.appex, $ARCH)..."
  swiftc -O -warnings-as-errors \
    -module-cache-path /tmp/swift-module-cache \
    -module-name TaktlichtSaver \
    -target "${ARCH}-apple-macos14.2" \
    -parse-as-library \
    -application-extension \
    -import-objc-header macos/saver/BridgingHeader.h \
    macos/saver/AudioBridgeReceiver.swift \
    macos/saver/ConfigSheet.swift \
    macos/saver/TaktlichtSaverView.swift \
    macos/saver/TaktlichtExtension.swift \
    "$FFI_LIB" \
    -framework ScreenSaver \
    -framework AppKit \
    -framework Metal \
    -framework QuartzCore \
    -framework CoreGraphics \
    -framework CoreFoundation \
    -framework IOKit \
    -framework Foundation \
    -Xlinker -e -Xlinker _NSExtensionMain \
    -o "$APPEX_DIR/Contents/MacOS/TaktlichtSaver"

  cp macos/saver/Info.plist "$APPEX_DIR/Contents/Info.plist"
  plutil -replace CFBundleShortVersionString -string "${VERSION}" "$APPEX_DIR/Contents/Info.plist"
  cp "$ASSET_TMP/thumbnail.png" "$ASSET_TMP/thumbnail@2x.png" "$APPEX_DIR/Contents/Resources/"
fi

cp "$BIN" "$APP_DIR/Contents/MacOS/taktlicht"
cp "$TAP" "$APP_DIR/Contents/MacOS/taktlicht_tap"
cp "$NOWPLAYING" "$APP_DIR/Contents/MacOS/libtaktlicht_nowplaying.dylib"
chmod +x "$APP_DIR/Contents/MacOS/taktlicht" "$APP_DIR/Contents/MacOS/taktlicht_tap"
cp "$ASSET_TMP/AppIcon.icns" "$APP_DIR/Contents/Resources/AppIcon.icns"

cat > "$APP_DIR/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleDisplayName</key>
    <string>Taktlicht</string>
    <key>CFBundleExecutable</key>
    <string>taktlicht</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>CFBundleIdentifier</key>
    <string>dev.taktlicht.app</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>Taktlicht</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>${VERSION}</string>
    <key>CFBundleVersion</key>
    <string>1</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.music</string>
    <key>LSMinimumSystemVersion</key>
    <string>14.2</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSAudioCaptureUsageDescription</key>
    <string>Taktlicht visualizes real-time system audio on your display. Audio is analyzed locally and never recorded or transmitted.</string>
</dict>
</plist>
PLIST

rm -rf "$ASSET_TMP"

# Sign inside-out (never --deep on the outer app, which would strip the extension's sandbox entitlements).
SIGN_ID="${SIGN_ID:--}"
codesign --force --sign "$SIGN_ID" "$APP_DIR/Contents/MacOS/taktlicht_tap"
codesign --force --sign "$SIGN_ID" "$APP_DIR/Contents/MacOS/libtaktlicht_nowplaying.dylib"
if [[ "$STANDALONE_ONLY" -eq 0 ]]; then
  codesign --force --sign "$SIGN_ID" --entitlements macos/saver/Extension.entitlements "$APPEX_DIR"
fi
codesign --force --sign "$SIGN_ID" "$APP_DIR"

if [[ "$STANDALONE_ONLY" -eq 0 ]]; then
  echo "==> Packaged $APP_DIR + embedded TaktlichtSaver.appex (v${VERSION}, ${ARCH})"
else
  echo "==> Packaged standalone $APP_DIR without Screen Saver extension (v${VERSION}, ${ARCH})"
fi
