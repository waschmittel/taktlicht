# ADR-0001: Shared Rust DSP + `wgpu` Core with Thin OS Shells

- **Status:** Accepted
- **Date:** 2026-12-28

## Context

Taktlicht targets macOS, Windows, Linux, and potentially Android at `>= 60–120 fps` with minimal CPU/GPU load, while supporting native screensaver packaging (Windows `.scr`, macOS `.saver`/`.appex`, Android `DreamService`).

## Decision

Split the workspace into three layers:
1. `taktlicht-dsp` — pure Rust DSP, FFT, physics, and synthetic demo engine (zero OS/GPU deps).
2. `taktlicht-render` — `wgpu`-backed renderer containing all 25 visualizers, 9 palettes, and 4 display emulations (zero windowing/audio deps).
3. `taktlicht-desktop` (Phase 1) and future thin OS screensaver shells (Phase 2) — handle only window/surface lifecycle and OS audio loopback.

## Consequences

- ~90% of code is shared identically across Metal (macOS), DX12/Vulkan (Windows), Vulkan (Linux), and Vulkan/GLES3 (Android).
- DSP and visualizer layout logic are 100% unit-testable headlessly without audio hardware or a GPU.
- Rejects Electron/WebView (excessive memory/CPU, suspended by macOS `legacyScreenSaver`) and game engines like Godot (heavy runtime for `.scr`/`.saver`).
