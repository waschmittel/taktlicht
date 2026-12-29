# Building & Installing Taktlicht

Taktlicht ships in **two modes on every platform**:
- **Standalone App (Non-Screensaver):** Interactive windowed or borderless fullscreen OLED visualizer with keyboard/touch controls and persistent settings — stays open as long as you want without exiting on mouse movement.
- **Native Screen Saver:** Platform-integrated idle screen saver (`TaktlichtSaver.appex` on macOS, `Taktlicht.scr` on Windows, `--screensaver` hooks on Linux, `DreamService` on Android).

| Platform | Standalone App (Non-Screensaver) | Native Screen Saver | Live System Audio |
| --- | --- | --- | --- |
| **macOS 14.2+** | `Taktlicht.app` (double-clickable) or CLI `taktlicht` | `TaktlichtSaver.appex` (inside `Taktlicht.app`) | Core Audio Process Tap (`taktlicht_tap`, + `--audio-bridge` for sandboxed `.appex`) |
| **Windows 10/11** | `taktlicht.exe` | `Taktlicht.scr` | Native WASAPI loopback (no extra permissions) |
| **Linux (Wayland/X11)** | `taktlicht` | `taktlicht --screensaver` via `swayidle` / `hypridle` / `xscreensaver` | PipeWire / PulseAudio monitor source |
| **Android 8.0+ (API 26+)** | `Taktlicht` launcher app (`TaktlichtActivity`) | Daydream Screen Saver (`TaktlichtDreamService`) | `android.media.audiofx.Visualizer(0)` (`RECORD_AUDIO`) |
| **Web (Modern Browsers)** | `web/` static app (`taktlicht-web` WASM + WebGPU/WebGL2) | — (supports fullscreen `F`) | Microphone (`getUserMedia`) or System/Tab Audio (`getDisplayMedia`) |

---

## Prebuilt Downloads & Automated Releases (GitHub Actions)

### macOS via Homebrew

The easiest way to install on macOS 14.2+ (Apple Silicon) is via the [Homebrew tap](https://github.com/waschmittel/homebrew-taktlicht), which automatically clears the download quarantine attribute:

```bash
# Standalone app only (no Screen Saver extension)
brew install waschmittel/taktlicht/taktlicht

# App + native macOS Screen Saver (.appex)
brew install waschmittel/taktlicht/taktlicht-screensaver
```

Both casks install `/Applications/Taktlicht.app` and conflict with each other. After installing, open **Taktlicht** once (`open -a Taktlicht`) to grant **System Audio Recording** permission (and register the Screen Saver extension for `taktlicht-screensaver`).

### Automated Releases

Tagging a release (`git tag v0.1.0 && git push origin v0.1.0`) triggers [`.github/workflows/release.yml`](../.github/workflows/release.yml), which builds and publishes both **standalone (non-screensaver)** and **native screensaver** downloads plus `SHA256SUMS.txt`, and automatically updates both casks in [`waschmittel/homebrew-taktlicht`](https://github.com/waschmittel/homebrew-taktlicht) using the `HOMEBREW_TAP_TOKEN` repository secret (a fine-grained PAT with **Contents: read and write** on `homebrew-taktlicht`):

- **macOS (Apple Silicon):**
  - `Taktlicht-macos-standalone-arm64-<ver>.app.zip` — Pure standalone `Taktlicht.app` (no Screen Saver extension).
  - `Taktlicht-macos-appex-arm64-<ver>.app.zip` — `Taktlicht.app` with embedded `TaktlichtSaver.appex` Screen Saver extension (works both as a standalone app and as a macOS Screen Saver).
- **Windows (x64):**
  - `Taktlicht-windows-standalone-x86_64-<ver>.exe` — Standalone desktop app.
  - `Taktlicht-windows-screensaver-x86_64-<ver>.scr` — Native Windows Screen Saver.
- **Linux (x64, glibc 2.31+):**
  - `Taktlicht-linux-standalone-x86_64-<ver>.tar.gz` — Standalone `taktlicht` binary built with `cargo-zigbuild` (`x86_64-unknown-linux-gnu.2.31`; also supports `--screensaver`).
- **Android (API 26+, `arm64-v8a`/`armeabi-v7a`/`x86_64`):**
  - `Taktlicht-android-<ver>.apk` — Dual-mode APK (standalone fullscreen launcher app + `DreamService` Screen Saver).
- **Web (GitHub Pages):**
  - [`.github/workflows/pages.yml`](../.github/workflows/pages.yml) triggers on the same `v*` tag and deploys the landing page + WebAssembly PWA to GitHub Pages.

You can also trigger a dry-run snapshot build (without publishing a GitHub Release) via **Actions → Release → Run workflow** (`workflow_dispatch`).

### Unsigned Release Downloads (macOS & Windows)
Prebuilt GitHub Release binaries are self-signed (no paid Apple Developer ID or Windows Authenticode certificate):
- **macOS:** After unzipping and moving `Taktlicht.app` to `/Applications`, clear the download quarantine attribute:
  ```bash
  xattr -dr com.apple.quarantine /Applications/Taktlicht.app
  ```
  (Or open **System Settings → Privacy & Security → Open Anyway**.)
- **Windows:** Right-click the downloaded `.exe` or `.scr` → **Properties** → check **Unblock** → **OK** (and click **More info → Run anyway** if SmartScreen prompts).

---

## Prerequisites

### All Platforms
- **Rust 1.88+** (Edition 2024) with `rustfmt` and `clippy` via [rustup](https://rustup.rs/):
  ```bash
  rustup update stable
  rustup component add rustfmt clippy
  ```

### macOS
- **macOS 14.2 (Sonoma) or newer** (required for Core Audio Process Tap and `NSView.displayLink`).
- **Xcode Command Line Tools** (`swiftc`, `codesign`, `iconutil`):
  ```bash
  xcode-select --install
  ```
- **GPU:** Apple Silicon (`arm64`) or Metal-capable Mac. Note: `TaktlichtSaver.appex` is built for the host architecture (`arm64` on Apple Silicon).

### Windows
- **Windows 10 or 11** with a DirectX 12 or Vulkan GPU driver.
- **Visual Studio Build Tools** ("Desktop development with C++") and the Rust `x86_64-pc-windows-msvc` toolchain.

### Linux
Install ALSA/PipeWire, windowing, and Vulkan development libraries:
- **Debian / Ubuntu:**
  ```bash
  sudo apt install build-essential pkg-config libasound2-dev libwayland-dev libxkbcommon-dev libvulkan-dev
  ```
- **Fedora:**
  ```bash
  sudo dnf install gcc pkg-config alsa-lib-devel wayland-devel libxkbcommon-devel vulkan-loader-devel
  ```
- **Arch Linux:**
  ```bash
  sudo pacman -S base-devel pkgconf alsa-lib wayland libxkbcommon vulkan-icd-loader
  ```

### Android
- **Android Studio** (or Android SDK Platform 35 + **NDK** + **CMake 3.22.1**)
- **`cargo-ndk`** and Rust Android targets:
  ```bash
  rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
  cargo install cargo-ndk
  ```

### Web (Browser)
- **Rust `wasm32-unknown-unknown` target** and **`wasm-bindgen-cli`** matching `Cargo.lock` (`0.2.131`):
  ```bash
  rustup target add wasm32-unknown-unknown
  cargo install wasm-bindgen-cli --version 0.2.131 --locked
  ```
- Build & run locally:
  ```bash
  ./scripts/build-web.sh          # compiles taktlicht-web -> web/app/pkg/ and stages web/assets/
  ./scripts/run-web.sh            # serves landing page at http://localhost:8080/ and PWA at /app/
  ```
  `http://localhost` (or `https://` when deployed via `.github/workflows/pages.yml` to GitHub Pages) is required by browsers as a Secure Context for microphone (`getUserMedia`), system/tab audio (`getDisplayMedia`), `AudioWorklet`, Service Worker, Screen Wake Lock, and WebGPU.

---

## macOS

### 1. Build from Source
```bash
# Quick build & run directly in standalone mode (compiles macos/taktlicht_tap if needed)
./scripts/run.sh

# Full build + formatting, clippy, and GPU test suite (produces target/release/taktlicht)
./build.sh

# Full build + package self-contained macOS app bundle & embedded Screen Saver extension:
#   target/release/Taktlicht.app
#   target/release/Taktlicht.app/Contents/PlugIns/TaktlichtSaver.appex
./build.sh --app
```

Useful `./build.sh` flags:
- `--debug` — compile debug profile (`target/debug/taktlicht`)
- `--skip-tests` — skip `fmt`, `clippy`, and `cargo test` for faster local iteration
- `--app` — package and verify `target/release/Taktlicht.app` + `TaktlichtSaver.appex`

### 2. Install Standalone App Only (Non-Screensaver)
If you only want Taktlicht as a regular desktop/fullscreen visualizer app (without registering a Screen Saver or background LaunchAgent):
```bash
./build.sh --app
./scripts/install-macos-saver.sh --app-only
```
Or simply drag `target/release/Taktlicht.app` into `/Applications`.
- Launch **Taktlicht** from `/Applications` or Spotlight.
- Move the mouse at any time to display the keyboard shortcuts bar for **3 seconds**.
- Press **`O`**, **`,`**, or **`Cmd+,`** to open the full Configuration Dialog (visualizer, palette, display mode, audio source, `#00` VU bands, auto-cycle interval in minutes, and visualizer cycle checklist).
- Press **`F`** to toggle borderless fullscreen, **`←`/`→`** to switch visualizers, **`C`** for color schemes, **`D`** for display emulations, and **`M`** for live audio vs. demo mode.

### 3. Install Standalone App + Native Screen Saver (`TaktlichtSaver.appex`)
```bash
# Install /Applications/Taktlicht.app and register TaktlichtSaver.appex
./scripts/install-macos-saver.sh

# Recommended: also install & start the lightweight local audio bridge LaunchAgent
# so the sandboxed Screen Saver visualizes live system audio (127.0.0.1:47620)
./scripts/install-macos-saver.sh --with-audio-bridge
```

Then enable it in macOS Settings:
1. Open **System Settings → Wallpaper → Screen Saver** (macOS 26) or **System Settings → Screen Saver** (macOS 14–15).
2. Select **Taktlicht**.
3. Click **Options…** to configure Visualizer, Color Scheme, Display Mode, Audio Source (`Live Audio Bridge` or `Demo Synthesizer`), Demo Groove, `#00` VU Bands, Auto-Cycle interval in **minutes** (or Off), and the **Visualizers to Cycle Through** checklist.

### 4. Granting Live System Audio Permission (First Run)
macOS requires explicit **System Audio Recording Only** permission for Core Audio Process Tap (`taktlicht_tap`):
1. Launch `/Applications/Taktlicht.app` once (or run `./scripts/run.sh`).
2. When macOS prompts for **System Audio Recording Only**, click **Allow** (or enable **Taktlicht** manually under **System Settings → Privacy & Security → Screen & System Audio Recording**).
3. If you installed the `--with-audio-bridge` LaunchAgent, restart it once after granting permission so it picks up the TCC grant:
   ```bash
   launchctl kickstart -k "gui/$(id -u)/dev.taktlicht.audio-bridge"
   ```
   Verify the bridge status at any time with:
   ```bash
   launchctl print "gui/$(id -u)/dev.taktlicht.audio-bridge"
   ```
   When no audio is playing, the bridge sends zero UDP packets and uses negligible CPU; if the bridge is stopped, `TaktlichtSaver.appex` falls back gracefully to its built-in Demo Groove.

### 5. Code Signing (Optional)
By default, `scripts/package-macos-app.sh` signs ad-hoc (`SIGN_ID="-"`), which works for local builds on your own Mac. To sign with a Developer ID certificate for distribution:
```bash
SIGN_ID="Developer ID Application: Your Name (TEAMID)" ./scripts/package-macos-app.sh
./scripts/verify-macos-appex.sh
```

### 6. Uninstall on macOS
```bash
# Stop & remove only the background audio-bridge LaunchAgent:
./scripts/install-macos-saver.sh --uninstall-bridge

# Remove everything (stop bridge, unregister Screen Saver, delete /Applications/Taktlicht.app):
./scripts/install-macos-saver.sh --uninstall
```

---

## Windows

### 1. Build Standalone App + Screen Saver
Run from PowerShell in the repository root:
```powershell
# Runs fmt/clippy/test, builds target\release\taktlicht.exe, and stages target\release\Taktlicht.scr
.\scripts\package-windows-scr.ps1

# Faster rebuild without running tests:
.\scripts\package-windows-scr.ps1 -SkipTests
```
Or build only the standalone desktop binary directly with Cargo:
```powershell
cargo build --release -p taktlicht-desktop
```

### 2. Standalone App (Non-Screensaver)
Run `target\release\taktlicht.exe` directly (or copy it anywhere on your machine):
- Uses native **WASAPI loopback** out of the box (no virtual audio driver or special permission needed).
- Press **`F`** for borderless fullscreen, **`←`/`→`** to switch visualizers, **`C`** for palettes, **`D`** for display emulations, and **`M`** for demo mode.

### 3. Native Screen Saver (`Taktlicht.scr`)
- **Quick install:** Right-click `target\release\Taktlicht.scr` → **Install**. Windows opens Screen Saver Settings (`control desk.cpl,,@screensaver`) with **Taktlicht** selected.
- **System-wide install:** From an **Administrator** PowerShell, copy `Taktlicht.scr` to `C:\Windows\System32\Taktlicht.scr`, then select **Taktlicht** in **Screen Saver Settings**.
- **Current `.scr` flag behavior:**
  - `/s` launches borderless fullscreen screensaver mode (hides cursor, exits on key press, click, or mouse movement `> 6 px` after a `500 ms` grace period).
  - `/c` opens Taktlicht's graphical **Configuration Dialog** (`--config`) covering all options (visualizer, palette, display mode, audio source, demo groove, `#00` VU bands, auto-cycle interval in minutes, and which visualizers to include/omit when cycling) and saves directly to `config.toml`.
  - `/p <HWND>` currently launches normally rather than embedding into the small Win32 Screen Saver preview monitor box.

---

## Linux (Wayland & X11)

### 1. Build Standalone App
```bash
./build.sh
# Binary is produced at: target/release/taktlicht
```
Optional install to `~/.local/bin`:
```bash
install -Dm755 target/release/taktlicht ~/.local/bin/taktlicht
```
Live audio automatically attaches to the PipeWire or PulseAudio default output monitor source (falling back to synthetic Demo mode if unavailable).

### 2. Optional Screen Saver Integration
Run `taktlicht --screensaver` from your compositor's idle daemon or XScreenSaver:

- **Hyprland (`~/.config/hypr/hypridle.conf`):**
  ```ini
  listener {
      timeout = 300
      on-timeout = taktlicht --screensaver
  }
  ```
- **Sway / wlroots (`swayidle`):**
  ```bash
  swayidle -w timeout 300 'taktlicht --screensaver'
  ```
- **X11 (`xscreensaver`):** Add `taktlicht --screensaver` as a custom display mode in `~/.xscreensaver`.

---

## Android

A single APK includes **both**:
1. **Standalone App (`TaktlichtActivity`):** Pure-black immersive fullscreen OLED visualizer launched from your app drawer.
2. **Android Screen Saver (`TaktlichtDreamService`):** Native Daydream Screen Saver under **Settings → Display → Screen saver → Taktlicht**.

Both share the same saved visualizer, palette, display emulation, and audio mode. See [android/README.md](../android/README.md) for full `cargo-ndk` + Android Studio / Gradle build steps and touch gestures.

---

## Configuration & Saved Settings

| Target | Where Settings Are Stored |
| --- | --- |
| **Desktop App (`taktlicht`) — macOS** | `~/Library/Application Support/taktlicht/config.toml` |
| **Desktop App & `.scr` — Windows** | `%APPDATA%\taktlicht\config.toml` |
| **Desktop App — Linux** | `~/.config/taktlicht/config.toml` |
| **macOS Screen Saver (`TaktlichtSaver.appex`)** | `ScreenSaverDefaults` domain `dev.taktlicht.saver` (configured via System Settings → Screen Saver → Options…) |
| **Android App & `DreamService`** | `SharedPreferences` (`taktlicht_prefs`, updated by touch gestures in the standalone app) |

Run `taktlicht --show-config` on desktop to print the exact `config.toml` path on your system.

---

## Troubleshooting

- **macOS Screen Saver does not appear in System Settings after install:**
  Run `killall WallpaperAgent` and reopen System Settings. You can verify PlugInKit registration with:
  ```bash
  pluginkit -m -v -i dev.taktlicht.app.saver
  ```
- **macOS Screen Saver runs in Demo mode instead of live audio:**
  1. Ensure you ran `./scripts/install-macos-saver.sh --with-audio-bridge`.
  2. Open **System Settings → Screen Saver → Taktlicht → Options…** and confirm **Audio Source** is set to **Live Audio Bridge**.
  3. Confirm **Taktlicht** is enabled under **System Settings → Privacy & Security → Screen & System Audio Recording**, then run `launchctl kickstart -k "gui/$(id -u)/dev.taktlicht.audio-bridge"`.
- **No live audio in standalone app:** Press **`M`** to verify you aren't in Demo mode, and make sure audio is actively playing (Taktlicht renders pure `#000000` black during silence).
- **Running tests in a headless/sandboxed CI environment without GPU access:**
  ```bash
  cargo test --workspace -- --skip gpu_
  ```
