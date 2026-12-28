# Taktlicht

**Taktlicht** (*German: beat + light*) is a minimalist, OLED-first, real-time system-audio visualizer and screensaver engine built in Rust + `wgpu` (Metal on macOS, DX12/Vulkan on Windows, Vulkan on Linux, Vulkan/GLES3 on Android).

Every visualization is composed on **pure `#000000` black** with tight edge-to-edge margins so Mini-LED local dimming zones and OLED subpixels shut off completely wherever audio is absent.

## Highlights

- **25 curated visualizations** across 4 families:
  - **Core & Spectrum (7):** `#00` Vertical Squircle Spectrum VU, `#01` Floating Peak Dots, `#02` Mirror Spectrum (exact 1:1 vertical glossy-glass reflection), `#04` Squircle Matrix Oscilloscope (temporally smoothed + sub-row anti-aliased), `#07` Hairline Needle Forest, `#11` Stereo Multi-Band Pillars, `#22` Aurora Vertical Curtains
  - **Scrolling VU (3):** `#31b` Scrolling Thick-Line VU Tape, `#32` Stereo Scrolling Line Ribbon, `#33` Parallax 3-Band Scrolling Lines (`4× / 2× / 1×` smooth sub-pixel scroll + position-mapped spectrum height)
  - **Beat & Motion (5):** `#08` Thick Breathing Concentric Rings, `#36` Beat-Shockwave Squircle Grid, `#37` Beat Horizon Pulse (sculpted diamond beam), `#39` Dynamic Spectral Beat Woofers, `#42` Bass-Core Ring + Polar Tick Crown
  - **Clock Visualizations (10):** `#30` Ambient Clock + Audio Halo, `#38` Perimeter Frame + Clock, `#44` Beat Clock + Hi-Res Smooth-Scrolling VU (`#31b`-style peak caps), `#45` Squircle VU + Floating Minimal Clock, `#46` Squircle-Matrix Beat Clock, `#47` Analog Braun Hands + Beat-Synced Second & Flat Peak Caps, `#49` Horizon Mirror Clock, `#50` Stereo Pillars Flanking Clock (visually centered), `#51` Corner Clock + Parallax Scroll, `#52` Aurora Curtain Clock
- **Tempo-locked musical beat detection:** 100 Hz onset-strength comb autocorrelation + circular phasor PLL locks onto the song's real rhythm (`68–176 BPM`) rather than firing on random drums/bass, driving beat-pulsing clock colons, `#47`'s per-beat real-time second hand, and beat visualizers cleanly at 60–120+ Hz.
- **Crisp embedded Inter Display typography:** Digital clock visualizers embed subsetted `Inter Display` (`ExtraLight 200` / `Light 300`, SIL OFL 1.1) rendered via a DPI-adaptive `R8Unorm` glyph atlas inside the single instanced GPU pass.
- **9 independent OLED color schemes:** Studio Green, Monochrome, Warm Amber, Synthwave, VFD Cyan-Mint, P31 Phosphor, Crimson Night, Nordic Ice, Sunset Heat.
- **4 orthogonal, lightweight display emulations:** `OLED Pure`, `CRT`, `CRT + Phosphor` (restrained ~0.32 s persistence), and `VFD` (anode wire mesh + cathode filaments) — implemented in a single instanced SDF/glyph pass + single-pass WGSL shader targeting **60–120+ fps** at minimal CPU/GPU load.
- **Cross-platform live system audio loopback:**
  - **macOS 14.2+:** Core Audio global system Process Tap (`macos/taktlicht_tap.swift`, zero virtual drivers)
  - **Windows:** WASAPI Loopback (`cpal`) + native `.scr` screensaver flags (`/s`, `/p`, `/c`)
  - **Linux:** PipeWire / PulseAudio monitor source (`cpal`)
  - **Fallback / Demo mode:** Built-in 4-groove synthetic musical generator (`house`, `jazz`, `synth`, `ambient`)

## Quick Start

```bash
# Quick launch (compiles macOS tap helper if needed and runs in release mode)
./scripts/run.sh

# Or force synthetic demo audio to browse all 25 visualizers without playing music
./scripts/run.sh --demo --groove synth --palette synthwave --display crt-phosphor

# Full end-to-end build (tap helper, fmt/clippy/test, release binary + staged tap)
./build.sh

# Build + package a double-clickable macOS app bundle (target/release/Taktlicht.app)
./build.sh --app
```

## Keyboard Controls

| Key | Action |
| --- | --- |
| `←` / `→` | Previous / next visualizer (all 25) |
| `C` / `Shift+C` | Next / previous color scheme (all 9) |
| `D` | Cycle display emulation (`OLED Pure` → `CRT` → `CRT + Phosphor` → `VFD`) |
| `F` | Toggle fullscreen |
| `A` | Toggle auto-cycle between visualizers |
| `M` | Toggle live system audio vs. synthetic demo mode |
| `G` | Cycle synthetic demo groove (`House`, `Jazz`, `Synthwave`, `Ambient`) |
| `Space` | Pause / resume animation |
| `Esc` / `Q` | Quit |

## CLI Flags (including Windows `.scr` compatibility)

```bash
taktlicht --visualizer 00 --palette studio --display oled --fullscreen
taktlicht --demo --groove house --auto-cycle 60
taktlicht --list                  # Print all visualizer IDs, palettes, and display modes
taktlicht /s                      # Windows screensaver fullscreen run (exits on input)
taktlicht /c                      # Print configuration path
```

## Helper Scripts & Verification

| Script | Purpose |
| --- | --- |
| `./build.sh` | Compiles `macos/taktlicht_tap` (macOS), runs `fmt`/`clippy`/`test`, builds `taktlicht` (`--debug`, `--skip-tests`, `--app`) |
| `./scripts/check.sh` | Runs the full local CI gate (`swiftc -warnings-as-errors`, `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test --workspace`) |
| `./scripts/run.sh [args...]` | Ensures `macos/taktlicht_tap` is up to date and runs `taktlicht` in release mode |
| `./scripts/package-macos-app.sh` | Packages a self-contained `target/release/Taktlicht.app` bundle |

## Documentation

- [AGENTS.md](AGENTS.md) — AI coding agent instructions, invariants, and extension checklists
- [UBIQUITOUS_LANGUAGE.md](UBIQUITOUS_LANGUAGE.md) — Domain glossary and canonical terms
- [docs/architecture.md](docs/architecture.md) — Crate layout, dataflow, and Phase 2 screensaver FFI boundary
- [docs/visual-design.md](docs/visual-design.md) — Visual design system & guide for adding new visualizations
- [docs/screensaver-notes.md](docs/screensaver-notes.md) — macOS, Windows, Linux, and Android screensaver engineering notes
- [docs/adr/](docs/adr/README.md) — Architecture Decision Records
