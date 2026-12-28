//! Crisp Inter Display (`ExtraLight 200` & `Light 300`) clock typography + 5x7 squircle matrix digits.
//!
//! All digital clock visualizers (`#30`, `#38`, `#44`, `#45`, `#49`, `#50`, `#51`, `#52`) call
//! `draw_beat_clock` so they share sleek sans-serif display numerals (`Inter Display`, SIL OFL 1.1)
//! and a beat-pulsing `:` in `palette.low`. `#46` intentionally retains its 5x7 squircle matrix.

use crate::ClockTime;
use crate::palette::Palette;
use crate::primitives::DrawList;
use ab_glyph::{Font, FontRef, GlyphId, PxScale, point};
use std::sync::OnceLock;

const INTER_EXTRALIGHT_TTF: &[u8] =
    include_bytes!("../assets/fonts/InterDisplay-ExtraLight-Digits.ttf");
const INTER_LIGHT_TTF: &[u8] = include_bytes!("../assets/fonts/InterDisplay-Light-Digits.ttf");

/// Ordered glyph set baked into the 6x4 clock atlas (`11` glyphs per weight x `2` weights).
pub const CLOCK_GLYPHS: [char; 11] = ['0', '1', '2', '3', '4', '5', '6', '7', '8', '9', ':'];
pub const ATLAS_COLS: usize = 6;
pub const ATLAS_ROWS: usize = 4;

/// Number of `em` units spanned by one square atlas cell (`> max glyph extent + 2 * PAD_EM`).
const CELL_EM_SPAN: f32 = 1.05;
/// Padding around each glyph bounding box in `em` units so bilinear edge sampling never clips.
const GLYPH_PAD_EM: f32 = 0.04;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClockAlign {
    /// Centers the exact tight visual ink bounding box of `HH:MM` horizontally at `x`
    /// so every centered clock sits symmetrically in the viewport and between flanking bars.
    Center,
    /// Right-aligns the clock at `x` (`#51`).
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClockWeight {
    /// Weight 200 (`#38`, `#45`, `#49`, `#50`, `#51`, `#52`) — whisper-thin display numerals.
    ExtraLight = 0,
    /// Weight 300 (`#30`, `#44`) — slightly firmer light display numerals.
    Light = 1,
}

#[derive(Debug, Clone, Copy)]
struct GlyphMetrics {
    /// Padded glyph quad bounds `[min_x, min_y, max_x, max_y]` in `em` units relative to baseline origin.
    box_em: [f32; 4],
    /// Tight horizontal ink bounds `[min_x, max_x]` in `em` units (without bilinear pad).
    ink_x_em: [f32; 2],
    /// Horizontal advance in `em` units.
    advance_em: f32,
    /// Baseline origin `(u, v)` inside the unit `[0, 1]^2` atlas cell.
    cell_origin_uv: [f32; 2],
    /// Precomputed `[u0, v0, u1, v1]` UV rect inside the full `6x4` atlas.
    atlas_uv: [f32; 4],
    /// Raw glyph id for kerning queries.
    gid: GlyphId,
}

struct WeightMetrics {
    font: FontRef<'static>,
    units_per_em: f32,
    height_unscaled: f32,
    glyphs: [GlyphMetrics; 11],
    /// Optical vertical midpoint of `'0'` in `em` units relative to baseline (negative = above baseline).
    digit_mid_y_em: f32,
    /// Optical vertical midpoint of `':'` in `em` units relative to baseline.
    colon_mid_y_em: f32,
    /// Optical horizontal midpoint of `':'` in `em` units relative to pen origin.
    colon_mid_x_em: f32,
}

impl WeightMetrics {
    fn load(bytes: &'static [u8], weight_idx: usize) -> Self {
        let font = FontRef::try_from_slice(bytes).expect("embedded Inter Display font is valid");
        let units_per_em = font.units_per_em().expect("Inter Display has units_per_em");
        let height_unscaled = font.height_unscaled();
        let ref_em = 1000.0_f32;
        let ref_scale = PxScale::from(ref_em * (height_unscaled / units_per_em));

        let mut raw_mid_y = [0.0_f32; 11];
        let mut raw_mid_x = [0.0_f32; 11];
        let glyphs = std::array::from_fn(|i| {
            let ch = CLOCK_GLYPHS[i];
            let gid = font.glyph_id(ch);
            let advance_em = font.h_advance_unscaled(gid) / units_per_em;
            let bb = font
                .outline_glyph(gid.with_scale(ref_scale))
                .expect("Inter Display digit/colon has outline")
                .px_bounds();
            let min_x = bb.min.x / ref_em;
            let min_y = bb.min.y / ref_em;
            let max_x = bb.max.x / ref_em;
            let max_y = bb.max.y / ref_em;
            raw_mid_x[i] = (min_x + max_x) * 0.5;
            raw_mid_y[i] = (min_y + max_y) * 0.5;

            let box_min_x = min_x - GLYPH_PAD_EM;
            let box_min_y = min_y - GLYPH_PAD_EM;
            let box_max_x = max_x + GLYPH_PAD_EM;
            let box_max_y = max_y + GLYPH_PAD_EM;

            let origin_u = 0.5 - ((min_x + max_x) * 0.5) / CELL_EM_SPAN;
            let origin_v = 0.5 - ((min_y + max_y) * 0.5) / CELL_EM_SPAN;

            let local_u0 = (origin_u + box_min_x / CELL_EM_SPAN).clamp(0.0, 1.0);
            let local_u1 = (origin_u + box_max_x / CELL_EM_SPAN).clamp(0.0, 1.0);
            let local_v0 = (origin_v + box_min_y / CELL_EM_SPAN).clamp(0.0, 1.0);
            let local_v1 = (origin_v + box_max_y / CELL_EM_SPAN).clamp(0.0, 1.0);

            let col = i % ATLAS_COLS;
            let row = weight_idx * 2 + (i / ATLAS_COLS);
            let atlas_uv = [
                (col as f32 + local_u0) / ATLAS_COLS as f32,
                (row as f32 + local_v0) / ATLAS_ROWS as f32,
                (col as f32 + local_u1) / ATLAS_COLS as f32,
                (row as f32 + local_v1) / ATLAS_ROWS as f32,
            ];

            GlyphMetrics {
                box_em: [box_min_x, box_min_y, box_max_x, box_max_y],
                ink_x_em: [min_x, max_x],
                advance_em,
                cell_origin_uv: [origin_u, origin_v],
                atlas_uv,
                gid,
            }
        });

        Self {
            font,
            units_per_em,
            height_unscaled,
            glyphs,
            digit_mid_y_em: raw_mid_y[0],
            colon_mid_y_em: raw_mid_y[10],
            colon_mid_x_em: raw_mid_x[10],
        }
    }

    fn kern_em(&self, a: usize, b: usize) -> f32 {
        self.font
            .kern_unscaled(self.glyphs[a].gid, self.glyphs[b].gid)
            / self.units_per_em
    }
}

struct ClockFontBank {
    weights: [WeightMetrics; 2],
}

fn font_bank() -> &'static ClockFontBank {
    static BANK: OnceLock<ClockFontBank> = OnceLock::new();
    BANK.get_or_init(|| ClockFontBank {
        weights: [
            WeightMetrics::load(INTER_EXTRALIGHT_TTF, 0),
            WeightMetrics::load(INTER_LIGHT_TTF, 1),
        ],
    })
}

/// Chooses an atlas cell resolution bucket (`128`, `256`, `384`, or `512`) so:
/// - rendered clocks stay ~1:1 sharp from `320x200` preview windows to 5K/6K Retina displays,
/// - `atlas_w = 6 * cell_px` is always a multiple of `256` (`wgpu::COPY_BYTES_PER_ROW_ALIGNMENT`),
/// - `atlas_w <= 3072 <= 4096` (supported on every Metal / DX12 / Vulkan / GLES3 GPU).
pub fn recommended_atlas_cell_px(phys_h: u32) -> u32 {
    if phys_h <= 450 {
        128
    } else if phys_h <= 1000 {
        256
    } else if phys_h <= 1650 {
        384
    } else {
        512
    }
}

/// Rasterizes the full `6x4` `R8Unorm` clock glyph atlas for `cell_px` (`128..=512`).
/// Returns `(atlas_width, atlas_height, r8_pixels)`.
pub fn rasterize_clock_atlas(cell_px: u32) -> (u32, u32, Vec<u8>) {
    let bank = font_bank();
    let atlas_w = cell_px * ATLAS_COLS as u32;
    let atlas_h = cell_px * ATLAS_ROWS as u32;
    let mut pixels = vec![0u8; (atlas_w * atlas_h) as usize];

    let cell_f = cell_px as f32;
    let em_px = cell_f / CELL_EM_SPAN;

    for (weight_idx, wm) in bank.weights.iter().enumerate() {
        let px_scale = PxScale::from(em_px * (wm.height_unscaled / wm.units_per_em));
        for (i, gm) in wm.glyphs.iter().enumerate() {
            let col = (i % ATLAS_COLS) as u32;
            let row = (weight_idx * 2 + (i / ATLAS_COLS)) as u32;
            let cell_x0 = (col * cell_px) as i32;
            let cell_y0 = (row * cell_px) as i32;
            let cell_x1 = cell_x0 + cell_px as i32;
            let cell_y1 = cell_y0 + cell_px as i32;

            let pos = point(gm.cell_origin_uv[0] * cell_f, gm.cell_origin_uv[1] * cell_f);
            let glyph = gm.gid.with_scale_and_position(px_scale, pos);
            if let Some(outlined) = wm.font.outline_glyph(glyph) {
                let bb = outlined.px_bounds();
                let gx0 = cell_x0 + bb.min.x.floor() as i32;
                let gy0 = cell_y0 + bb.min.y.floor() as i32;
                outlined.draw(|dx, dy, cov| {
                    let px = gx0 + dx as i32;
                    let py = gy0 + dy as i32;
                    if px >= cell_x0 && px < cell_x1 && py >= cell_y0 && py < cell_y1 {
                        let idx = (py as u32 * atlas_w + px as u32) as usize;
                        let val = (cov.clamp(0.0, 1.0) * 255.0).round() as u8;
                        pixels[idx] = pixels[idx].max(val);
                    }
                });
            }
        }
    }

    (atlas_w, atlas_h, pixels)
}

/// Draws a sleek thin sans-serif `HH:MM` clock (Inter Display ExtraLight/Light) whose `:` pulses
/// with `beat` in `palette.low`. `ClockAlign::Center` centers the exact visual ink bounding box at `x`.
#[allow(clippy::too_many_arguments)]
pub fn draw_beat_clock(
    list: &mut DrawList,
    x: f32,
    y: f32,
    font_size: f32,
    weight: ClockWeight,
    align: ClockAlign,
    clock: ClockTime,
    beat: f32,
    palette: &Palette,
) {
    let em = font_size.max(12.0);
    let wm = &font_bank().weights[weight as usize];

    let h0 = ((clock.hour / 10) % 10) as usize;
    let h1 = (clock.hour % 10) as usize;
    let m0 = ((clock.minute / 10) % 10) as usize;
    let m1 = (clock.minute % 10) as usize;
    let colon_idx = 10usize;

    let hh_kern = wm.kern_em(h0, h1);
    let mm_kern = wm.kern_em(m0, m1);
    let hh_w = (wm.glyphs[h0].advance_em + hh_kern + wm.glyphs[h1].advance_em) * em;
    let mm_w = (wm.glyphs[m0].advance_em + mm_kern + wm.glyphs[m1].advance_em) * em;
    let colon_adv = wm.glyphs[colon_idx].advance_em * em;
    let colon_slot = (em * 0.28).max(colon_adv);

    let (hh_x, colon_cx, mm_x) = match align {
        ClockAlign::Center => {
            let half_c = colon_slot * 0.5;
            let raw_hh_x = x - half_c - hh_w;
            let raw_mm_x = x + half_c;
            let raw_m1_x = raw_mm_x + (wm.glyphs[m0].advance_em + mm_kern) * em;
            let ink_left = raw_hh_x + wm.glyphs[h0].ink_x_em[0] * em;
            let ink_right = raw_m1_x + wm.glyphs[m1].ink_x_em[1] * em;
            let shift = x - 0.5 * (ink_left + ink_right);
            (raw_hh_x + shift, x + shift, raw_mm_x + shift)
        }
        ClockAlign::Right => {
            let mm_start = x - mm_w;
            let colon_center = mm_start - colon_slot * 0.5;
            let hh_start = mm_start - colon_slot - hh_w;
            (hh_start, colon_center, mm_start)
        }
    };

    // Optically center digits and colon vertically on `y`
    let digit_baseline_y = y - wm.digit_mid_y_em * em;
    let colon_baseline_y = y - wm.colon_mid_y_em * em;

    let ink = Palette::with_alpha(palette.ink, 0.94);
    let colon_col = Palette::with_alpha(palette.low, 0.22 + beat.clamp(0.0, 1.0) * 0.78);

    let emit = |list: &mut DrawList, idx: usize, pen_x: f32, base_y: f32, col: [f32; 4]| {
        let gm = wm.glyphs[idx];
        let gx = pen_x + gm.box_em[0] * em;
        let gy = base_y + gm.box_em[1] * em;
        let gw = (gm.box_em[2] - gm.box_em[0]) * em;
        let gh = (gm.box_em[3] - gm.box_em[1]) * em;
        list.glyph([gx, gy, gw, gh], gm.atlas_uv, col);
    };

    emit(list, h0, hh_x, digit_baseline_y, ink);
    emit(
        list,
        h1,
        hh_x + (wm.glyphs[h0].advance_em + hh_kern) * em,
        digit_baseline_y,
        ink,
    );

    let colon_pen_x = colon_cx - wm.colon_mid_x_em * em;
    emit(list, colon_idx, colon_pen_x, colon_baseline_y, colon_col);

    emit(list, m0, mm_x, digit_baseline_y, ink);
    emit(
        list,
        m1,
        mm_x + (wm.glyphs[m0].advance_em + mm_kern) * em,
        digit_baseline_y,
        ink,
    );
}

/// Crisp 5x7 bitmap font for `#46` Squircle-Matrix Beat Clock.
pub fn glyph_5x7(ch: char) -> &'static [&'static str; 7] {
    match ch {
        '0' => &[
            "01110", "10001", "10011", "10101", "11001", "10001", "01110",
        ],
        '1' => &[
            "00100", "01100", "00100", "00100", "00100", "00100", "01110",
        ],
        '2' => &[
            "01110", "10001", "00001", "00110", "01000", "10000", "11111",
        ],
        '3' => &[
            "11110", "00001", "00001", "01110", "00001", "00001", "11110",
        ],
        '4' => &[
            "00010", "00110", "01010", "10010", "11111", "00010", "00010",
        ],
        '5' => &[
            "11111", "10000", "11110", "00001", "00001", "10001", "01110",
        ],
        '6' => &[
            "01110", "10000", "11110", "10001", "10001", "10001", "01110",
        ],
        '7' => &[
            "11111", "00001", "00010", "00100", "01000", "01000", "01000",
        ],
        '8' => &[
            "01110", "10001", "10001", "01110", "10001", "10001", "01110",
        ],
        '9' => &[
            "01110", "10001", "10001", "01111", "00001", "00010", "01100",
        ],
        ':' => &["000", "010", "010", "000", "010", "010", "000"],
        _ => &[
            "00000", "00000", "00000", "00000", "00000", "00000", "00000",
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PaletteId;
    use crate::primitives::KIND_GLYPH;

    #[test]
    fn clock_atlas_rasterizes_all_22_glyphs_with_valid_coverage_and_uvs() {
        let bank = font_bank();
        for wm in &bank.weights {
            for gm in &wm.glyphs {
                assert!(gm.advance_em > 0.1 && gm.advance_em < 1.0);
                assert!(gm.atlas_uv[0] >= 0.0 && gm.atlas_uv[2] <= 1.0);
                assert!(gm.atlas_uv[1] >= 0.0 && gm.atlas_uv[3] <= 1.0);
                assert!(gm.atlas_uv[2] > gm.atlas_uv[0]);
                assert!(gm.atlas_uv[3] > gm.atlas_uv[1]);
            }
        }

        let cell_px = 128;
        let (w, h, pixels) = rasterize_clock_atlas(cell_px);
        assert_eq!(w, cell_px * ATLAS_COLS as u32);
        assert_eq!(h, cell_px * ATLAS_ROWS as u32);
        assert_eq!(pixels.len(), (w * h) as usize);
        assert_eq!(w % 256, 0, "atlas row bytes must satisfy wgpu alignment");

        // Every one of the 22 glyph cells must have non-zero ink pixels
        for weight_idx in 0..2 {
            for (i, ch) in CLOCK_GLYPHS.iter().enumerate() {
                let col = (i % ATLAS_COLS) as u32;
                let row = (weight_idx * 2 + (i / ATLAS_COLS)) as u32;
                let mut lit = 0usize;
                for dy in 0..cell_px {
                    for dx in 0..cell_px {
                        let px = col * cell_px + dx;
                        let py = row * cell_px + dy;
                        if pixels[(py * w + px) as usize] > 128 {
                            lit += 1;
                        }
                    }
                }
                assert!(
                    lit > 10,
                    "glyph '{ch}' (weight {weight_idx}) must rasterize visibly"
                );
            }
        }
    }

    #[test]
    fn draw_beat_clock_emits_5_glyph_quads_and_centers_visually() {
        let mut list = DrawList::with_capacity(16);
        let pal = PaletteId::StudioGreen.palette();
        draw_beat_clock(
            &mut list,
            640.0,
            400.0,
            160.0,
            ClockWeight::ExtraLight,
            ClockAlign::Center,
            ClockTime {
                hour: 11,
                minute: 48,
            },
            0.8,
            &pal,
        );
        assert_eq!(list.len(), 5);
        for inst in list.instances() {
            assert_eq!(inst.params[0], KIND_GLYPH);
        }
        let min_x = list
            .instances()
            .iter()
            .map(|g| g.p0[0] - g.p1[0])
            .fold(f32::INFINITY, f32::min);
        let max_x = list
            .instances()
            .iter()
            .map(|g| g.p0[0] + g.p1[0])
            .fold(f32::NEG_INFINITY, f32::max);
        assert!((0.5 * (min_x + max_x) - 640.0).abs() < 0.5);
        // Colon (index 2) remains vertically centered at y = 400
        let colon = list.instances()[2];
        assert!((colon.p0[1] - 400.0).abs() < 1.5);
    }
}
