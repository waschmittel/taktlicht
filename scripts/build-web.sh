#!/usr/bin/env bash
set -euo pipefail

# Build Taktlicht Web (Rust -> wasm32-unknown-unknown + wasm-bindgen -> web/app/pkg/)
# and stage static preview assets into web/assets/ for local serving or GitHub Pages.
# Usage: ./scripts/build-web.sh [--debug]

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

PROFILE="release"
CARGO_FLAG="--release"
if [[ "${1:-}" == "--debug" ]]; then
  PROFILE="debug"
  CARGO_FLAG=""
fi

if ! rustup target list --installed | grep -qx "wasm32-unknown-unknown"; then
  echo "error: missing Rust target wasm32-unknown-unknown." >&2
  echo "Install with: rustup target add wasm32-unknown-unknown" >&2
  exit 1
fi

if ! command -v wasm-bindgen >/dev/null 2>&1; then
  echo "error: wasm-bindgen CLI not found on PATH." >&2
  echo "Install with: cargo install wasm-bindgen-cli --version 0.2.131 --locked" >&2
  exit 1
fi

echo "==> Building taktlicht-web ($PROFILE, wasm32-unknown-unknown)..."
cargo build -p taktlicht-web --target wasm32-unknown-unknown $CARGO_FLAG

WASM_PATH="target/wasm32-unknown-unknown/$PROFILE/taktlicht_web.wasm"
OUT_DIR="web/app/pkg"
rm -rf "$OUT_DIR"
mkdir -p "$OUT_DIR"

echo "==> Running wasm-bindgen -> $OUT_DIR..."
wasm-bindgen \
  --target web \
  --out-dir "$OUT_DIR" \
  --no-typescript \
  "$WASM_PATH"

if command -v wasm-opt >/dev/null 2>&1 && [[ "$PROFILE" == "release" ]]; then
  echo "==> Optimizing WASM with wasm-opt -Oz..."
  wasm-opt -Oz "$OUT_DIR/taktlicht_web_bg.wasm" -o "$OUT_DIR/taktlicht_web_bg.wasm"
fi

echo "==> Staging landing assets -> web/assets/..."
mkdir -p web/assets
cp -f assets/demo-matrix.gif web/assets/demo-matrix.gif

ls -lh "$OUT_DIR/taktlicht_web_bg.wasm" "$OUT_DIR/taktlicht_web.js"
echo "==> Taktlicht Web built successfully in web/ (landing: web/index.html, PWA: web/app/)."
