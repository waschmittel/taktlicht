# Platform Screensaver & System Audio Notes

Hard-won technical notes for Phase 1 (desktop runner + Windows `.scr` + macOS tap) and Phase 2 (native macOS `.saver`/`.appex` and Android `DreamService`), incorporating lessons from `starfield` and `spotify-recorder-rs`.

## macOS (14.2+ Sonoma / Sequoia / macOS 26)

### System Audio Loopback (`macos/taktlicht_tap.swift`)
- Uses Core Audio Process Tap (`CATapDescription(stereoGlobalTapButExcludeProcesses: [])`) — captures **all** macOS system audio in stereo `f32le` without virtual audio drivers (no BlackHole/Loopback required).
- Requires **System Audio Recording Only** permission (`System Settings → Privacy & Security → Screen & System Audio Recording`).
- Streams a single JSON header line to `stderr` (`{"sample_rate": 48000, "channels": 2, "format": "f32le"}`) followed by aligned `f32le` PCM frames on `stdout` using `writeAll` so pipe writes never split a 4-byte float sample.

### Native `.saver` & `.appex` Screensaver Gotchas (Phase 2)
Learned from `starfield/macos`:
1. **`arm64e` slice required for `.saver`:** On Apple Silicon, `legacyScreenSaver` is `arm64e`; a plain `arm64` `.saver` fails to load silently. Build universal `arm64e + x86_64` for `.saver`, and `arm64 + x86_64` for `.appex`.
2. **Never use `WKWebView`:** The macOS screensaver host marks web views hidden, suspending `requestAnimationFrame` and rendering black after seconds. Use native Metal (`wgpu` over `CAMetalLayer`).
3. **Frame pacing:** Drive frames via per-screen `CAMetalDisplayLink` (macOS 14+) rather than `CADisplayLink` + blocking `nextDrawable()`, so 60/120/144 Hz ProMotion displays stay stutter-free.
4. **`legacyScreenSaver` view leaks:** Since macOS 14, `legacyScreenSaver` retains stopped `ScreenSaverView` instances and often skips `stopAnimation`; listen for `com.apple.screensaver.willstop` and tear down GPU swapchains/textures immediately to avoid multi-GB memory leaks.
5. **App extension (`.appex` inside `.app`)** avoids `legacyScreenSaver` leaks, though `com.apple.screensaver` is undocumented for third parties and runs sandboxed.
6. **Sandbox vs. Core Audio Tap permission:** Sandboxed `.saver`/`.appex` processes struggle to prompt for or retain Core Audio Tap TCC permissions. The clean Phase 2 pattern is a tiny companion menu-bar/LaunchAgent helper holding the Core Audio Tap permission and streaming 64-band FFT summaries (~15 KB/s) over a local Unix socket to the `.saver`/`.appex` (which falls back gracefully to calm clock/demo mode if the helper isn't running).
7. **Reloading after install:** Run `killall legacyScreenSaver WallpaperAgent` so macOS loads the updated binary.

## Windows (10 / 11)

- **System audio loopback:** Native WASAPI loopback (`AUDCLNT_STREAMFLAGS_LOOPBACK`) requires **zero** special permissions and works out of the box via `cpal` (or direct `IAudioClient` if targeting an even smaller binary).
- **`.scr` packaging:** A Windows screensaver is a standard `.exe` renamed to `Taktlicht.scr` handling:
  - `/s` — run fullscreen borderless topmost; exit on key press, mouse click, mouse move `> 6 px` (after a `500 ms` grace period), or focus loss.
  - `/p <HWND>` — preview inside the Screen Saver Settings miniature window.
  - `/c` (or `/c:<HWND>`) — open configuration dialog / config file.
- `taktlicht-desktop` parses `/s`, `/p`, `/c` flags natively so the compiled Windows binary can be renamed directly to `Taktlicht.scr`.
- Per-monitor pacing: flip-model swap chain (`wgpu::PresentMode::AutoVsync`) paces cleanly to each monitor's refresh rate (60/120/144 Hz).

## Linux (Wayland & X11)

- **System audio loopback:** PipeWire (default on modern Fedora/Ubuntu/Arch) and PulseAudio expose monitor devices (`*.monitor` / default sink monitor) directly through `cpal` / ALSA-PipeWire without extra permissions.
- **Screensaver integration:** Run fullscreen via `winit` (`--fullscreen --screensaver`) or hook into XScreenSaver/Wayland idle daemons (`swayidle` / `hypridle`).

## Android (Phase 2)

- **Screensaver lifecycle:** Implement a Kotlin `DreamService` (Daydream screensaver) hosting a `SurfaceView`, passing its `ANativeWindow` into `taktlicht-render`'s `wgpu` surface (Vulkan / GLES3) via JNI.
- **Audio capture:**
  - `android.media.audiofx.Visualizer(0)` attaches to the global output mix with `RECORD_AUDIO` permission (zero per-launch consent dialog, ideal for unattended Daydream screensavers).
  - `AudioPlaybackCaptureConfiguration` (Android 10+) provides raw PCM when running as an interactive fullscreen app (requires `MediaProjection` consent and respects app opt-out flags).
