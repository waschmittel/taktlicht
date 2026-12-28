# ADR-0002: Pitch-Black OLED Discipline & 6-Token Semantic Palettes

- **Status:** Accepted
- **Date:** 2026-12-28

## Context

Taktlicht is designed specifically for Mini-LED (MacBook Pro) and OLED displays where true `#000000` pixels shut off local dimming zones and subpixels completely.

## Decision

1. **Zero inactive gray clutter:** Canvas clears to exact `(0.0, 0.0, 0.0, 1.0)`. Inactive VU squircles, placeholder cells, bezels, and dark-gray cards are omitted completely rather than drawn dimmed.
2. **Semantic 6-token palettes:** All visualizers consume `Palette` tokens (`low`, `mid`, `high`, `secondary`, `ink`, `vu_color(norm)`) and never hardcode RGB values.
3. **Orthogonality:** Any of the 9 palettes (`Studio Green`, `Monochrome`, `Warm Amber`, `Synthwave`, `VFD Cyan-Mint`, `P31 Phosphor`, `Crimson Night`, `Nordic Ice`, `Sunset Heat`) works across all 25 visualizers and all 4 display emulations.

## Consequences

- Adding a new palette automatically themes all 25 visualizers without touching visualizer code.
- Unit tests can enforce silence discipline and contrast hierarchy across all palettes.
