# ADR-0003: Instanced SDF Primitives & Single-Pass Display Emulations

- **Status:** Accepted
- **Date:** 2026-12-28

## Context

Early HTML5 prototypes using per-shape `shadowBlur` for CRT and VFD emulations caused severe framerate drops on Retina displays when rendering hundreds of squircles. At the same time, we want crisp anti-aliased geometry across all DPI scales and 60–120+ fps with negligible load.

## Decision

1. **Instanced SDF + glyph geometry (`prims.wgsl`):** All 25 visualizers emit compact 64-byte `PrimitiveInstance` structs (squircle, capsule/line, ring/arc, circle, or alpha-masked clock glyph, with optional linear gradient) into a reused `DrawList` uploaded and rendered in **one instanced GPU draw call**.
2. **Zero per-primitive blur:** `OLED Pure` renders directly to the swapchain (1 draw call/frame). `CRT`, `CRT + Phosphor`, and `VFD` render to an offscreen scene texture, perform a single `1/8`-resolution bilinear downsample for soft optical bloom, and composite scanlines / tube vignette / VFD anode mesh & cathode wires in one fullscreen WGSL pass (`post.wgsl`).
3. **Restrained CRT + Phosphor persistence:** Persistence is exclusively part of `DisplayMode::CrtPhosphor` (not standalone), updated on a dedicated ping-pong texture at a fixed `30 Hz` step (`0.72` decay, `< 0.008` snap to exact `0.0`), composited at `0.56` alpha behind the crisp live beam before scanlines are applied.
4. **Embedded Inter Display clock typography:** Digital clock visualizers use two subsetted (`0123456789:`, ~5 KB each) static **Inter Display** TrueType fonts (`ExtraLight 200` and `Light 300`, SIL OFL 1.1) rasterized via `ab_glyph` into a DPI-bucketed `R8Unorm` `6×4` glyph atlas bound directly to `prims.wgsl` (`KIND_GLYPH`).

## Consequences

- Locked 60–120+ fps on Apple Silicon and integrated GPUs with ~1–3% load.
- Display emulations stay 100% orthogonal to visualizers and preserve true `0.0` OLED black.
- Sleek neo-grotesque clock numerals (`Inter Display` 200/300) match the HTML mockups and render identically across macOS, Windows, Linux, and Android with zero runtime OS-font dependencies and zero extra draw calls.
