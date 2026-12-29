# AGENTS.md — Agent Instructions for Taktlicht

Guidance for AI coding agents working on **Taktlicht** (`taktlicht`).

## Build, Format, Lint & Test

```sh
./scripts/check.sh                # Full quality gate (swiftc, fmt, clippy, cargo test)
./build.sh                        # Full build + stage macOS tap helper (--debug, --skip-tests, --app)
./scripts/run.sh [--demo]         # Build tap helper if needed & run release binary
./scripts/build-web.sh            # Build WebAssembly bundle into web/pkg/ (requires wasm32-unknown-unknown + wasm-bindgen)
./scripts/run-web.sh [--port 8080]# Build web bundle if needed & serve web/ on http://localhost:8080

# Or invoke individual commands directly:
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# macOS system audio tap helper (macOS 14.2+)
swiftc -O -warnings-as-errors -module-cache-path /tmp/swift-module-cache \
  macos/taktlicht_tap.swift -o macos/taktlicht_tap \
  -framework CoreAudio -framework Foundation
```

- **Formatting:** Every `.rs` edit must be `cargo fmt`-clean before finishing.
- **Zero warnings:** Both `cargo clippy --workspace --all-targets -- -D warnings` and `swiftc -O -warnings-as-errors` must pass cleanly.
- **Pure logic tests:** `taktlicht-dsp` and `taktlicht-render`'s `DrawList` geometry, palette contrast, corner-overlap, and shader validation tests must run headlessly with zero audio hardware and zero GPU required.
- **Keep docs in step:** Whenever behavior, visualizers, palettes, display emulations, keybindings, CLI flags, build/install scripts, or architecture change, update `README.md`, `AGENTS.md`, `UBIQUITOUS_LANGUAGE.md`, `docs/building-and-installing.md`, `docs/architecture.md`, `docs/visual-design.md`, `docs/screensaver-notes.md`, and the relevant ADR (or add a new ADR under `docs/adr/`).
- **Never commit or push on your own** unless the user explicitly asks.

## Toolchain & Lints

- `rust-toolchain.toml` pins the Rust toolchain (`rustfmt`, `clippy`, `rust-analyzer`).
- Workspace sets `unsafe_code = "deny"` (`Cargo.toml`). Keep all Rust crates 100% safe Rust; isolate any future OS FFI (`CAMetalLayer`, JNI `ANativeWindow`) in dedicated Phase 2 shell crates.

## Architecture Overview

Taktlicht is a 5-crate Cargo workspace (see `docs/architecture.md` for the full file tree):

| Crate | Responsibility | Platform deps |
| --- | --- | --- |
| `crates/taktlicht-dsp` | Stereo PCM ring ingestion, Hann-windowed `rustfft` → 64 log-spaced stereo bands, Parseval 6-band onset flux, 100 Hz tempo-locked rhythm/beat-phase tracker (`tempo.rs`), inter-track silence gap probable track-change detector (`track.rs`), AGC + partial-floor dynamic VU & parallax scroll lanes (`4×/2×/1×`) with fractional sub-pixel offsets, temporally smoothed sub-row `#04` oscilloscope trail, woofer spring-damper inertia, sub-second `f64` beat-delayed real-time second hand, and 4-groove synthetic demo engine. | None (pure Rust) |
| `crates/taktlicht-render` | All 25 visualizers, 9 semantic OLED palettes, embedded Inter Display (`ExtraLight 200` / `Light 300`) clock glyph atlas & 5×7 squircle clock, Horizon Baseline Strip (`now_playing.rs`: 16×16 Squircle Matrix cover art + 5×7 Squircle Dot-Matrix track readout + 1 px progress horizon), instanced SDF + glyph `DrawList`, WGSL shaders (`prims.wgsl` + `post.wgsl`), and `wgpu` GPU pipeline (OLED Pure, CRT, CRT + Phosphor, VFD). | `wgpu`, `ab_glyph` (no windowing, no audio) |
| `crates/taktlicht-ffi` | C-ABI (`include/taktlicht.h`, `staticlib` + `cdylib`) native screensaver bridge wrapping `Analyzer` + `GpuRenderer` over raw `CAMetalLayer*` (macOS `.appex`) and `ANativeWindow*` (Android `DreamService`), plus catalog introspection, minute-based & track-change auto-cycle, and 25-visualizer cycle bitmasks (`taktlicht_engine_set_cycle_mask`) for native settings sheets. Only crate allowed to use `unsafe`. | `wgpu`, raw surface handles |
| `crates/taktlicht-desktop` | Cross-platform desktop runner (`winit` 0.30 + `egui` 0.38 overlay), 3-second mouse-move shortcuts HUD (zero GPU work when hidden), full Configuration Dialog (`O` / `,` / `Cmd+,` and `--config` / Windows `/c`), CLI & Windows `.scr` flags (`/s`, `/p`, `/c`), headless `--audio-bridge` local UDP streamer for sandboxed macOS screensavers, macOS `caffeinate -di -w <pid>` keep-awake guard during visuals, TOML config persistence (`auto_cycle_mode`, `auto_cycle_minutes`, `enabled_visualizers`, `show_now_playing`), hotkeys (`N` toggles Now Playing strip), timer & track-change filtered auto-cycle (uses actual OS track changes when Now Playing is shown, falling back to silence-gap detection otherwise), screensaver exit-on-input, macOS `taktlicht_tap` & `taktlicht_nowplaying` subprocess readers, Linux `playerctl` / Windows WinRT SMTC Now Playing providers, and Windows/Linux `cpal` loopback capture. | OS audio + windowing |
| `crates/taktlicht-web` | WebAssembly (`wasm32-unknown-unknown`, `cdylib` + `rlib`, 100% safe Rust) bridge wrapping `Analyzer` + `GpuRenderer` over HTML `<canvas>` (`wgpu` WebGPU with WebGL2 fallback), paired with `web/` (Web Audio `AudioWorklet` microphone + `getDisplayMedia` system/tab audio capture, OLED HUD, settings modal, and `localStorage` persistence). | `wgpu` (`webgpu` + `webgl`), `wasm-bindgen`, `web-sys` (`wasm32` only) |

## Critical Invariants (Read Before Editing)

1. **Pure `#000000` OLED Black — Zero Inactive Gray Clutter:**
   - The canvas clear color is always exact `(0.0, 0.0, 0.0, 1.0)`.
   - Never draw pale-gray inactive VU cells, card frames, bezels, glass reflections, or dimmed placeholders behind inactive segments. Unlit elements are simply **omitted** from `DrawList`.
   - When audio is silent (`AnalysisFrame::silent()`), non-clock visualizers should emit zero or near-zero lit pixels so Mini-LED local dimming zones shut off completely.
2. **100% Semantic Palette Indirection:**
   - Visualizers must **never** hardcode hex/RGB colors (no `#1db954`, `#eab308`, `#ef4444`, `#ffffff`).
   - Always pull from `Palette` tokens (`low`, `mid`, `high`, `secondary`, `ink`, `vu_color(norm)`). Prefer chromatic tokens (`low`, `secondary`, `mid`, `high`) over neutral `ink` on primary ring/woofer visualizers (`#08`, `#39`). See `docs/visual-design.md` and ADR-0002.
3. **Display-Emulation Orthogonality:**
   - Visualizers emit pure crisp primitives into `DrawList` and must **never** branch on `DisplayMode`.
   - All display emulations (`OLED Pure`, `CRT`, `CRT + Phosphor`, `VFD`) are applied uniformly in the GPU post-process stage (`post.wgsl` + `gpu.rs`).
   - Never use CPU blur or per-primitive blur passes. Bloom is strictly a single `1/8`-resolution bilinear downsample + additive composite.
4. **Refresh-Rate Independence (60 / 120 / 144 Hz ProMotion):**
   - Every animation, decay, spring-damper, scroll lane, and phosphor fade must be driven by elapsed `dt` (clamped to `<= 0.05s`) or a fixed-rate accumulator — **never** per-frame multiplication (which runs 2× too fast on 120 Hz ProMotion MacBooks!).
   - `CRT + Phosphor` persistence updates on a fixed **30 Hz** step (`0.84` decay per 33.3 ms tick, composited at `0.68` alpha underneath the live beam, clamping values `< 0.008` to exact `0.0` so OLED black stays true zero).
5. **Clock Invariants:**
   - Every digital clock (`#30`, `#38`, `#44`, `#45`, `#49`, `#50`, `#51`, `#52`) MUST use `clock::draw_beat_clock(...)` (Inter Display `ExtraLight 200` / `Light 300`) so the `:` pulses smoothly with `frame.beat` in `palette.low` (`alpha = 0.22 + beat * 0.78`). `ClockAlign::Center` visually centers the tight ink bounding box of `HH:MM` across all centered digital clocks (`#30`, `#38`, `#44`, `#45`, `#49`, `#50`, `#52`); `#51` uses `ClockAlign::Right`.
   - `#46` (Squircle-Matrix Beat Clock) is the intentional exception: its digits are retro 5×7 squircles with calm dimmed ink (`0.30` alpha), smooth fractional per-column live 20-band spectrum fill (bass left → treble right), and floating peak-hold highlights, while only the `:` pulses with `frame.beat`.
   - `#47` (Analog Braun Hands) MUST use `frame.beat_second_display` (advances to exact sub-second wall-clock time on **every locked beat** so even >60 BPM songs step on every beat while staying within 0–1 beat of real time, falling back to whole-second quartz ticks after `1.5 s` without beats) AND render thick radial hour ticks with flat, wider tangential peak caps.
   - `#51` (Corner Clock + Parallax Scroll) displays `HH:MM` only (no seconds).
6. **Geometry Safety, Smooth Scrolling, & Non-Overlap:**
   - `#38` (Perimeter Frame + Clock) has no corner arc lines and must enforce `corner_clear = margin + max_reach + peak_clearance` on both horizontal and vertical rails so corner bars **never overlap** even at 100% peak (pinned by unit test).
   - `#31b`, `#32`, `#33`, `#44`, and `#51` scroll smoothly at sub-pixel precision using `scroll_*_frac`. `#33` and `#51` parallax lanes scroll Treble `4×`, Mid `2×`, Bass `1×`, sit centered horizontally without wave sway, and blend the live spectrum at each bar's horizontal scroll position into bar height.
   - Keep outer margins tight across all visualizers (`~1.8%` horizontal, `~2.4–3.0%` vertical).
   - Every primitive emitted to `DrawList` must have finite coordinates (`is_finite()`) and non-negative sizes/radii.
7. **Zero Per-Frame Heap Allocations on the Render Hot Path:**
   - Reuse `DrawList`'s internal `Vec<PrimitiveInstance>` via `clear()` each frame.
   - Keep `taktlicht-dsp`'s FFT scratch buffers and ring buffers pre-allocated on `Analyzer`.
8. **Non-Blocking Low-Latency Audio Capture:**
   - Never block the render loop on audio I/O or subprocess reads. Audio backends run on a background thread pushing stereo `f32` samples into a bounded queue/ring buffer drained once per frame by `Analyzer::push_interleaved` (dropping stale chunks >60 ms so lag never accumulates; `Analyzer::step_live` clears stale ring samples after 150 ms without PCM).
   - Keep DSP AGC release slow (`~22 s`) with musical reference floors (`agc_vu >= 0.22`) so long quiet passages stay genuinely calm rather than inflating to 100%. On Android `Visualizer(0)`, deduplicate polled buffers, use `SCALING_MODE_AS_PLAYED` on Bluetooth A2DP/BLE (Absolute Volume at `0 dB`) and normal speaker volume (`>= -14 dB`), and only switch to `SCALING_MODE_NORMALIZED` + smoothed `MEASUREMENT_MODE_PEAK_RMS` compensation when speaker volume is `< -14 dB` (never divide by instantaneous RMS, which erases beats).
9. **Cross-Platform Feature Parity (Desktop / macOS `.appex` / Android):**
   - Never add a user-facing setting, auto-cycle mode, palette/visualizer cycling rule, display option, or `taktlicht-ffi` setter to only one platform shell.
   - Whenever a feature is added or changed in `crates/taktlicht-desktop` or `crates/taktlicht-ffi`, update **all** platform shells in the same change:
     1. Desktop (`crates/taktlicht-desktop/src/config.rs`, `overlay.rs`, `main.rs`)
     2. C-ABI FFI (`crates/taktlicht-ffi/src/lib.rs`, `crates/taktlicht-ffi/include/taktlicht.h`)
     3. macOS `.appex` (`macos/saver/ConfigSheet.swift`, `macos/saver/TaktlichtSaverView.swift`)
     4. Android (`android/app/src/main/cpp/taktlicht_jni.c`, `TaktlichtNative.kt`, `TaktlichtPrefs.kt`, `TaktlichtSurfaceController.kt`, `TaktlichtSettingsActivity.kt`)
   - In native render loops (`TaktlichtSaverView.swift`, `TaktlichtSurfaceController.kt`), never call full configuration setters (`set_visualizer` / `set_palette` / `nativeConfigure`) on every frame — doing so immediately overwrites FFI auto-cycle transitions. Only update `demoMode` per frame and apply full configuration on surface creation or settings change.

## Module Layout Rule

Keep modules focused and cohesive (inspired by `tct` ADR-0020):
- When a file approaches ~800–1000 lines, split it into a directory module (`foo/mod.rs` + cohesive sibling files).
- Keep pure math/layout functions separated from `wgpu`/`winit`/OS I/O so every invariant is unit-testable headlessly.

## How to Add Things

### Adding a New Visualization
Read `docs/visual-design.md` first — it defines the aesthetic guardrails (OLED black ratio, squircle proportions, spacing, color tiering, clock typography, and anti-patterns).
1. Add a variant to `VisualizerId` in `crates/taktlicht-render/src/lib.rs` (including its canonical string ID, display name, category, and `ALL` entry).
2. Implement its pure `draw_*(list: &mut DrawList, frame: &AnalysisFrame, clock: ClockTime, palette: &Palette, w: f32, h: f32)` function in the matching submodule under `crates/taktlicht-render/src/visualizers/` (`spectrum.rs`, `scrolling.rs`, `beat.rs`, or `clocks.rs`).
3. Wire it into `visualizers::render_visualizer(...)`.
4. Run `cargo test --workspace` — the exhaustive visualizer suite automatically tests all `VisualizerId::ALL` variants for finite geometry, non-zero active output, and OLED silence discipline. Add any visualizer-specific invariant test (e.g., non-overlapping geometry).
5. Update `README.md`, `docs/architecture.md`, and `docs/visual-design.md` if adding a new category or primitive convention.

### Adding a New Color Scheme (Palette)
1. Add a variant to `PaletteId` in `crates/taktlicht-render/src/palette.rs` and populate its 6 semantic tokens (`low`, `mid`, `high`, `secondary`, `ink`, plus human name & CLI key).
2. Verify luminance & peak-contrast hierarchy (`high` pops against `low`, `ink` is readable on `#000000`, all colors stay vivid under CRT/VFD scanline attenuation) — covered by `palette::tests`.
3. Update `README.md` and `docs/visual-design.md`.

### Adding a New Display Emulation
1. Confirm the emulation runs in **O(1) fullscreen GPU passes** with zero per-primitive blur and preserves true `#000000` in unlit areas.
2. Add a variant to `DisplayMode` in `crates/taktlicht-render/src/lib.rs`, wire its shader mode constant into `shaders/post.wgsl` and `gpu.rs`.
3. Add an ADR under `docs/adr/` if it introduces new render targets or temporal state.

### Adding or Changing a Setting or FFI Option
1. Update `AppConfig` and the `egui` Configuration Dialog in `crates/taktlicht-desktop`.
2. Expose the corresponding `taktlicht_engine_set_*` (and any catalog helper) in `crates/taktlicht-ffi/src/lib.rs` and `crates/taktlicht-ffi/include/taktlicht.h`.
3. Wire it in **both** native shells in the same PR/commit:
   - macOS `.appex`: `macos/saver/ConfigSheet.swift` + `macos/saver/TaktlichtSaverView.swift`.
   - Android: `android/app/src/main/cpp/taktlicht_jni.c`, `TaktlichtNative.kt`, `TaktlichtPrefs.kt`, `TaktlichtSurfaceController.kt`, and `TaktlichtSettingsActivity.kt`.
4. Verify every `taktlicht_engine_set_*` in `crates/taktlicht-ffi/include/taktlicht.h` has a caller in both `macos/saver/` and `android/app/src/main/cpp/taktlicht_jni.c`.

### Adding a New Platform Audio Backend or Screensaver Shell
1. Check `docs/screensaver-notes.md` for platform-specific gotchas (macOS `arm64e`, `legacyScreenSaver` view leaks & TCC sandbox, Windows `.scr` flags, Android `DreamService`).
2. Feed stereo `f32` interleaved PCM into `taktlicht_dsp::Analyzer::push_interleaved(&samples, channels, sample_rate)`. Never put FFT or smoothing logic in platform shells.
