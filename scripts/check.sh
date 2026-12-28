#!/usr/bin/env bash
set -euo pipefail

# Full local CI quality gate for Taktlicht.

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

if [[ "$(uname -s)" == "Darwin" ]]; then
  echo "==> Checking macos/taktlicht_tap.swift (-warnings-as-errors)..."
  swiftc -O -warnings-as-errors \
    -module-cache-path /tmp/swift-module-cache \
    macos/taktlicht_tap.swift -o macos/taktlicht_tap \
    -framework CoreAudio -framework Foundation
fi

echo "==> cargo fmt --check"
cargo fmt --check

echo "==> cargo clippy --workspace --all-targets -- -D warnings"
cargo clippy --workspace --all-targets -- -D warnings

echo "==> cargo test --workspace"
cargo test --workspace

echo "==> All checks passed."
