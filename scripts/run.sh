#!/usr/bin/env bash
set -euo pipefail

# Convenience launcher: ensures the macOS Core Audio tap helper is up to date, then runs Taktlicht.
# Usage:
#   ./scripts/run.sh [--fullscreen] [-v 30] [-p synthwave] [-d crt-phosphor] [--demo]

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

if [[ "$(uname -s)" == "Darwin" ]]; then
  if [[ ! -x "macos/taktlicht_tap" || "macos/taktlicht_tap.swift" -nt "macos/taktlicht_tap" ]]; then
    echo "==> Compiling macos/taktlicht_tap..."
    swiftc -O -warnings-as-errors \
      -module-cache-path /tmp/swift-module-cache \
      macos/taktlicht_tap.swift -o macos/taktlicht_tap \
      -framework CoreAudio -framework Foundation
  fi
  if [[ ! -f "macos/libtaktlicht_nowplaying.dylib" || "macos/taktlicht_nowplaying.swift" -nt "macos/libtaktlicht_nowplaying.dylib" ]]; then
    echo "==> Compiling macos/libtaktlicht_nowplaying.dylib..."
    swiftc -O -warnings-as-errors -emit-library \
      -module-cache-path /tmp/swift-module-cache \
      macos/taktlicht_nowplaying.swift -o macos/libtaktlicht_nowplaying.dylib \
      -framework AppKit -framework CoreGraphics -framework Foundation
  fi
fi

exec cargo run --release -p taktlicht-desktop -- "$@"
