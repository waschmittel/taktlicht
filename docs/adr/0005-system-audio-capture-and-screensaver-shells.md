# ADR-0005: System Audio Loopback Strategy & Native Screensaver Shells

- **Status:** Accepted
- **Date:** 2026-12-28

## Context

Each target OS exposes a different system-audio loopback mechanism and screensaver runtime model, with strict macOS 14+ sandboxing on `legacyScreenSaver.appex`.

## Decision

1. **macOS (14.2+):** Ship a self-contained Swift helper `macos/taktlicht_tap.swift` using `CATapDescription(stereoGlobalTapButExcludeProcesses: [])` that emits a JSON header on `stderr` and aligned `f32le` stereo PCM on `stdout` (`writeAll`). `taktlicht-desktop` spawns it automatically on macOS and falls back gracefully to synthetic demo grooves if unavailable or permission is not yet granted.
2. **Windows & Linux:** Use `cpal` in `taktlicht-desktop` to open WASAPI loopback (Windows) or PipeWire/PulseAudio monitor devices (Linux), with automatic fallback to synthetic demo grooves.
3. **Windows `.scr` readiness in Phase 1:** Support `/s`, `/p`, `/c` flags and input-exit grace period (`500 ms`, `> 6 px` pointer movement) directly in `taktlicht-desktop`.
4. **Deferred to Phase 2:** Native macOS `.saver`/`.appex` Swift wrapper (`arm64e` + `x86_64`, `CAMetalDisplayLink`, `willstop` cleanup, optional local-socket FFT bridge to bypass `legacyScreenSaver` TCC sandbox) and Android Kotlin `DreamService`.

## Consequences

- Phase 1 delivers a working, zero-virtual-driver system-audio visualizer on macOS, Windows, and Linux immediately.
- All platform-specific quirks are isolated outside `taktlicht-dsp` and `taktlicht-render`.
