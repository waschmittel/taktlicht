# Ubiquitous Language

Domain glossary for **Taktlicht** — a minimalist, pitch-black OLED/Mini-LED real-time audio visualizer and cross-platform screensaver engine.

## Core Domain Concepts

| Term | Definition | Aliases to avoid |
| --- | --- | --- |
| **Visualizer** | A self-contained generative audio-visual mode identified by `VisualizerId` (e.g., `#00`, `#31b`, `#47`); emits pure SDF primitives into a `DrawList` from an `AnalysisFrame` + `ClockTime` + `Palette`. | Scene, preset, plugin, effect |
| **Palette** | A 6-token semantic OLED color scheme (`PaletteId`: `low`, `mid`, `high`, `secondary`, `ink`, plus derived tier lookup) independent of both **Visualizer** and **Display Mode**. | Theme, skin, colorway |
| **Display Mode** | A lightweight, orthogonal post-processing emulation (`DisplayMode`: `OledPure`, `Crt`, `CrtPhosphor`, `Vfd`) applied uniformly after a **Visualizer** draws. | Filter, shader preset, CRT mode |
| **Analysis Frame** | Immutable per-frame snapshot (`AnalysisFrame`) produced by `taktlicht-dsp`: 64 log-spaced stereo frequency **Bands**, gravity **Peak Caps**, L/R RMS, Bass/Mid/Treble summaries, **Beat** impulse, **Woofer** spring state, **Parallax Scroll** lanes, oscilloscope trail matrix, and **Beat-Delayed Second**. | Audio packet, FFT frame |
| **Band** | One of 64 logarithmically spaced perceptual frequency buckets spanning ~28 Hz – 18 kHz (`bins[0..64]`, `bins_l`, `bins_r`). | Bin, bar, channel |
| **Squircle** | A softly rounded rectangle (`CornerRadius` proportional to cell size) matching classic studio LED segment geometry; unlit squircles are never drawn. | Tile, block, box |
| **Peak Cap** | A floating indicator hovering at the peak-hold height of a **Band** or loudness column, holding briefly (~360 ms) before accelerating downward with gravity. | Peak dot, capper, marker |
| **Beat** | Continuous rhythmic impulse `0.0..1.0` (`frame.beat`) plus discrete beat-onset counter (`frame.beat_count`), driven by the tempo-locked `TempoTracker` (100 Hz comb autocorrelation + circular phasor PLL, or beat phase in **Demo Groove** mode). | Kick, pulse, tempo |
| **Beat Colon** | The `:` separator in digital **Clock Visualizers** (`#30`, `#38`, `#44`, `#45`, `#49`, `#50`, `#51`, `#52`) whose opacity pulses smoothly with **Beat** in `Palette.low`. | Blinking colon |
| **Beat-Delayed Second** | The analog second-hand position (`#47`) that holds on its current mark until the next locked **Beat** arrives before snapping to the current sub-second wall-clock time (`f64`), stepping on every beat while staying truthful to real time (with a `1.5 s` whole-second silence fallback). | Beat clock, BPM hand |
| **Parallax Scroll** | Smooth sub-pixel multi-lane scrolling history (`#33`, `#51`) where higher frequencies scroll faster than lower ones (Treble `4×`, Mid `2×`, Bass `1×`) and bar heights incorporate the live spectrum at each bar's horizontal scroll position. | Waterfall, tape |
| **Demo Groove** | Built-in procedural musical synthesizer (`GrooveKind`: `House`, `Jazz`, `Synthwave`, `Ambient`) used when `--demo` is enabled or no live system audio is available. | Fake audio, test tone |
| **Draw List** | Reusable frame-scoped buffer (`DrawList`) of GPU-ready 64-byte `PrimitiveInstance` structs (squircles, capsules, rings/arcs, circles, and alpha-masked Inter Display clock glyphs) drawn in one instanced `wgpu` call. | Scene graph, canvas |

## Relationships

- Every **Visualizer** consumes an **Analysis Frame**, `ClockTime`, and **Palette**, and writes only to a **Draw List**.
- A **Palette** and a **Display Mode** are strictly orthogonal: every combination of `25 Visualizers × 9 Palettes × 4 Display Modes` is valid.
- Platform audio backends (macOS Core Audio Tap, Windows WASAPI Loopback, Linux PipeWire/PulseAudio, Android `Visualizer`) produce only raw stereo `f32` PCM (or band data on Android) and feed `taktlicht-dsp::Analyzer`.

## Flagged Ambiguities

- **"Channel"** means stereo audio channel (`Left` / `Right`), never a frequency **Band** or **Scroll Lane**.
- **"Theme"** is avoided because it conflates **Palette** (colors) with **Display Mode** (CRT/VFD/OLED post-processing). Always specify **Palette** or **Display Mode**.
- **"Clock"** without a qualifier could mean wall-clock `ClockTime` (`HH:MM`), the **Beat-Delayed Second** hand (`#47`), or a **Clock Visualizer** category. Qualify explicitly.
- **"Phosphor"** alone is ambiguous: `#04` has a per-cell digital matrix phosphor decay inside the visualizer itself, whereas `DisplayMode::CrtPhosphor` is the global CRT + ~0.32 s persistence post-process emulation.
