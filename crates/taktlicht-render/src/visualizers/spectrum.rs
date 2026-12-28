//! Core & Spectrum visualizers: #00, #01, #02, #04, #07, #11, #22.

use crate::palette::Palette;
use crate::primitives::DrawList;
use taktlicht_dsp::{AnalysisFrame, OSC_COLS, OSC_ROWS};

/// #00 — Vertical Squircle Spectrum VU (24 segments, zero inactive gray, floating peak caps).
pub fn draw_00_vertical_squircle_vu(
    list: &mut DrawList,
    frame: &AnalysisFrame,
    palette: &Palette,
    w: f32,
    h: f32,
    bands: usize,
) {
    let bands = bands.clamp(8, 48);
    let segs = 24usize;
    let (vals, peaks) = frame.sample_bins(bands);

    let pad_x = (w * 0.018).max(8.0);
    let pad_y = (h * 0.024).max(10.0);
    let uw = (w - pad_x * 2.0).max(10.0);
    let uh = (h - pad_y * 2.0).max(10.0);

    let col_gap = (uw * 0.012).clamp(2.0, 8.0);
    let col_w = ((uw - col_gap * (bands as f32 - 1.0)) / bands as f32).max(3.0);
    let seg_gap = (uh * 0.012).clamp(1.5, 3.5);
    let seg_h = ((uh - seg_gap * (segs as f32 - 1.0)) / segs as f32).max(2.0);
    let rad = (seg_h * 0.42).min(col_w * 0.34).min(4.5);

    for b in 0..bands {
        let x = pad_x + b as f32 * (col_w + col_gap);
        let lit = (vals[b].clamp(0.0, 1.0) * segs as f32).round() as usize;
        let peak_idx = if peaks[b] > 0.03 {
            Some(
                ((peaks[b].clamp(0.0, 1.0) * segs as f32).ceil() as usize)
                    .saturating_sub(1)
                    .min(segs - 1),
            )
        } else {
            None
        };

        for s in 0..segs {
            let is_lit = s < lit;
            let is_peak = !is_lit && peak_idx == Some(s);
            if !is_lit && !is_peak {
                continue; // Pure #000000 off pixel
            }
            let y = pad_y + (segs - 1 - s) as f32 * (seg_h + seg_gap);
            let base = palette.vu_color(s as f32 / segs as f32);
            let col = if is_peak {
                Palette::with_alpha(base, 0.88)
            } else {
                base
            };
            list.rect(x, y, col_w, seg_h, rad, col);
        }
    }
}

/// #01 — Floating Peak Dots (>97% off pixels with whisper-faint fading trails).
pub fn draw_01_floating_peak_dots(
    list: &mut DrawList,
    frame: &AnalysisFrame,
    palette: &Palette,
    w: f32,
    h: f32,
) {
    let bands = 28usize;
    let (vals, peaks) = frame.sample_bins(bands);
    let pad_x = (w * 0.022).max(10.0);
    let pad_y = (h * 0.032).max(12.0);
    let step = (w - pad_x * 2.0) / (bands as f32 - 1.0);
    let uh = h - pad_y * 2.0;

    for i in 0..bands {
        let x = pad_x + i as f32 * step;
        let py = pad_y + (1.0 - peaks[i]) * uh;
        let vy = pad_y + (1.0 - vals[i]) * uh;
        if vals[i] > 0.04 {
            list.line_grad(
                x,
                vy,
                x,
                h - pad_y,
                1.6,
                Palette::with_alpha(palette.low, 0.34),
                Palette::with_alpha(palette.low, 0.0),
            );
        }
        if peaks[i] > 0.03 {
            let sz = (step * 0.45).clamp(3.5, 8.0);
            let col = palette.vu_color(peaks[i]);
            list.rect(x - sz * 0.5, py - sz * 0.35, sz, sz * 0.7, 2.0, col);
        }
    }
}

/// #02 — Mirror Spectrum (exact 1:1 vertically mirrored spectrum with glossy black-glass reflection).
pub fn draw_02_stereo_mirror_spectrum(
    list: &mut DrawList,
    frame: &AnalysisFrame,
    palette: &Palette,
    w: f32,
    h: f32,
) {
    let bands = 36usize;
    let (vals, _) = frame.sample_bins(bands);
    let cy = h * 0.5;
    let pad_x = (w * 0.018).max(8.0);
    let gap = 3.0_f32;
    let bw = ((w - pad_x * 2.0 - gap * (bands as f32 - 1.0)) / bands as f32).max(2.0);

    list.line(
        pad_x,
        cy,
        w - pad_x,
        cy,
        1.0,
        Palette::with_alpha(palette.ink, 0.18),
    );

    for (i, &v) in vals.iter().enumerate() {
        if v < 0.02 {
            continue;
        }
        let bh = v * (h * 0.465);
        let x = pad_x + i as f32 * (bw + gap);
        let col = palette.vu_color(v);
        // Primary spectrum bar above the mirror plane
        list.rect(x, cy - bh - 1.5, bw, bh, bw * 0.45, col);
        // Exact 1:1 height mirror reflection fading gently downward into black glass
        list.rect_vgrad(
            [x, cy + 1.5, bw, bh],
            bw * 0.45,
            Palette::with_alpha(col, 0.18),
            Palette::with_alpha(col, 0.48),
        );
    }
}

/// #04 — Squircle Matrix Oscilloscope (44x20 crisp squircle LED matrix with phosphor decay).
pub fn draw_04_squircle_matrix_scope(
    list: &mut DrawList,
    frame: &AnalysisFrame,
    palette: &Palette,
    w: f32,
    h: f32,
) {
    let pad_x = (w * 0.018).max(8.0);
    let pad_y = (h * 0.026).max(10.0);
    let cw = (w - pad_x * 2.0) / OSC_COLS as f32;
    let ch = (h - pad_y * 2.0) / OSC_ROWS as f32;
    let gap = (cw.min(ch) * 0.22).clamp(1.5, 3.0);
    let cell_w = (cw - gap).max(2.0);
    let cell_h = (ch - gap).max(2.0);
    let rad = (cell_w * 0.35).min(cell_h * 0.35).min(3.5);
    let mid_r = (OSC_ROWS as f32 - 1.0) * 0.5;

    for r in 0..OSC_ROWS {
        let dist_mid = (r as f32 - mid_r).abs() / mid_r.max(1.0);
        let base_col = if dist_mid > 0.78 {
            palette.high
        } else if dist_mid > 0.50 {
            palette.mid
        } else {
            palette.low
        };
        for c in 0..OSC_COLS {
            let val = frame.osc_trail[r * OSC_COLS + c];
            if val < 0.06 {
                continue;
            }
            let x = pad_x + c as f32 * cw + gap * 0.5;
            let y = pad_y + r as f32 * ch + gap * 0.5;
            list.rect(
                x,
                y,
                cell_w,
                cell_h,
                rad,
                Palette::with_alpha(base_col, val.min(1.0)),
            );
        }
    }
}

/// #07 — Hairline Needle Forest (48 architectural needles + glowing peak-colored tip dots).
pub fn draw_07_hairline_needle_forest(
    list: &mut DrawList,
    frame: &AnalysisFrame,
    palette: &Palette,
    w: f32,
    h: f32,
) {
    let n = 48usize;
    let (vals, _) = frame.sample_bins(n);
    let pad_x = (w * 0.020).max(8.0);
    let base_y = h * 0.965;
    let max_h = h * 0.92;
    let step = (w - pad_x * 2.0) / (n as f32 - 1.0);

    for (i, &v) in vals.iter().enumerate() {
        if v < 0.02 {
            continue;
        }
        let x = pad_x + i as f32 * step;
        let top_y = base_y - v * max_h;
        list.line(
            x,
            base_y,
            x,
            top_y,
            1.5,
            Palette::with_alpha(palette.ink, 0.45),
        );
        let tip_col = if v > 0.78 { palette.high } else { palette.low };
        list.circle(x, top_y, 2.0, tip_col);
    }
}

/// #11 — Stereo Multi-Band Pillars (7 L + 7 R frequency pillars mirrored bass-to-center + peak hairlines).
pub fn draw_11_stereo_multiband_pillars(
    list: &mut DrawList,
    frame: &AnalysisFrame,
    palette: &Palette,
    w: f32,
    h: f32,
) {
    let per_side = 7usize;
    let (lv_all, lp_all) = frame.sample_bins_l(per_side);
    let (rv_all, rp_all) = frame.sample_bins_r(per_side);

    let pad_x = (w * 0.020).max(8.0);
    let pad_y = (h * 0.028).max(10.0);
    let center_gap = (w * 0.05).max(16.0);
    let half_w = (w - pad_x * 2.0 - center_gap) * 0.5;
    let gap = (half_w * 0.04).clamp(3.0, 7.0);
    let bw = ((half_w - gap * (per_side as f32 - 1.0)) / per_side as f32).max(4.0);
    let max_h = h - pad_y * 2.0;
    let rad = (bw * 0.30).min(4.0);

    list.line(
        w * 0.5,
        pad_y + max_h * 0.25,
        w * 0.5,
        pad_y + max_h,
        1.0,
        Palette::with_alpha(palette.ink, 0.10),
    );

    let base_fade = Palette::with_alpha(palette.low, 0.16);
    let peak_col = Palette::with_alpha(palette.ink, 0.88);

    for i in 0..per_side {
        // Left channel: bass nearest center
        let lx = pad_x + (per_side - 1 - i) as f32 * (bw + gap);
        let lv = lv_all[i];
        let lp = lp_all[i];
        let lbh = lv * max_h;
        if lbh > 1.0 {
            list.rect_vgrad(
                [lx, pad_y + max_h - lbh, bw, lbh],
                rad,
                base_fade,
                palette.vu_color(lv),
            );
        }
        if lp > 0.04 {
            list.rect(lx, pad_y + max_h - lp * max_h, bw, 1.8, 0.8, peak_col);
        }

        // Right channel: bass nearest center
        let rx = pad_x + half_w + center_gap + i as f32 * (bw + gap);
        let rv = rv_all[i];
        let rp = rp_all[i];
        let rbh = rv * max_h;
        if rbh > 1.0 {
            list.rect_vgrad(
                [rx, pad_y + max_h - rbh, bw, rbh],
                rad,
                base_fade,
                palette.vu_color(rv),
            );
        }
        if rp > 0.04 {
            list.rect(rx, pad_y + max_h - rp * max_h, bw, 1.8, 0.8, peak_col);
        }
    }
}

/// #22 — Aurora Vertical Curtains (sparse swaying vertical light filaments).
pub fn draw_22_aurora_curtains(
    list: &mut DrawList,
    frame: &AnalysisFrame,
    palette: &Palette,
    w: f32,
    h: f32,
) {
    let strands = 26usize;
    let (vals, _) = frame.sample_bins(strands);
    let thick = (w / 85.0).max(2.2);

    for (i, &v) in vals.iter().enumerate() {
        if v < 0.04 {
            continue;
        }
        let u = i as f32 / (strands as f32 - 1.0);
        let x = w * (0.02 + u * 0.96) + (frame.time * 0.9 + i as f32 * 0.45).sin() * 6.0;
        let top_y = h * (0.48 - v * 0.45);
        let bot_y = h * (0.52 + v * 0.45);
        let base = if i.is_multiple_of(3) {
            palette.secondary
        } else {
            palette.low
        };
        list.aurora_strand(x, top_y, bot_y, thick, Palette::with_alpha(base, v * 0.78));
    }
}
