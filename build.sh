#!/usr/bin/env bash
set -euo pipefail

# End-to-end build script for Taktlicht.
# Usage:
#   ./build.sh                  # Build tap helper (macOS), run checks/tests, build release binary
#   ./build.sh --debug          # Build debug profile instead of release
#   ./build.sh --skip-tests     # Skip fmt/clippy/test for faster local rebuilds
#   ./build.sh --app            # Also package target/release/Taktlicht.app (macOS only)

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT_DIR"

PROFILE="release"
SKIP_TESTS=0
PACKAGE_APP=0

for arg in "$@"; do
  case "$arg" in
    --debug) PROFILE="debug" ;;
    --skip-tests) SKIP_TESTS=1 ;;
    --app) PACKAGE_APP=1 ;;
    -h|--help)
      sed -n '4,10p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *)
      echo "Unknown option: $arg" >&2
      exit 1
      ;;
  esac
done

OS="$(uname -s)"

if [[ "$OS" == "Darwin" ]]; then
  echo "==> Compiling macOS Core Audio tap helper (macos/taktlicht_tap)..."
  swiftc -O -warnings-as-errors \
    -module-cache-path /tmp/swift-module-cache \
    macos/taktlicht_tap.swift -o macos/taktlicht_tap \
    -framework CoreAudio -framework Foundation
  echo "==> Compiling macOS Now Playing helper (macos/libtaktlicht_nowplaying.dylib)..."
  swiftc -O -warnings-as-errors -emit-library \
    -module-cache-path /tmp/swift-module-cache \
    macos/taktlicht_nowplaying.swift -o macos/libtaktlicht_nowplaying.dylib \
    -framework AppKit -framework CoreGraphics -framework Foundation
fi

if [[ "$SKIP_TESTS" -eq 0 ]]; then
  echo "==> Running formatting, clippy, and test suite..."
  cargo fmt --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace
fi

if [[ "$PROFILE" == "release" ]]; then
  echo "==> Building taktlicht-desktop (release)..."
  cargo build --release -p taktlicht-desktop
  OUT_DIR="target/release"
else
  echo "==> Building taktlicht-desktop (debug)..."
  cargo build -p taktlicht-desktop
  OUT_DIR="target/debug"
fi

if [[ "$OS" == "Darwin" && -f "macos/taktlicht_tap" ]]; then
  cp "macos/taktlicht_tap" "$OUT_DIR/taktlicht_tap"
  echo "==> Staged taktlicht_tap into $OUT_DIR/"
fi
if [[ "$OS" == "Darwin" && -f "macos/libtaktlicht_nowplaying.dylib" ]]; then
  cp "macos/libtaktlicht_nowplaying.dylib" "$OUT_DIR/libtaktlicht_nowplaying.dylib"
  echo "==> Staged libtaktlicht_nowplaying.dylib into $OUT_DIR/"
fi

if [[ "$PACKAGE_APP" -eq 1 ]]; then
  if [[ "$OS" != "Darwin" ]]; then
    echo "Warning: --app is only supported on macOS; skipping." >&2
  else
    "$ROOT_DIR/scripts/package-macos-app.sh" --no-build
    "$ROOT_DIR/scripts/verify-macos-appex.sh"
  fi
fi

echo "==> Done: $OUT_DIR/taktlicht"
