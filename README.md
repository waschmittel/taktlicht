<div align="center">
  <img src="assets/icon.png" width="112" height="112" alt="Taktlicht icon" />

  <h1>Taktlicht</h1>

  <p><strong>Minimalist, OLED-first real-time music visualizer &amp; native screensaver</strong><br />
  25 beat-reactive &amp; clock visualizations at 60–120+ fps on pure <code>#000000</code> black — for macOS, Windows, Linux &amp; Android.</p>

  <p>
    <img src="https://img.shields.io/badge/platforms-macOS%20%7C%20Windows%20%7C%20Linux%20%7C%20Android-111111?style=flat-square" alt="Platforms" />
    <img src="https://img.shields.io/badge/visualizers-25%20modes-1db954?style=flat-square" alt="25 Visualizers" />
    <img src="https://img.shields.io/badge/palettes-9%20OLED%20themes-38bdf8?style=flat-square" alt="9 Palettes" />
    <img src="https://img.shields.io/badge/display-OLED%20%7C%20CRT%20%7C%20Phosphor%20%7C%20VFD-eab308?style=flat-square" alt="4 Display Looks" />
    <img src="https://img.shields.io/badge/built%20with-Rust%20%2B%20wgpu-f97316?style=flat-square" alt="Rust + wgpu" />
    <img src="https://img.shields.io/badge/license-MIT-64748b?style=flat-square" alt="MIT License" />
  </p>

  <p>
    <a href="#-watch-the-60fps-demo">Watch 60fps Video</a> ·
    <a href="#-try-it-in-30-seconds">Quick Start</a> ·
    <a href="#-all-25-visualizations">25 Visualizations</a> ·
    <a href="#-keyboard-controls">Controls</a> ·
    <a href="#-screen-saver-setup">Screen Saver</a> ·
    <a href="#-documentation">Docs</a>
  </p>

  <br />

  <img src="assets/demo-matrix.gif" width="100%" alt="Taktlicht 5x5 matrix demo showing all 25 real-time visualizations reacting to music on pure OLED black" />

  <p><em>All 25 Taktlicht visualizations reacting simultaneously to live audio on pure <code>#000000</code> OLED black across all 9 color schemes.</em></p>
</div>

---

## 🎬 Watch the 60fps Demo

> **Full 1080p 60fps Showcase (with audio)** — tours all 25 visualizers, 9 OLED palettes, all 4 display looks (`OLED Pure`, `CRT`, `CRT + Phosphor`, `VFD`), and the Now Playing Horizon Strip.
>
> [![Watch Taktlicht 60fps Demo on YouTube](https://img.shields.io/badge/▶%20Watch%201080p%2060fps%20Demo%20on%20YouTube-FF0000?style=for-the-badge&logo=youtube&logoColor=white)](https://youtu.be/jgBcEtzCrR8)

---

## ✨ Why Taktlicht?

Most music visualizers drown your screen in gray frames, chaotic particles, or heavy browser wrappers. **Taktlicht** (*German: beat + light*) is engineered like a piece of Dieter Rams / Braun hi-fi hardware for modern OLED & Mini-LED displays:

| | |
| --- | --- |
| **🖤 Pure `#000000` OLED Black** | Zero inactive gray bars, bezels, or background clutter. When audio is quiet, unlit pixels stay exact `#000000` so OLED pixels and Mini-LED dimming zones turn completely off. |
| **🎧 Live System Audio — Zero Virtual Drivers** | Reacts directly to whatever is playing on your machine (macOS 14.2+ CoreAudio Tap, Windows WASAPI loopback, Linux PipeWire/PulseAudio, Android) — no BlackHole or virtual cables needed. |
| **🥁 Real Musical Beat Tracking** | Locks onto your song's true rhythm instead of strobing on every drum hit — gently pulsing clock colons and stepping the analog Braun second hand (`#47`) on every beat. |
| **📺 4 Hardware Display Looks** | Switch anytime between **OLED Pure**, **CRT**, **CRT + Phosphor** (ProMotion-safe 30 Hz persistence trail), and **VFD** (retro vacuum fluorescent display). |
| **🎵 Now Playing Horizon Strip** | Optional zero-overlap bottom bar with a `16×16` squircle-matrix cover art, `5×7` dot-matrix track readout, and `1 px` horizon progress hairline — plus automatic visualizer cycling on track changes. |
| **⚡ Native & Featherweight** | Written in Rust + `wgpu` (Metal, DX12, Vulkan, GLES3). Runs silky-smooth at 60–120+ fps as a standalone app or a native system screensaver. |

---

## 🚀 Try It in 30 Seconds

> Looking for **prebuilt downloads**, OS prerequisites, audio permissions, or troubleshooting? See **[docs/building-and-installing.md](docs/building-and-installing.md)**.

### macOS & Linux

```bash
# 1. Launch immediately (builds automatically if needed)
./scripts/run.sh

# 2. No music playing right now? Try a built-in demo groove + CRT Phosphor look:
./scripts/run.sh --demo --groove synth --palette synthwave --display crt-phosphor
```

### Windows

```powershell
cargo build --release -p taktlicht-desktop
.\target\release\taktlicht.exe --demo --groove house
```

### Install macOS Standalone App (Optional)

```bash
./build.sh --app
./scripts/install-macos-saver.sh --app-only
```

- **Fullscreen anytime:** Press `F` (or pass `--fullscreen`).
- **Open settings anytime:** Press `O`, `,`, or `Cmd+,` (`Ctrl+,` on Windows/Linux).
- **Android:** The APK includes both a standalone fullscreen app and a native Android Screen Saver — see **[android/README.md](android/README.md)**.

---

## 🎨 All 25 Visualizations

Every visualization works with all **9 color schemes** (`Studio Green`, `Monochrome`, `Warm Amber`, `Synthwave`, `VFD Cyan-Mint`, `P31 Phosphor`, `Crimson Night`, `Nordic Ice`, `Sunset Heat`) and all **4 display looks** (`OLED Pure`, `CRT`, `CRT + Phosphor`, `VFD`).

### Core & Spectrum (7)
| Code | Visualization | Character |
| --- | --- | --- |
| `#00` | **Vertical Squircle Spectrum VU** | Classic studio segmented LED meter with floating peak caps |
| `#01` | **Floating Peak Dots** | Ultra-minimalist hairline stems crowned by luminous peak dots |
| `#02` | **Mirror Spectrum** | Horizon-reflected stereo spectrum with soft water-like fade |
| `#04` | **Squircle Matrix Oscilloscope** | Temporally smoothed retro dot-matrix stereo waveform trail |
| `#07` | **Hairline Needle Forest** | High-density precision frequency needles with accent tips |
| `#11` | **Stereo Multi-Band Pillars** | Bold architectural left/right frequency pillars |
| `#22` | **Aurora Vertical Curtains** | Smoothly tapered spectral light filaments drifting in pure black |

### Scrolling VU (3)
| Code | Visualization | Character |
| --- | --- | --- |
| `#31b` | **Scrolling Thick-Line VU Tape** | Sub-pixel smooth rolling loudness tape with peak trace |
| `#32` | **Stereo Scrolling Line Ribbon** | Dual-channel mirrored scrolling audio ribbon |
| `#33` | **Parallax 3-Band Scrolling Lines** | Treble (`4×`), Mid (`2×`), and Bass (`1×`) depth-layered scrolling lanes |

### Beat & Motion (5)
| Code | Visualization | Character |
| --- | --- | --- |
| `#08` | **Thick Breathing Concentric Rings** | Chromatic nested rings expanding organically with bass & beat |
| `#36` | **Beat-Shockwave Squircle Grid** | Full-screen squircle matrix rippled by expanding beat shockwaves |
| `#37` | **Beat Horizon Pulse Bar** | Sculpted diamond-profile center energy beam |
| `#39` | **Dynamic Spectral Beat Woofers** | Dual stereo spring-damper speaker cones with spectral halos |
| `#42` | **Bass-Core Ring + Polar Tick Crown** | Central bass core encircled by a 360° radial spectrum crown |

### Clock Visualizations (10)
| Code | Visualization | Character |
| --- | --- | --- |
| `#30` | **Ambient Clock + Audio Halo** | Minimalist Inter Display clock framed by a radial spectrum halo |
| `#38` | **Perimeter Frame + Clock** | Four-edge inward spectrum frame surrounding a centered beat clock |
| `#44` | **Beat Clock + Hi-Res Scrolling VU** | Crisp digital time paired with a full-width rolling VU strip |
| `#45` | **Squircle VU + Floating Minimal Clock** | Segmented studio VU beneath a floating beat-pulsed clock |
| `#46` | **Squircle-Matrix Beat Clock** | Retro `5×7` squircle digits filled live by a 20-band spectrum |
| `#47` | **Analog Braun Hands + Beat-Synced Second** | Iconic Braun-inspired dial whose second hand steps on every beat |
| `#49` | **Horizon Mirror Clock** | Centered beat clock above a downward-hanging spectral horizon |
| `#50` | **Stereo Pillars Flanking Clock** | Balanced left/right stereo pillars framing the centered clock |
| `#51` | **Corner Clock + Parallax Scroll** | Top-right minimal `HH:MM` over 3-speed parallax scrolling lanes |
| `#52` | **Aurora Curtain Clock** | Centered beat clock floating over vertical aurora light strands |

---

## ⌨️ Keyboard Controls

Move the mouse anytime in standalone mode to reveal the shortcuts bar for **3 seconds** (zero GPU overhead when hidden).

| Key | Action |
| --- | --- |
| `←` / `→` | Previous / next enabled visualizer *(also steps enabled palettes when **Cycle Colors** is on)* |
| `C` / `Shift+C` | Next / previous enabled color scheme |
| `D` | Cycle display look (`OLED Pure` → `CRT` → `CRT + Phosphor` → `VFD`) |
| `F` | Toggle fullscreen |
| `A` | Cycle auto-cycle mode (`Off` → `Timer` → `Track Change`) |
| `N` | Toggle the **Now Playing** Horizon Baseline Strip |
| `O` / `,` / `Cmd+,` (`Ctrl+,`) | Open / close the **Configuration Dialog** |
| `Space` | Pause / resume |
| `Esc` / `Q` | Close dialog or quit |

---

## 🖥️ Screen Saver Setup

### macOS (14.2+)

```bash
./build.sh --app
./scripts/install-macos-saver.sh --with-audio-bridge
```

Select **Taktlicht** in **System Settings → Screen Saver** *(or **Wallpaper → Screen Saver** on macOS 26)* and click **Options…** to pick visualizers, color schemes, display look, audio source, and timer or track-change auto-cycling. Uninstall anytime with `./scripts/install-macos-saver.sh --uninstall`.

### Windows (10 / 11)

```powershell
.\scripts\package-windows-scr.ps1
```

Right-click `target\release\Taktlicht.scr` → **Install** *(or copy to `C:\Windows\System32\` as Administrator)*, then click **Settings…** in Windows Screen Saver Settings.

### Linux & Android

- **Linux:** Hook `taktlicht --screensaver` into `hypridle`, `swayidle`, or `xscreensaver` — ready-to-use snippets in **[docs/building-and-installing.md](docs/building-and-installing.md#linux-wayland--x11)**.
- **Android:** Install the APK via **[android/README.md](android/README.md)**, then choose **Taktlicht** under **Settings → Display → Screen saver**.

---

## 🛠️ CLI Options

<details>
<summary>Show all command-line flags &amp; examples</summary>

```bash
taktlicht --visualizer 00 --palette studio --display oled --fullscreen
taktlicht --demo --groove house --auto-cycle 5          # Cycle enabled visualizers every 5 min (0 = off)
taktlicht --auto-cycle-track-change --cycle-palettes    # Cycle visualizers & palettes on track changes
taktlicht --no-now-playing                              # Hide the Now Playing Horizon Baseline Strip
taktlicht --config                                      # Open the Configuration Dialog directly
taktlicht --list                                        # List all 25 visualizers, 9 palettes & 4 display looks
taktlicht --show-config                                 # Print config.toml path
taktlicht --screensaver                                 # Fullscreen screensaver mode (exit on input)
taktlicht --audio-bridge                                # Background local audio bridge for macOS Screen Saver
```

</details>

---

## 📚 Documentation

- **[Building & Installing](docs/building-and-installing.md)** — Prebuilt downloads, prerequisites, permissions, troubleshooting, and uninstalling
- **[Visual Design System](docs/visual-design.md)** — OLED aesthetic guardrails, palette rules, and how to add new visualizations
- **[Architecture](docs/architecture.md)** — Rust + `wgpu` 4-crate workspace, DSP pipeline, and native FFI bridge
- **[Screen Saver Engineering Notes](docs/screensaver-notes.md)** — Platform specifics for macOS `.appex`, Windows `.scr`, Linux, and Android
- **[Architecture Decision Records](docs/adr/README.md)** — Design history and key engineering decisions
- **[Contributor & Agent Guide](AGENTS.md)** — Build checks, invariants, and coding guidelines

---

<p align="center"><sub>Released under the <a href="LICENSE">MIT License</a> · Built with Rust &amp; <code>wgpu</code></sub></p>
