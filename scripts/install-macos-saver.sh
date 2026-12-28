#!/usr/bin/env bash
set -euo pipefail

# Installs Taktlicht.app into /Applications and (unless --app-only is passed) registers its
# embedded TaktlichtSaver.appex Screen Saver extension with PlugInKit. Optionally installs a
# user LaunchAgent for the headless local audio bridge so the sandboxed screensaver visualizes
# live system audio.
#
# Usage:
#   ./scripts/install-macos-saver.sh                      # Install app + register Screen Saver
#   ./scripts/install-macos-saver.sh --with-audio-bridge  # Also install/start audio-bridge LaunchAgent
#   ./scripts/install-macos-saver.sh --app-only           # Install standalone Taktlicht.app only (no Screen Saver)
#   ./scripts/install-macos-saver.sh --uninstall-bridge   # Stop & remove the audio-bridge LaunchAgent only
#   ./scripts/install-macos-saver.sh --uninstall          # Unregister Screen Saver, stop bridge, remove /Applications/Taktlicht.app

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "Error: install-macos-saver.sh can only be run on macOS." >&2
  exit 1
fi

WITH_BRIDGE=0
APP_ONLY=0
UNINSTALL_BRIDGE=0
UNINSTALL_ALL=0
for arg in "$@"; do
  case "$arg" in
    --with-audio-bridge) WITH_BRIDGE=1 ;;
    --app-only) APP_ONLY=1 ;;
    --uninstall-bridge) UNINSTALL_BRIDGE=1 ;;
    --uninstall) UNINSTALL_ALL=1 ;;
    -h|--help)
      sed -n '4,14p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *)
      echo "Unknown option: $arg" >&2
      exit 1
      ;;
  esac
done

AGENT_LABEL="dev.taktlicht.audio-bridge"
AGENT_PLIST="$HOME/Library/LaunchAgents/${AGENT_LABEL}.plist"
DEST_APP="/Applications/Taktlicht.app"

if [[ "$UNINSTALL_ALL" -eq 1 ]]; then
  launchctl bootout "gui/$(id -u)/${AGENT_LABEL}" 2>/dev/null || true
  rm -f "$AGENT_PLIST"
  if [[ -d "$DEST_APP/Contents/PlugIns/TaktlichtSaver.appex" ]]; then
    /usr/bin/pluginkit -r "$DEST_APP/Contents/PlugIns/TaktlichtSaver.appex" 2>/dev/null || true
  fi
  rm -rf "$DEST_APP"
  killall WallpaperAgent 2>/dev/null || true
  echo "==> Uninstalled Taktlicht.app, unregistered TaktlichtSaver.appex, and removed ${AGENT_LABEL}."
  exit 0
fi

if [[ "$UNINSTALL_BRIDGE" -eq 1 ]]; then
  launchctl bootout "gui/$(id -u)/${AGENT_LABEL}" 2>/dev/null || true
  rm -f "$AGENT_PLIST"
  echo "==> Removed LaunchAgent ${AGENT_LABEL}"
  exit 0
fi

if [[ "$APP_ONLY" -eq 1 && "$WITH_BRIDGE" -eq 1 ]]; then
  echo "Error: --app-only cannot be combined with --with-audio-bridge." >&2
  exit 1
fi

SRC_APP="target/release/Taktlicht.app"
if [[ ! -d "$SRC_APP" ]]; then
  echo "==> $SRC_APP not found; building with ./build.sh --app..."
  "$ROOT_DIR/build.sh" --app
fi

echo "==> Installing $DEST_APP..."
rm -rf "$DEST_APP"
cp -R "$SRC_APP" "$DEST_APP"

if [[ "$APP_ONLY" -eq 1 ]]; then
  echo "==> Standalone Taktlicht.app installed at $DEST_APP (Screen Saver extension not registered)."
  echo "    Launch from /Applications/Taktlicht.app or Spotlight; press F for fullscreen."
  exit 0
fi

echo "==> Registering TaktlichtSaver.appex with PlugInKit..."
/usr/bin/pluginkit -a "$DEST_APP/Contents/PlugIns/TaktlichtSaver.appex"
killall WallpaperAgent 2>/dev/null || true

echo "==> Taktlicht.app + Screen Saver installed!"
echo "    Standalone app: open /Applications/Taktlicht.app (press F for fullscreen)"
echo "    Screen Saver:   System Settings -> Wallpaper -> Screen Saver (or Screen Saver) -> Taktlicht"

if [[ "$WITH_BRIDGE" -eq 1 ]]; then
  mkdir -p "$HOME/Library/LaunchAgents"
  cat > "$AGENT_PLIST" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>${AGENT_LABEL}</string>
    <key>ProgramArguments</key>
    <array>
        <string>${DEST_APP}/Contents/MacOS/taktlicht</string>
        <string>--audio-bridge</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>KeepAlive</key>
    <true/>
    <key>ProcessType</key>
    <string>Background</string>
</dict>
</plist>
PLIST
  launchctl bootout "gui/$(id -u)/${AGENT_LABEL}" 2>/dev/null || true
  launchctl bootstrap "gui/$(id -u)" "$AGENT_PLIST"
  echo "==> Installed & started live audio bridge LaunchAgent (${AGENT_LABEL})"
  echo "    Grant System Audio Recording permission to Taktlicht if prompted in System Settings."
fi
