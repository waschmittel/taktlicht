# Platform Screensaver & System Audio Notes

Hard-won technical notes for Phase 1 (desktop runner + Windows `.scr` + macOS tap) and Phase 2 (native macOS `.saver`/`.appex` and Android `DreamService`), incorporating lessons from `starfield` and `spotify-recorder-rs`.

## macOS (14.2+ Sonoma / Sequoia / macOS 26)

### System Audio Loopback (`macos/taktlicht_tap.swift`)
- Uses Core Audio Process Tap (`CATapDescription(stereoGlobalTapButExcludeProcesses: [])`) — captures **all** macOS system audio in stereo `f32le` without virtual audio drivers (no BlackHole/Loopback required).
- Requires **System Audio Recording Only** permission (`System Settings → Privacy & Security → Screen & System Audio Recording`).
- Streams a single JSON header line to `stderr` (`{"sample_rate": 48000, "channels": 2, "format": "f32le"}`) followed by aligned `f32le` PCM frames on `stdout` using `writeAll` so pipe writes never split a 4-byte float sample.

### Native `.appex` Screensaver Implementation (`macos/saver/`)
Learned from `starfield/macos` and implemented in Phase 2:
1. **Why `.appex` over legacy `.saver`:** On Apple Silicon, `legacyScreenSaver` is `arm64e` (not shipped as a prebuilt stable Rust target) and leaks stopped `ScreenSaverView` instances. The modern `.appex` extension (`Taktlicht.app/Contents/PlugIns/TaktlichtSaver.appex`) runs in its own `arm64` process, links cleanly against `libtaktlicht_ffi.a`, and is cleanly deallocated by `WallpaperAgent`.
2. **Never use `WKWebView`:** The macOS screensaver host marks web views hidden, suspending `requestAnimationFrame`. Taktlicht renders natively via `wgpu` Metal over `CAMetalLayer`.
3. **ProMotion frame pacing with `wgpu`:** `TaktlichtSaverView` drives frames via macOS 14+ per-screen `NSView.displayLink(target:selector:)` rather than `CAMetalDisplayLink` so `wgpu`'s `Surface::get_current_texture()` cleanly owns `CAMetalDrawable` acquisition without double-popping drawables.
4. **Leak-safe GPU teardown:** `TaktlichtSaverView` listens for `com.apple.screensaver.willstop`, `stopAnimation()`, and `viewDidMoveToWindow(nil)`, calling `taktlicht_engine_destroy()` immediately to release all Metal textures and swapchains.
5. **Sandboxed live audio bridge:** Sandboxed `.appex` extensions cannot hold Core Audio Tap TCC permissions directly. `taktlicht --audio-bridge` (optionally installed as a user LaunchAgent via `scripts/install-macos-saver.sh --with-audio-bridge`) captures system audio in the user session and streams compact `TKLT` stereo `f32le` UDP datagrams (`127.0.0.1:47620`) only while audio is active; `AudioBridgeReceiver.shared` fans packets out to all displays inside the extension process, with automatic Demo Groove or clock-only fallback when offline.
6. **Reloading after install:** Run `killall WallpaperAgent` (handled automatically by `scripts/install-macos-saver.sh`).

## Windows (10 / 11)

- **System audio loopback:** Native WASAPI loopback (`AUDCLNT_STREAMFLAGS_LOOPBACK`) requires **zero** special permissions and works out of the box via `cpal`.
- **Standalone app & `.scr` packaging:** `target\release\taktlicht.exe` is the standalone (non-screensaver) desktop visualizer app. `scripts/package-windows-scr.ps1` copies it to `target\release\Taktlicht.scr`, which handles Windows screensaver CLI flags:
  - `/s` — run fullscreen borderless topmost (`--screensaver`); exit on key press, mouse click, or mouse move `> 6 px` (after a `500 ms` grace period).
  - `/c` (or `/c:<HWND>`) — opens Taktlicht's graphical Configuration Dialog (`--config`) exposing all options (including minute-based auto-cycle and per-visualizer cycle selection) and saving to `config.toml`.
  - `/p <HWND>` — currently strips the preview `HWND` argument and opens a normal window (native Win32 child-HWND embedding inside the Screen Saver Settings miniature preview box is a planned future refinement).
- Per-monitor pacing: flip-model swap chain (`wgpu::PresentMode::AutoVsync`) paces cleanly to each monitor's refresh rate (60/120/144 Hz).

## Linux (Wayland & X11)

- **System audio loopback:** PipeWire (default on modern Fedora/Ubuntu/Arch) and PulseAudio expose monitor devices (`*.monitor` / default sink monitor) directly through `cpal` / ALSA-PipeWire without extra permissions.
- **Standalone & screensaver integration:** Run `taktlicht` normally for windowed/fullscreen use, or `taktlicht --screensaver` from XScreenSaver or Wayland idle daemons (`swayidle` / `hypridle`).

## Android (Phase 2)

- **Dual-mode APK (`android/`):** A single Gradle project ships both a standalone non-screensaver fullscreen launcher app (`TaktlichtActivity`) and an Android Daydream Screen Saver (`TaktlichtDreamService`), sharing `TaktlichtSurfaceController` (`SurfaceView` + `Choreographer` + `ANativeWindow` → `taktlicht-ffi` Vulkan/GLES3) and `TaktlichtPrefs` (`SharedPreferences`).
- **NDK shared-library linking (`DT_SONAME` & 16 KB alignment):** Rust `cdylib` targets do not emit `DT_SONAME` by default, which causes CMake's `IMPORTED` link to embed the build host's full path in `libtaktlicht_jni.so`'s `DT_NEEDED` and crash at launch with `UnsatisfiedLinkError`. `crates/taktlicht-ffi/build.rs` sets `-Wl,-soname,libtaktlicht_ffi.so` and `-Wl,-z,max-page-size=16384` (matched in `android/app/src/main/cpp/CMakeLists.txt` and verified in CI via `readelf -d`).
- **Audio capture:**
  - **Device Audio (`AudioPlaybackCapture`, Android 10+):** `TaktlichtAudioCaptureService` (`foregroundServiceType="mediaProjection"`) captures true 48 kHz stereo PCM directly from playing media apps using minimum-latency `minBuf` `AudioRecord` buffers (works across deep-buffer, offload, and Bluetooth output threads where `Visualizer(0)` only sees the idle primary notification mixer on modern devices such as Pixel 9 Pro). Automatically falls back to `Visualizer(0)` (requires `RECORD_AUDIO` + `MODIFY_AUDIO_SETTINGS`) whenever `AudioPlaybackCapture` is silent (e.g. apps like Spotify that opt out via `allowAudioPlaybackCapture="false"`) or in `DreamService`.
  - **Zero-lag volume-compensated `Visualizer(0)`:** `TaktlichtSurfaceController` polls `Visualizer.getWaveForm()` synchronously inside `doFrame()` (avoiding `setDataCaptureListener`'s 20 Hz Main-Looper `Handler` queue) and skips duplicate mixer buffers when display refresh (60–120 Hz) exceeds the mixer block rate. For Bluetooth A2DP/BLE (which uses Absolute Volume at `0 dB` in `AudioFlinger`) and normal speaker volume (`>= -14 dB`), it uses raw `SCALING_MODE_AS_PLAYED` so kick/snare transients and beats pass through untouched; only at very low speaker volume (`< -14 dB`) does it switch to `SCALING_MODE_NORMALIZED` rescaled by `MEASUREMENT_MODE_PEAK_RMS` minus `AudioManager.getStreamVolumeDb()` using a matching ~500 ms smoothed RMS (never instantaneous RMS, which would invert beats). Queued `AudioRecord` chunks are bounded to 4 chunks and dropped if older than `60 ms` so latency can never accumulate.
  - **Microphone (`AudioRecord`):** Captures 48 kHz mono PCM (`UNPROCESSED` → `VOICE_RECOGNITION` → `MIC`) using the `RECORD_AUDIO` permission for room / external speaker visualization, including in `DreamService`.
- **Now Playing & Lock Screen:**
  - `TaktlichtNowPlaying` + `TaktlichtMediaListenerService` (`NotificationListenerService`) reads active `MediaSession` metadata (title, artist, elapsed/duration, and 16×16 BT.709 grayscale cover art) for the Horizon Baseline Strip and exact OS track-change auto-cycling (works even while locked once Notification Access is granted).
  - `TaktlichtActivity` uses `FLAG_KEEP_SCREEN_ON` and `setShowWhenLocked(true)` (configurable in Settings) so the visualizer stays awake and visible over the lock screen without unlocking.
