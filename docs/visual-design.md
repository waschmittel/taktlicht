# Visual Design System & Guide for Adding New Visualizations

This document captures the aesthetic philosophy and concrete visual rules of **Taktlicht**. Read it before designing or implementing any new visualizer, palette, or display emulation.

## Design Philosophy

Taktlicht draws from **Dieter Rams / Braun**, **Teenage Engineering**, and **1980s studio metering hardware** reimagined for modern **Mini-LED and OLED displays**:

- **Darkness is the canvas, not a dark gray box.** Pure `#000000` (`rgba(0, 0, 0, 1)`) dominates the frame. Active light should earn every lit pixel so Mini-LED local dimming zones stay completely off across quiet regions and around margins.
- **Precision over spectacle.** Crisp vector geometry, intentional rhythm, and restrained physical ballistics beat noisy rainbow particles or heavy glows.
- **Honest signal representation.** Motion should visibly correspond to real musical structure — sub-bass weight, stereo L/R independence, transient snap, harmonic tilt, and steady tempo — rather than pseudo-random jitter.

## Core Rules for Every Visualizer

### 1. Pure `#000000` Discipline (No Inactive Gray)
- **Never** draw unlit background slots, pale-gray placeholder squircles, simulated metal bezels, glass panels, or faint full-screen grids.
- Below an activation threshold (typically `0.02–0.06` normalized energy), emit **nothing** for that bar/segment/dot so silence collapses to pure pitch black (or calm time-only on Clock Visualizers).
- When a structural horizon or divider line is needed (`#02`, `#11`, `#32`, `#49`), keep it a razor-thin `1.0 px` line at `<= 18%` opacity (`Palette::with_alpha(palette.ink, 0.14..0.18)`).

### 2. Squircle & Geometry Proportions
- **Squircle rounding:** Use `radius = min(w * 0.34, h * 0.42, 4.5)` so segments feel like tactile studio LEDs — softer than harsh rectangles, crisper than bubbly pills.
- **Classic 24-segment VU tiering (`#00`, `#31b`, `#38`, `#44`, `#45`):**
  - `0.00 .. 0.667` (segments `0..16`): `palette.low`
  - `0.667 .. 0.875` (segments `16..21`): `palette.mid`
  - `0.875 .. 1.000` (segments `21..24`): `palette.high`
  - Always use `palette.vu_color(norm)` so all 9 palettes share identical visual energy hierarchy.
- **Peak Caps:** Float peak-hold indicators slightly detached above/outside active bars at `0.88–0.94` alpha. Peak physics (`taktlicht-dsp`) holds for `~360 ms` before accelerating downward under gravity.
- **Tight, edge-to-edge margins:** Keep outer margins small and consistent in all directions (`~1.8%` horizontal, `~2.4%–3.0%` vertical, `>= 8–10 px`) so visualizers fill the OLED canvas boldly without clipping peak caps or leaving thick empty black borders.

### 3. Semantic 6-Token Palette Contract
Never hardcode RGB/hex values inside a visualizer. Every palette provides:

| Token | Role | Examples (`Studio Green` / `Monochrome` / `Synthwave`) |
| --- | --- | --- |
| `low` | Normal audio energy, bass, beat colon, beat second hand | `#1db954` / `#94a3b8` / `#06b6d4` |
| `mid` | Elevated energy (`67–87%`), treble highlights, accent shockwaves | `#eab308` / `#e2e8f0` / `#ec4899` |
| `high` | Peak/clipping (`87–100%`), redline caps, extreme oscilloscope crests | `#ef4444` / `#ffffff` / `#fde047` |
| `secondary` | Secondary chromatic contrast (aurora strands, mid rings on `#08`/`#39`) | `#38bdf8` / `#64748b` / `#a855f7` |
| `ink` | Clock numerals, analog hour/minute hands, hairline stems, peak hairlines (avoid overusing neutral `ink` on primary ring/woofer bodies) | `#f8fafc` / `#ffffff` / `#fdf2f8` |

When designing a **new palette**, verify:
- Clear perceptual brightness/hue step from `low → mid → high` so peaks pop immediately.
- `ink` stays legible against `#000000` even after CRT scanline darkening (`~35%` average luminance reduction) and VFD anode mesh overlay.
- Avoid muddying low-saturation dark colors that disappear under scanlines.

### 4. Motion, Physics & ProMotion Independence
- **Asymmetric ballistics:** Fast attack (`~25 /s`) for transient crispness, smoother exponential release (`~7.5 /s`) so bars don't buzz nervously.
- **Weighty bass vs. nimble treble:** Bass-driven shapes (`#39`, `#42`) use spring-damper inertia; treble elements (`#33`, `#51`) scroll faster (`4×` vs `2×` mid vs `1×` bass).
- **Zero framerate assumptions:** All time steps use `dt` (clamped `<= 0.05 s`) or fixed-rate accumulators (`30 Hz` phosphor decay, fixed scroll intervals). A visualizer must feel identical on 60 Hz, 120 Hz ProMotion, and 144 Hz monitors.

### 5. Clock Integration Standards
- **Digital clocks (`#30`, `#38`, `#44`, `#45`, `#49`, `#50`, `#51`, `#52`):**
  - Render via `clock::draw_beat_clock(...)` — sleek embedded **Inter Display** (`ExtraLight 200` / `Light 300`, SIL OFL 1.1) numerals in `palette.ink` at `94%` alpha, with `ClockAlign::Center` centering the tight visual ink bounding box of `HH:MM` horizontally and the `:` pulsing smoothly with `frame.beat` (`alpha = 0.22 + beat * 0.78`) in `palette.low`.
  - Keep clocks unobstructed: never let chaotic bright spectrum bars cross directly over digits without ample separation (`#38` reserves corner-safe perimeter clearance with no corner arc lines; `#45` anchors VU in the lower half; `#50` flanks the visually centered clock symmetrically with stereo pillars; `#51` tucks `HH:MM` cleanly in the upper-right margin with `ClockAlign::Right` and no seconds).
- **Squircle-Matrix Clock (`#46`):** Uses retro 5×7 rounded squircle digits with calm dimmed `palette.ink` (`0.30` alpha) for unfilled cells, smooth fractional per-column live 20-band spectrum fill (bass across `HH` → treble across `MM`), and floating peak-hold highlights, with only the `:` pulsing with `frame.beat`.
- **Analog Clock (`#47`):** Bold `palette.ink` hour/minute hands + `palette.low` second hand driven by `frame.beat_second_display` (holds until each locked beat lands before snapping to exact sub-second wall-clock time so it steps on every beat while staying truthful to real time), surrounded by 12 thick frequency hour-ticks with flat, wider tangential peak caps.

### 6. Display-Emulation Orthogonality
- Visualizers emit clean, crisp vector primitives (`DrawList`) and **never** inspect `DisplayMode`.
- Keep strokes `>= 1.5 px` at 1× logical scale so thin hairlines don't alias out or beat unpleasantly against `3 px` CRT scanlines or `4×4` VFD anode mesh grids.

### 7. Anti-Patterns to Avoid
- Rainbow HSV cycling or unmotivated neon gradients.
- Full-screen background fills, glowing fog clouds, or gray boxes that defeat Mini-LED dimming.
- Uncontrolled high-frequency jitter (always smooth through `taktlicht-dsp`).
- Overlapping orthogonal bar rails in corners (always reserve corner clearance as in `#38`).
- Hardcoded pixel sizes that don't scale cleanly from a `320×200` preview pane to a `5120×2880` 5K display.

## Checklist for Adding a New Visualizer

- [ ] Pure `#000000` background with zero inactive gray elements
- [ ] Uses only `Palette` semantic tokens (`low`, `mid`, `high`, `secondary`, `ink`)
- [ ] Scales cleanly across `16:10`, `16:9`, `21:9`, and small preview windows
- [ ] Readable and distortion-free under all 4 display emulations (`OLED Pure`, `CRT`, `CRT + Phosphor`, `VFD`)
- [ ] If it includes a digital clock, uses `draw_beat_clock(...)` (beat-pulsing colon, no obstructed digits)
- [ ] Passes `cargo test --workspace` (finite coordinates, silence discipline, zero warnings)
