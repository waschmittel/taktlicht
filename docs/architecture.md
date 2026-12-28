# Architecture

Source tree overview and dataflow for **Taktlicht**. For design decisions see [docs/adr/](adr/); for visual styling rules see [visual-design.md](visual-design.md); for OS screensaver specifics see [screensaver-notes.md](screensaver-notes.md).

## Workspace Tree

```text
taktlicht/
├── Cargo.toml                         # Workspace root & shared lints (unsafe_code = "deny")
├── rust-toolchain.toml                # Pinned Rust toolchain (rustfmt, clippy, rust-analyzer)
├── build.sh                           # End-to-end build script (tap helper, checks, release binary, optional .app)
├── AGENTS.md / CLAUDE.md              # Agent workflow, invariants, extension checklists
├── UBIQUITOUS_LANGUAGE.md             # Canonical domain glossary
├── scripts/
│   ├── check.sh                       # Full local CI check (swiftc, fmt, clippy, cargo test)
│   ├── run.sh                         # Ensure macOS tap helper is built and run release binary
│   └── package-macos-app.sh           # Packages self-contained target/release/Taktlicht.app bundle
├── macos/
│   └── taktlicht_tap.swift            # macOS 14.2+ Core Audio global system stereo tap helper
├── docs/
│   ├── architecture.md                # This file
│   ├── visual-design.md               # OLED design system & guide for adding new visualizers
│   ├── screensaver-notes.md           # macOS / Windows / Linux / Android screensaver notes
│   └── adr/                           # Architecture Decision Records (0001–0005)
└── crates/
    ├── taktlicht-dsp/                 # Pure Rust audio DSP & physics (zero GPU/OS deps)
    │   └── src/
    │       ├── lib.rs                 # Analyzer, AnalysisFrame, GrooveKind, N_BINS, SCROLL_LEN
    │       ├── fft.rs                 # Hann window + rustfft -> 64 log bands, Parseval 6-band flux, 420Hz wave
    │       ├── tempo.rs               # 100 Hz OSS comb-autocorrelation BPM & circular-phasor PLL beat tracker
    │       ├── physics.rs             # Peak-hold gravity, AGC dynamic VU, sub-pixel scroll, sub-row #04, #47 hand
    │       └── synth.rs               # 4-groove musical demo generator (House/Jazz/Synth/Ambient)
    ├── taktlicht-render/              # Pure Rust + wgpu renderer (all 25 visualizers, 9 palettes, 4 displays)
    │   ├── assets/fonts/              # Subsetted Inter Display ExtraLight/Light digits (SIL OFL 1.1)
    │   └── src/
    │       ├── lib.rs                 # VisualizerId, PaletteId, DisplayMode, ClockTime, RenderConfig
    │       ├── palette.rs             # 9 OLED-first 6-token semantic palettes
    │       ├── primitives.rs          # PrimitiveInstance (GPU Pod) & DrawList builder
    │       ├── clock.rs               # Embedded Inter Display (200/300) glyph atlas, 5x7 squircle digits, draw_beat_clock()
    │       ├── gpu.rs                 # wgpu pipelines, DPI-adaptive R8Unorm glyph atlas, offscreen bloom/trail
    │       ├── shaders/
    │       │   ├── prims.wgsl         # Single instanced analytical SDF + glyph-atlas shader
    │       │   └── post.wgsl          # Single-pass display emulation (OLED Pure / CRT / CRT+Phosphor / VFD)
    │       └── visualizers/
    │           ├── mod.rs             # Exhaustive dispatch & invariant test suite
    │           ├── spectrum.rs        # #00, #01, #02, #04, #07, #11, #22
    │           ├── scrolling.rs       # #31b, #32, #33
    │           ├── beat.rs            # #08, #36, #37, #39, #42
    │           └── clocks.rs          # #30, #38, #44, #45, #46, #47, #49, #50, #51, #52
    └── taktlicht-desktop/             # Cross-platform desktop app + Windows .scr runner
        └── src/
            ├── main.rs                # winit 0.30 loop, CLI + Windows /s /p /c flags, hotkeys
            ├── config.rs              # TOML user preferences (~/.config/taktlicht/config.toml)
            └── audio/
                ├── mod.rs             # Shared stereo PCM ring queue & backend selection
                ├── macos_tap.rs       # Spawns taktlicht_tap & streams f32le PCM into ring queue
                └── cpal_input.rs      # Windows WASAPI loopback + Linux PipeWire/PulseAudio monitor
```

## Runtime Pipeline

```text
[OS Audio Thread]  --stereo f32 PCM-->  [Shared PCM Queue]
                                                │ (drained once per frame)
                                                ▼
                                   taktlicht-dsp::Analyzer
                         (FFT → 64 log bands → peaks, beat, woofers, scroll)
                                                │
                                                ▼ AnalysisFrame + ClockTime
                            taktlicht-render::visualizers::render_visualizer
                                 (pure CPU layout → reusable DrawList)
                                                │
                                                ▼ 1 buffer upload
                             taktlicht-render::GpuRenderer (wgpu)
                    ┌───────────────────────────┴───────────────────────────┐
                    │ OLED Pure                                             │ CRT / CRT+Phosphor / VFD
                    ▼                                                       ▼
       prims.wgsl → Swapchain                              prims.wgsl → scene_tex
       (1 draw call total!)                                     ├─► 1/8 bloom_tex (bilinear downsample)
                                                                ├─► (if CRT+Phosphor) 30Hz trail ping-pong
                                                                └─► post.wgsl → Swapchain
```

## Phase 2 Native Screensaver Boundary

`taktlicht-dsp` and `taktlicht-render` deliberately depend on **zero** windowing (`winit`) or OS audio (`cpal`) crates. Phase 2 native shells wrap them cleanly:

- **macOS `.saver` / `.appex`:** Swift `ScreenSaverView` / `WallpaperExtension` creates a `CAMetalLayer` driven by `CAMetalDisplayLink` and calls into a tiny C-ABI crate wrapping `Analyzer` + `GpuRenderer` (`wgpu::SurfaceTargetUnsafe::CoreAnimationLayer`). Audio comes either directly from Core Audio Process Tap (standalone/host app) or via a local Unix socket from a tiny menu-bar tap helper (when running inside macOS's sandboxed `legacyScreenSaver.appex`).
- **Windows `.scr`:** `taktlicht-desktop` already parses `/s`, `/p`, `/c` and exits on input after a 500 ms grace period; renaming the release `.exe` to `Taktlicht.scr` works out of the box with native WASAPI loopback.
- **Android `DreamService`:** Kotlin `DreamService` passes `ANativeWindow` to `wgpu` via JNI and feeds `Analyzer` from `android.media.audiofx.Visualizer(0)` or `AudioPlaybackCapture`.
