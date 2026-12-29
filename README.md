<div align="center">
  <img src="assets/icon.png" width="108" height="108" alt="Taktlicht icon" />

  <h1>Taktlicht</h1>

  <p>A calm, minimalist music visualizer and screensaver for <strong>Mac, Windows, Linux, Android, and Web</strong>.<br />
  25 beat-reactive &amp; clock visuals on pure black — designed to look great on OLED and Mini-LED screens.</p>

  <p>
    <a href="https://waschmittel.github.io/taktlicht/"><img src="https://img.shields.io/badge/⚡%20Try%20Web%20App-1db954?style=for-the-badge" alt="Try Taktlicht Web App" /></a>
    <a href="https://youtu.be/jgBcEtzCrR8"><img src="https://img.shields.io/badge/▶%20Watch%2060fps%20Demo-FF0000?style=for-the-badge&logo=youtube&logoColor=white" alt="Watch 60fps Demo on YouTube" /></a>
    <a href="https://github.com/waschmittel/taktlicht/releases"><img src="https://img.shields.io/badge/⬇%20Download%20Latest-111111?style=for-the-badge" alt="Download Latest Release" /></a>
  </p>

  <br />

  <img src="assets/demo-matrix.gif" width="100%" alt="Taktlicht 5x5 matrix demo showing all 25 real-time visualizations reacting to music on pure black" />

  <p><em>All 25 visualizations reacting to music at once across Taktlicht's 9 color themes.</em></p>
</div>

---

## What It Does

**Taktlicht** (*German: beat + light*) turns whatever music is playing on your device into a crisp, distraction-free display:

- **Pure black background:** No gray bars, borders, or background clutter — unlit parts of the screen stay completely black.
- **Works with any music app:** Reacts directly to your system audio (Spotify, Apple Music, YouTube, browser, etc.) with no extra audio drivers to install. Also includes 4 built-in demo grooves if nothing is playing.
- **25 visuals, 9 color themes, 4 screen looks:** Mix and match spectrum meters, scrolling ribbons, pulsing rings, and minimalist clocks across **OLED**, **CRT**, **CRT + Phosphor**, and **VFD** looks.
- **Optional Now Playing bar:** Shows the current song, artist, pixel-art album cover, and a thin progress line along the bottom (toggle anytime with `N`).
- **App or Screen Saver:** Use it in a window, fullscreen, or as your system screensaver with automatic cycling on a timer or when the song changes.

---

## Download & Install

Prebuilt downloads for every platform are on the **[Releases page](https://github.com/waschmittel/taktlicht/releases)**.

> [!NOTE]
> Taktlicht is open source and doesn't use a paid Apple Developer ID or Windows code-signing certificate yet, so macOS and Windows will show a standard first-run warning on manual downloads. On Mac, installing with **Homebrew** handles this automatically.

### macOS (14.2+, Apple Silicon)

**With [Homebrew](https://brew.sh)** *(easiest — clears the macOS download warning automatically)*:

```bash
# Standalone app only
brew install waschmittel/taktlicht/taktlicht

# App + macOS Screen Saver
brew install waschmittel/taktlicht/taktlicht-screensaver
```

Then open **Taktlicht** once and allow **System Audio Recording** when asked so it can listen to your music.

<details>
<summary>Manual macOS install &amp; Screen Saver tips</summary>

1. Download either `Taktlicht-macos-standalone-arm64-*.app.zip` (app only) or `Taktlicht-macos-appex-arm64-*.app.zip` (app + Screen Saver) from **[Releases](https://github.com/waschmittel/taktlicht/releases)**.
2. Unzip and move `Taktlicht.app` into `/Applications`.
3. If macOS blocks opening it, either go to **System Settings → Privacy & Security → Open Anyway**, or run:
   ```bash
   xattr -dr com.apple.quarantine /Applications/Taktlicht.app
   ```
4. Open **Taktlicht** once and allow **System Audio Recording**.
5. **For the Screen Saver:** Open **System Settings → Screen Saver** *(or **Wallpaper → Screen Saver** on macOS 26)* and choose **Taktlicht**. Click **Options…** to customize.
   - Because macOS restricts Screen Savers from listening to audio directly, run `/Applications/Taktlicht.app/Contents/MacOS/taktlicht --audio-bridge` if you want the Screen Saver to react to live music (or use built-in demo grooves in **Options…**).
   - After an upgrade, run `killall WallpaperAgent` so macOS loads the new version.

</details>

<details>
<summary>Windows (10 / 11)</summary>

1. Download `Taktlicht-windows-standalone-x86_64-*.exe` (standalone app) or `Taktlicht-windows-screensaver-x86_64-*.scr` (Windows Screen Saver) from **[Releases](https://github.com/waschmittel/taktlicht/releases)**.
2. Right-click the file → **Properties** → check **Unblock** → **OK**.
3. Double-click the `.exe` to run (press `F` for fullscreen), or right-click the `.scr` → **Install** to set it as your Screen Saver.
4. If Windows SmartScreen appears, click **More info → Run anyway**.

</details>

<details>
<summary>Linux</summary>

1. Download `Taktlicht-linux-standalone-x86_64-*.tar.gz` from **[Releases](https://github.com/waschmittel/taktlicht/releases)** and extract it.
2. Run `./taktlicht` (press `F` for fullscreen).
3. Want to use it as a screensaver? Point `hypridle`, `swayidle`, or `xscreensaver` to `taktlicht --screensaver` — examples are in **[docs/building-and-installing.md](docs/building-and-installing.md#linux-wayland--x11)**.

</details>

<details>
<summary>Android</summary>

1. Download `Taktlicht-android-*.apk` from **[Releases](https://github.com/waschmittel/taktlicht/releases)** and install it.
2. Open **Taktlicht** once and allow audio permission. Swipe left/right to change visuals, tap to change colors, double-tap for CRT/VFD looks, and long-press for settings.
3. To use it as your Screen Saver, go to **Settings → Display → Screen saver** and pick **Taktlicht**.

</details>

<details>
<summary>Web (Browser &amp; iPhone / iPad Home Screen App)</summary>

Try it live on **[waschmittel.github.io/taktlicht](https://waschmittel.github.io/taktlicht/)** (or open the **[Web Visualizer](https://waschmittel.github.io/taktlicht/app/)** directly). It runs the exact Rust DSP and `wgpu` engine (WebGPU with automatic WebGL2 fallback) in your browser via WebAssembly:

- **iPhone &amp; iPad:** Open **[waschmittel.github.io/taktlicht/app/](https://waschmittel.github.io/taktlicht/app/)** in Safari and tap **Share → Add to Home Screen** to install Taktlicht as a full-screen standalone app with microphone input and screen wake lock.
- **Microphone:** Click **Microphone** in the HUD or Settings (automatically disables browser voice filtering like AEC/AGC/NS for clean music response; supports choosing a specific input device and gain).
- **System / Tab Audio:** Click **System Audio** in Chrome, Edge, or Brave on desktop to capture a Browser Tab (*"Share tab audio"*) or Entire Screen (*"Also share system audio"* on Chrome 141+ / macOS 14.2+).
- **Run locally:**
  ```bash
  rustup target add wasm32-unknown-unknown
  cargo install wasm-bindgen-cli --version 0.2.131 --locked
  ./scripts/run-web.sh
  ```

</details>

---

## Controls

Move your mouse anytime in the app to see the shortcuts bar for 3 seconds.

| Key | What it does |
| --- | --- |
| `←` / `→` | Switch visualization |
| `C` / `Shift+C` | Switch color theme |
| `D` | Switch screen look (`OLED` → `CRT` → `CRT + Phosphor` → `VFD`) |
| `N` | Show / hide the **Now Playing** bar |
| `A` | Auto-cycle visuals (`Off` → `Timer` → `On Song Change`) |
| `F` | Toggle fullscreen |
| `O` or `,` | Open **Settings** (pick favorite visuals, colors, and auto-cycle options) |
| `Space` | Pause / resume |
| `Esc` / `Q` | Close settings or quit |

---

## All 25 Visualizations

<details>
<summary>Browse the full list of visualizations &amp; color themes</summary>

- **Spectrum (7):** `#00` Vertical Squircle VU, `#01` Floating Peak Dots, `#02` Mirror Spectrum, `#04` Matrix Oscilloscope, `#07` Hairline Needle Forest, `#11` Stereo Multi-Band Pillars, `#22` Aurora Vertical Curtains
- **Scrolling (3):** `#31b` Scrolling VU Tape, `#32` Stereo Scrolling Ribbon, `#33` Parallax 3-Band Lines
- **Beat & Motion (5):** `#08` Breathing Concentric Rings, `#36` Beat-Shockwave Grid, `#37` Beat Horizon Pulse, `#39` Spectral Beat Woofers, `#42` Bass-Core Polar Crown
- **Clocks (10):** `#30` Ambient Clock + Halo, `#38` Perimeter Frame Clock, `#44` Beat Clock + Scrolling VU, `#45` Squircle VU + Floating Clock, `#46` Squircle-Matrix Beat Clock, `#47` Analog Braun Clock (beat-synced second hand), `#49` Horizon Mirror Clock, `#50` Stereo Pillars Clock, `#51` Corner Clock + Parallax, `#52` Aurora Curtain Clock

**9 Color Themes:** Studio Green, Monochrome, Warm Amber, Synthwave, VFD Cyan-Mint, P31 Phosphor, Crimson Night, Nordic Ice, and Sunset Heat.

</details>

---

## Building from Source & Technical Docs

Want to build Taktlicht yourself, use CLI flags, or learn how it works under the hood?

- **[Building & Installing](docs/building-and-installing.md)** — Building from source, CLI options, permissions, troubleshooting, and uninstalling
- **[Visual Design Guide](docs/visual-design.md)** — Design principles and how to add new visualizations
- **[Architecture](docs/architecture.md)** — Rust + GPU rendering architecture
- **[Screen Saver Notes](docs/screensaver-notes.md)** — Platform details for macOS, Windows, Linux, and Android
- **[Contributor Guide](AGENTS.md)** — Development workflow and checks

---

<p align="center"><sub>Open source under the <a href="LICENSE">MIT License</a></sub></p>
