# ADR-0006: Phase 2 C-ABI FFI Core & Native Screensaver Shells

- **Status:** Accepted
- **Date:** 2026-12-28

## Context

Phase 1 delivered the shared Rust DSP + `wgpu` engine and desktop/Windows-`.scr` runner. Phase 2 needed native OS screensaver integration for macOS (modern `.appex` Screen Saver extension), Windows (`.scr` packaging), and Android (`DreamService`) without duplicating any visualizer, palette, DSP, or shader code across Swift, Kotlin, or C++.

Additionally, on Apple Silicon, macOS's legacy `legacyScreenSaver` host requires `arm64e` (which stable Rust does not ship as a prebuilt target), while modern `.appex` screensaver extensions run in their own `arm64` process and avoid `legacyScreenSaver`'s multi-GB view leak. Sandboxed `.appex` extensions also cannot hold macOS Core Audio Process Tap TCC permissions directly.

## Decision

1. **Dedicated FFI boundary crate (`crates/taktlicht-ffi`):**
   - Exposes a minimal, null-safe C ABI (`crates/taktlicht-ffi/include/taktlicht.h`) wrapping `Analyzer` + `GpuRenderer` + catalog introspection (`taktlicht_*`) as both `staticlib` (`libtaktlicht_ffi.a` for macOS Swift) and `cdylib` (`libtaktlicht_ffi.so` for Android JNI).
   - Isolates all `unsafe` surface-handle interop (`CAMetalLayer*`, `ANativeWindow*`) strictly inside `taktlicht-ffi` so `taktlicht-dsp`, `taktlicht-render`, and `taktlicht-desktop` remain 100% `unsafe_code = "deny"`.
2. **Native macOS `.appex` extension (`macos/saver/` → `Taktlicht.app/Contents/PlugIns/TaktlichtSaver.appex`):**
   - Links `arm64` Swift (`TaktlichtSaverView`, `TaktlichtConfigSheet`, `TaktlichtExtension`) directly against `libtaktlicht_ffi.a`.
   - Uses macOS 14+ per-screen `NSView.displayLink(target:selector:)` so ProMotion displays stay 60/120/144 Hz smooth without double-acquiring `CAMetalDrawable`s from `wgpu`.
   - Destroys the GPU engine immediately on `stopAnimation()`, `com.apple.screensaver.willstop`, and `viewDidMoveToWindow(nil)`.
3. **Headless local UDP audio bridge (`taktlicht --audio-bridge`):**
   - Captures system audio in the user's normal session (via `taktlicht_tap`) and forwards compact `TKLT` stereo `f32le` UDP packets (`127.0.0.1:47620`) only while audio is active (zero traffic in silence).
   - `AudioBridgeReceiver.shared` inside `TaktlichtSaver.appex` fans packets out to all displays and falls back cleanly to Demo Groove or silent clock mode when the bridge is offline.
4. **Windows `.scr` & Android `DreamService`:**
   - `scripts/package-windows-scr.ps1` packages `taktlicht-desktop` as `Taktlicht.scr` (native WASAPI loopback + `/s`, `/p`, `/c`).
   - `android/` provides a thin Kotlin `DreamService` (`SurfaceView` + `Choreographer` + `android.media.audiofx.Visualizer(0)`) bridged via `taktlicht_jni.c` to the exact same `taktlicht.h` C ABI.

## Consequences

- Every platform screensaver automatically inherits all 25 visualizers, 9 palettes, 4 display emulations, Inter Display typography, and tempo-locked beat detection from one Rust codebase.
- `scripts/verify-macos-appex.sh` automatically guards signature integrity, App Sandbox entitlements, ObjC principal/VC symbols, and linked FFI shaders on every macOS `--app` build.
