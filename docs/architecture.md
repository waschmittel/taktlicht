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
│   ├── build-web.sh                   # Build taktlicht-web WASM bundle into web/pkg/
│   ├── run-web.sh                     # Build web bundle if needed & serve web/ on localhost
│   ├── package-macos-app.sh           # Packages Taktlicht.app + embedded TaktlichtSaver.appex
│   ├── verify-macos-appex.sh          # Verifies code signatures, entitlements, ObjC classes & FFI
│   ├── install-macos-saver.sh         # Installs Taktlicht.app, registers .appex, optional audio bridge LaunchAgent
│   └── package-windows-scr.ps1        # Builds & stages Windows Taktlicht.scr screensaver
├── web/                               # GitHub Pages landing site + installable PWA visualizer
│   ├── index.html / landing.css       # Concise OLED landing page advertising native app & Web PWA
│   ├── icons/                         # Apple touch icon (180px), PWA icons (192/512px), favicon
│   └── app/                           # Installable iOS/iPadOS/desktop standalone PWA visualizer
│       ├── index.html / styles.css    # Full-viewport canvas, safe-area OLED HUD, Settings modal
│       ├── manifest.webmanifest       # Standalone PWA manifest (start_url: "./", #000000)
│       ├── sw.js                      # Network-first app-shell service worker
│       ├── app.js                     # WASM engine lifecycle, Wake Lock, touch/keys, localStorage
│       ├── audio.js                   # Microphone (getUserMedia) + System/Tab Audio (getDisplayMedia)
│       └── audio-worklet.js           # Low-latency stereo PCM AudioWorkletProcessor
├── macos/
│   ├── taktlicht_tap.swift            # macOS 14.2+ Core Audio global system stereo tap helper
│   └── saver/                         # Native macOS .appex screensaver extension (Swift -> libtaktlicht_ffi.a)
│       ├── TaktlichtSaverView.swift   # ScreenSaverView + CAMetalLayer + displayLink + leak-safe teardown
│       ├── AudioBridgeReceiver.swift  # Shared 127.0.0.1:47620 UDP PCM fan-out for multi-monitor .appex
│       ├── ConfigSheet.swift          # Native AppKit options sheet populated from taktlicht-ffi catalog
│       ├── TaktlichtExtension.swift   # ScreenSaverExtension / ViewController / ConfigViewController
│       ├── BridgingHeader.h           # Imports ScreenSaverPrivate.h + taktlicht.h
│       ├── ScreenSaverPrivate.h       # Private macOS 14+ ScreenSaver.framework appex declarations
│       ├── Info.plist                 # com.apple.screensaver extension metadata
│       ├── Extension.entitlements     # App Sandbox + CARenderServer + localhost UDP bridge
│       └── make-assets.swift          # Generates OLED AppIcon.icns and System Settings thumbnails
├── android/                           # Android DreamService (Daydream) Kotlin + NDK JNI shell
│   ├── README.md                      # cargo-ndk + Android Studio build guide
│   └── app/src/main/
│       ├── AndroidManifest.xml        # BIND_DREAM_SERVICE + RECORD_AUDIO declaration
│       ├── cpp/                       # taktlicht_jni.c + CMakeLists.txt wrapping taktlicht.h
│       └── java/dev/taktlicht/dream/  # TaktlichtDreamService.kt + TaktlichtNative.kt
├── docs/
│   ├── architecture.md                # This file
│   ├── visual-design.md               # OLED design system & guide for adding new visualizers
│   ├── screensaver-notes.md           # macOS / Windows / Linux / Android screensaver notes
│   └── adr/                           # Architecture Decision Records (0001–0006)
└── crates/
    ├── taktlicht-dsp/                 # Pure Rust audio DSP & physics (zero GPU/OS deps)
    │   └── src/
    │       ├── lib.rs                 # Analyzer, AnalysisFrame, GrooveKind, N_BINS, SCROLL_LEN
    │       ├── fft.rs                 # Hann window + rustfft -> 64 log bands, Parseval 6-band flux, 420Hz wave
    │       ├── tempo.rs               # 100 Hz OSS comb-autocorrelation BPM & circular-phasor PLL beat tracker
    │       ├── track.rs               # Inter-track silence gap probable track-change detector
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
    ├── taktlicht-ffi/                 # C-ABI & JNI native screensaver bridge (staticlib + cdylib)
    │   ├── include/taktlicht.h        # Stable C header shared by macOS Swift & Android NDK JNI
    │   └── src/lib.rs                 # TaktlichtEngine over CAMetalLayer / ANativeWindow + catalog API
    ├── taktlicht-web/                 # Safe Rust WASM bridge (WebGPU + WebGL2 fallback)
    │   └── src/lib.rs                 # WebState (unit-tested) + wasm-bindgen WebTaktlichtEngine
    └── taktlicht-desktop/             # Cross-platform desktop app, Windows .scr & --audio-bridge
        └── src/
            ├── main.rs                # winit 0.30 loop, CLI + Windows /s /p /c + --audio-bridge
            ├── audio_bridge.rs        # Headless 127.0.0.1:47620 UDP PCM streamer for sandboxed .appex
            ├── config.rs              # TOML user preferences (~/.config/taktlicht/config.toml)
            ├── keep_awake.rs          # macOS `caffeinate -di -w <pid>` guard preventing sleep/screensaver
            ├── overlay.rs             # 3s shortcuts HUD & Configuration Dialog (`egui` 0.38)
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

## Native Screensaver Integration (Phase 2)

`taktlicht-dsp` and `taktlicht-render` depend on **zero** windowing (`winit`) or OS audio (`cpal`) crates. `crates/taktlicht-ffi` exposes them cleanly over `include/taktlicht.h`:

- **macOS `.appex` (`macos/saver/`):** `Taktlicht.app` embeds `Contents/PlugIns/TaktlichtSaver.appex`, a sandboxed `arm64` Swift `ScreenSaverExtension` linked against `libtaktlicht_ffi.a`, hosting `CAMetalLayer` paced by macOS 14+ per-screen `NSView.displayLink`. Optional `taktlicht --audio-bridge` (user LaunchAgent) streams active stereo PCM over `127.0.0.1:47620` UDP so the sandboxed screensaver visualizes live system audio.
- **Windows `.scr` (`scripts/package-windows-scr.ps1`):** `taktlicht-desktop` handles `/s`, `/p`, `/c` and exits on input after a 500 ms grace period; packaging `taktlicht.exe` as `Taktlicht.scr` works out of the box with native WASAPI loopback.
- **Android `DreamService` (`android/`):** Kotlin `TaktlichtDreamService` hosts a `SurfaceView` paced by `Choreographer`, bridges `ANativeWindow*` to `libtaktlicht_ffi.so` via `taktlicht_jni.c`, and captures global output mix audio via `android.media.audiofx.Visualizer(0)`.
