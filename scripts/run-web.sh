#!/usr/bin/env bash
set -euo pipefail

# Build Taktlicht Web if needed and serve web/ locally over HTTP (localhost is a
# secure context for microphone, system/tab audio, AudioWorklet, Service Worker, and WebGPU).
# Usage: ./scripts/run-web.sh [--rebuild] [--port PORT]

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

PORT="8080"
REBUILD=0
while [[ $# -gt 0 ]]; do
  case "$1" in
    --rebuild)
      REBUILD=1
      shift
      ;;
    --port)
      PORT="${2:-8080}"
      shift 2
      ;;
    *)
      echo "Unknown option: $1" >&2
      echo "Usage: ./scripts/run-web.sh [--rebuild] [--port PORT]" >&2
      exit 1
      ;;
  esac
done

if [[ "$REBUILD" -eq 1 || ! -f "web/app/pkg/taktlicht_web.js" || ! -f "web/assets/demo-matrix.gif" ]]; then
  ./scripts/build-web.sh
fi

echo "==> Serving Taktlicht Web:"
echo "    Landing page:   http://localhost:$PORT/"
echo "    Web Visualizer: http://localhost:$PORT/app/"
echo "    Press Ctrl+C to stop."
exec python3 -m http.server "$PORT" --bind 127.0.0.1 --directory "$ROOT_DIR/web"
