#!/usr/bin/env bash
set -euo pipefail

# Verifies the packaged macOS Taktlicht.app and embedded TaktlichtSaver.appex bundle:
# valid code signatures, App Sandbox + Metal + localhost bridge entitlements, extension point,
# required ObjC principal/view-controller classes, icons/thumbnails, and linked FFI symbols.

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

APP="target/release/Taktlicht.app"
APPEX="$APP/Contents/PlugIns/TaktlichtSaver.appex"
PLIST="$APPEX/Contents/Info.plist"
BIN="$APPEX/Contents/MacOS/TaktlichtSaver"

fail() {
  echo "FAIL: $*" >&2
  exit 1
}

[[ -d "$APP" ]] || fail "$APP not found (run ./build.sh --app first)"
[[ -d "$APPEX" ]] || fail "$APPEX missing inside Taktlicht.app"
[[ -x "$BIN" ]] || fail "$BIN executable missing"

codesign --verify --deep --strict "$APP" || fail "code signature verification failed"

ENT="$(codesign -d --entitlements :- "$APPEX" 2>/dev/null || true)"
grep -q "com.apple.security.app-sandbox" <<<"$ENT" || fail "appex missing app-sandbox entitlement"
grep -q "com.apple.CARenderServer" <<<"$ENT" || fail "appex missing CARenderServer mach exception"
grep -q "com.apple.security.network.server" <<<"$ENT" || fail "appex missing network.server entitlement"

EXT_POINT="$(plutil -extract NSExtension.NSExtensionPointIdentifier raw "$PLIST")"
[[ "$EXT_POINT" == "com.apple.screensaver" ]] || fail "unexpected extension point: $EXT_POINT"

BIN_STRINGS="$(strings -a "$BIN")"
for key in \
  NSExtension.NSExtensionPrincipalClass \
  ScreenSaverViewControllerClass \
  ScreenSaverConfigurationSheetViewControllerClass; do
  cls="$(plutil -extract "$key" raw "$PLIST")"
  grep -qx "$cls" <<<"$BIN_STRINGS" || fail "$key: ObjC class $cls not found in binary"
done

grep -q "taktlicht.prims.wgsl" <<<"$BIN_STRINGS" \
  || fail "libtaktlicht_ffi shaders missing from appex binary"
nm -gU "$BIN" 2>/dev/null | grep -q "taktlicht_engine_create_metal" \
  || fail "libtaktlicht_ffi FFI symbols missing from appex binary"

[[ -s "$APP/Contents/Resources/AppIcon.icns" ]] || fail "AppIcon.icns missing"
[[ -s "$APPEX/Contents/Resources/thumbnail.png" ]] || fail "thumbnail.png missing"
[[ -s "$APPEX/Contents/Resources/thumbnail@2x.png" ]] || fail "thumbnail@2x.png missing"

echo "==> Taktlicht.app + TaktlichtSaver.appex verified OK ($(lipo -archs "$BIN"))"
