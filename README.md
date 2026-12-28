<p align="center">
  <img src="assets/icon.png" width="128" height="128" alt="Taktlicht icon" />
</p>

# Taktlicht

**Taktlicht** (*German: beat + light*) is a minimalist real-time music visualizer and screensaver for **macOS, Windows, Linux, and Android**—featuring 25 beat-reactive and clock displays rendered smoothly at 60–120+ fps on OLED-friendly pure black.

Every visualization sits on true `#000000` black with no inactive background clutter, keeping screens calm, crisp, and ideal for OLED and Mini-LED displays.

## Highlights

- **25 curated visualizations** across 4 styles:
  - **Core & Spectrum (7):** `#00` Vertical Squircle Spectrum VU, `#01` Floating Peak Dots, `#02` Mirror Spectrum, `#04` Squircle Matrix Oscilloscope, `#07` Hairline Needle Forest, `#11` Stereo Multi-Band Pillars, `#22` Aurora Vertical Curtains
  - **Scrolling VU (3):** `#31b` Scrolling Thick-Line VU Tape, `#32` Stereo Scrolling Line Ribbon, `#33` Parallax 3-Band Scrolling Lines
  - **Beat & Motion (5):** `#08` Thick Breathing Concentric Rings, `#36` Beat-Shockwave Squircle Grid, `#37` Beat Horizon Pulse, `#39` Dynamic Spectral Beat Woofers, `#42` Bass-Core Ring + Polar Tick Crown
  - **Clocks (10):** `#30` Ambient Clock + Audio Halo, `#38` Perimeter Frame + Clock, `#44` Beat Clock + Hi-Res Scrolling VU, `#45` Squircle VU + Floating Minimal Clock, `#46` Squircle-Matrix Beat Clock, `#47` Analog Braun Hands + Beat-Synced Second, `#49` Horizon Mirror Clock, `#50` Stereo Pillars Flanking Clock, `#51` Corner Clock + Parallax Scroll, `#52` Aurora Curtain Clock
- **Musical beat tracking:** Locks onto the song's real rhythm rather than flashing on every drum hit, gently pulsing clock colons and advancing `#47`'s analog second hand in time with the music.
- **9 color schemes:** Studio Green, Monochrome, Warm Amber, Synthwave, VFD Cyan-Mint, P31 Phosphor, Crimson Night, Nordic Ice, and Sunset Heat.
- **4 display looks:** `OLED Pure`, `CRT`, `CRT + Phosphor` (subtle phosphor trail), and `VFD` (retro vacuum fluorescent display).
- **Now Playing Horizon Strip:** Optional zero-overlap bottom strip pairing a `16×16` Squircle Matrix cover-art grid, `5×7` Squircle Dot-Matrix track readout, and a `1 px` horizon progress hairline rendered inside the same OLED/CRT/VFD shader pass (toggleable via `N`, `--no-now-playing`, or the Configuration Dialog; also drives exact track-change auto-cycling when active).
- **Live system audio—no virtual drivers required:** Reacts directly to whatever is playing on your machine (macOS 14.2+, Windows, Linux, Android), plus 4 built-in demo grooves (`House`, `Jazz`, `Synthwave`, `Ambient`) when you just want to browse or test.
- **Standalone app or native screensaver:** Run Taktlicht anytime in a window or fullscreen, or install it as your system screensaver with full configuration (including minute-based auto-cycling and choosing which visualizers to include or omit).

## Quick Start

For prebuilt downloads, OS prerequisites, permissions, troubleshooting, and uninstall steps, see **[docs/building-and-installing.md](docs/building-and-installing.md)**.

### Standalone App

```bash
# Quick launch in standalone mode
./scripts/run.sh

# Try without music playing using built-in demo grooves
./scripts/run.sh --demo --groove synth --palette synthwave --display crt-phosphor

# Full build
./build.sh

# macOS: build & install standalone /Applications/Taktlicht.app (no Screen Saver registered)
./build.sh --app
./scripts/install-macos-saver.sh --app-only
```

- **Windows:** Run `target\release\taktlicht.exe` directly (`F` for fullscreen).
- **Linux:** Run `target/release/taktlicht` (`F` for fullscreen).
- **Android:** The APK includes both a standalone fullscreen app and an Android Screen Saver; see [android/README.md](android/README.md).

## Keyboard Controls (Standalone App)

Move the mouse anytime in standalone mode to show the shortcuts bar for **3 seconds**.

| Key | Action |
| --- | --- |
| `←` / `→` | Previous / next enabled visualizer (also steps enabled color schemes when **Cycle Colors** is on) |
| `C` / `Shift+C` | Next / previous enabled color scheme |
| `D` | Cycle display look (`OLED Pure` → `CRT` → `CRT + Phosphor` → `VFD`) |
| `F` | Toggle fullscreen |
| `A` | Cycle auto-cycle mode (`Off` → `Timer` → `Track Change`) |
| `N` | Toggle the Horizon Baseline Strip (Now Playing track info & squircle cover art) |
| `O` / `,` / `Cmd+,` (`Ctrl+,`) | Open / close the **Configuration Dialog** (all options, timer or track-change auto-cycle, visualizer & color scheme cycle selection) |
| `Space` | Pause / resume |
| `Esc` / `Q` | Close dialog or quit |

## Screen Saver Setup

### macOS (14.2+)

```bash
./build.sh --app
./scripts/install-macos-saver.sh --with-audio-bridge
```

Then select **Taktlicht** in **System Settings → Screen Saver** (or **Wallpaper → Screen Saver** on macOS 26) and click **Options…** to customize visualizers, colors, display look, audio source, auto-cycle mode (off, minute timer, or probable track change on silence gaps), and which visualizers to cycle through. To uninstall later, run `./scripts/install-macos-saver.sh --uninstall`.

### Windows (10 / 11)

```powershell
.\scripts\package-windows-scr.ps1
```

Right-click `target\release\Taktlicht.scr` → **Install** (or copy to `C:\Windows\System32\` as Administrator), then click **Settings…** in Windows Screen Saver Settings to configure everything.

### Linux & Android

- **Linux:** Hook `taktlicht --screensaver` into `hypridle`, `swayidle`, or `xscreensaver` — examples in [docs/building-and-installing.md](docs/building-and-installing.md#linux-wayland--x11).
- **Android:** Build & install the APK via [android/README.md](android/README.md), then pick **Taktlicht** under **Settings → Display → Screen saver** (tap the settings gear or long-press in the app to configure).

## CLI Options

```bash
taktlicht --visualizer 00 --palette studio --display oled --fullscreen
taktlicht --demo --groove house --auto-cycle 5    # Cycle enabled visualizers every 5 minutes (0 = off)
taktlicht --auto-cycle-track-change --cycle-palettes  # Cycle visualizers & selected color schemes on track changes
taktlicht --no-now-playing        # Hide the Horizon Baseline Strip (Now Playing track info & cover matrix)
taktlicht --config                # Open the Configuration Dialog directly
taktlicht --list                  # List all visualizers, palettes, and display looks
taktlicht --show-config           # Print config.toml path
taktlicht --screensaver           # Fullscreen screensaver mode (exit on input)
taktlicht --audio-bridge          # Background local audio bridge for macOS Screen Saver
```

## Documentation

- [docs/building-and-installing.md](docs/building-and-installing.md) — Prebuilt downloads, build prerequisites, installation, permissions, troubleshooting, and uninstalling
- [docs/visual-design.md](docs/visual-design.md) — Visual design system & guide for adding new visualizations
- [docs/architecture.md](docs/architecture.md) — Rust + `wgpu` crate layout, DSP pipeline, and native FFI architecture
- [docs/screensaver-notes.md](docs/screensaver-notes.md) — Platform engineering notes (macOS `.appex`, Windows `.scr`, Linux, Android)
- [docs/adr/](docs/adr/README.md) — Architecture Decision Records
- [AGENTS.md](AGENTS.md) — Contributor & AI coding agent guide
