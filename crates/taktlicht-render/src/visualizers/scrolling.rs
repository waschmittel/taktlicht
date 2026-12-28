//! Scrolling Audio VU visualizers: #31b, #32, #33.

use crate::palette::Palette;
use crate::primitives::DrawList;
use taktlicht_dsp::{AnalysisFrame, N_BINS, SCROLL_LEN};

/// #31b — Scrolling Thick-Line VU Tape (smooth sub-pixel scrolling studio lines + floating peak caps).
pub fn draw_31b_scrolling_thick_vu(
    list: &mut DrawList,
    frame: &AnalysisFrame,
    palette: &Palette,
    w: f32,
    h: f32,
) {
    let cols = 32usize;
    let pad_x = (w * 0.018).max(8.0);
    let pad_y = (h * 0.028).max(10.0);
    let uw = (w - pad_x * 2.0).max(10.0);
    let uh = (h - pad_y * 2.0).max(10.0);
    let step = uw / cols as f32;
    let gap = (step * 0.22).clamp(3.0, 6.5);
    let lw = (step - gap).max(4.0);
    let rad = (lw * 0.42).min(3.5);
    let frac = frame.scroll_main_frac.clamp(0.0, 0.999);
    let start = SCROLL_LEN - cols - 1;
    let bot_y = pad_y + uh;
    let right_bound = pad_x + uw;

    for c in 0..=cols {
        let raw_x = pad_x + (c as f32 - frac) * step;
        let draw_x = raw_x.max(pad_x);
        let draw_r = (raw_x + lw).min(right_bound);
        let draw_w = draw_r - draw_x;
        if draw_w <= 0.8 {
            continue;
        }
        let pos_norm = ((raw_x - pad_x) / uw).clamp(0.0, 1.0);
        let edge_l = ((raw_x - pad_x + lw) / (step * 1.4)).clamp(0.0, 1.0);
        let edge_r = ((right_bound - raw_x) / (step * 0.9)).clamp(0.0, 1.0);
        let age = (0.20 + 0.80 * pos_norm) * edge_l * edge_r;

        let v = frame.scroll_mono[start + c].clamp(0.0, 1.0);
        let pk = frame.scroll_peak[start + c].clamp(0.0, 1.0);
        let local_rad = rad.min(draw_w * 0.48);

        // Crisp 3-tier studio coloring: low (0..0.66), mid (0.66..0.87), high (0.87..1.0)
        if v > 0.015 {
            let low_top = v.min(16.0 / 24.0);
            let lh = low_top * uh;
            if lh > 1.0 {
                list.rect(
                    draw_x,
                    bot_y - lh,
                    draw_w,
                    lh,
                    local_rad,
                    Palette::with_alpha(palette.low, age),
                );
            }
            if v > 16.0 / 24.0 {
                let mid_bot = (16.0 / 24.0) * uh;
                let mid_top = v.min(21.0 / 24.0) * uh;
                let mh = (mid_top - mid_bot).max(0.0);
                if mh > 0.8 {
                    list.rect(
                        draw_x,
                        bot_y - mid_top,
                        draw_w,
                        mh + 1.0,
                        local_rad,
                        Palette::with_alpha(palette.mid, age),
                    );
                }
            }
            if v > 21.0 / 24.0 {
                let hi_bot = (21.0 / 24.0) * uh;
                let hi_top = v * uh;
                let hh = (hi_top - hi_bot).max(0.0);
                if hh > 0.8 {
                    list.rect(
                        draw_x,
                        bot_y - hi_top,
                        draw_w,
                        hh + 1.0,
                        local_rad,
                        Palette::with_alpha(palette.high, age),
                    );
                }
            }
        }

        if pk > 0.05 {
            let py = bot_y - pk * uh;
            list.rect(
                draw_x,
                py - 2.5,
                draw_w,
                3.0,
                1.5,
                Palette::with_alpha(palette.vu_color(pk), age * 0.92),
            );
        }
    }
}

/// #32 — Stereo Scrolling Line Ribbon (smooth sub-pixel scrolling vertical lines: L up, R down).
pub fn draw_32_stereo_scrolling_lines(
    list: &mut DrawList,
    frame: &AnalysisFrame,
    palette: &Palette,
    w: f32,
    h: f32,
) {
    let cols = 64usize;
    let pad_x = (w * 0.018).max(8.0);
    let rect_w = (w - pad_x * 2.0).max(10.0);
    let cy = h * 0.5;
    let half_h = h * 0.465;
    let step = rect_w / cols as f32;
    let lw = (step * 0.52).clamp(1.8, 3.4);
    let frac = frame.scroll_main_frac.clamp(0.0, 0.999);
    let start = SCROLL_LEN - cols - 1;

    list.line(
        pad_x,
        cy,
        w - pad_x,
        cy,
        1.0,
        Palette::with_alpha(palette.ink, 0.14),
    );

    for c in 0..=cols {
        let x = pad_x + (c as f32 - frac) * step;
        if x < pad_x || x > pad_x + rect_w {
            continue;
        }
        let pos_norm = ((x - pad_x) / rect_w).clamp(0.0, 1.0);
        let edge_fade = ((x - pad_x) / (step * 2.0)).clamp(0.0, 1.0);
        let age = (0.16 + 0.84 * pos_norm) * edge_fade;
        let lv = frame.scroll_l[start + c];
        let rv = frame.scroll_r[start + c];

        if lv > 0.03 {
            list.line(
                x,
                cy - 2.0,
                x,
                cy - 2.0 - lv * half_h,
                lw,
                Palette::with_alpha(palette.vu_color(lv), age),
            );
        }
        if rv > 0.03 {
            list.line(
                x,
                cy + 2.0,
                x,
                cy + 2.0 + rv * half_h,
                lw,
                Palette::with_alpha(palette.vu_color(rv), age * 0.78),
            );
        }
    }
}

/// #33 — Parallax 3-Band Scrolling Lines (smooth sub-pixel scrolling + position-mapped spectrum height: Treble 4x, Mid 2x, Bass 1x).
pub fn draw_33_parallax_3band_lines(
    list: &mut DrawList,
    frame: &AnalysisFrame,
    palette: &Palette,
    w: f32,
    h: f32,
) {
    let pad_x = (w * 0.018).max(8.0);
    let pad_y = (h * 0.028).max(10.0);
    draw_parallax_lanes_in_rect(
        list,
        frame,
        palette,
        pad_x,
        pad_y,
        (w - pad_x * 2.0).max(10.0),
        (h - pad_y * 2.0).max(10.0),
        64,
    );
}

/// Shared smooth sub-pixel parallax 3-band scrolling lane helper for `#33` and `#51`.
/// Each lane sits centered on its crisp horizontal axis and adds the live interpolated spectrum
/// at each bar's horizontal scroll position to its vertical height.
#[allow(clippy::too_many_arguments)]
pub fn draw_parallax_lanes_in_rect(
    list: &mut DrawList,
    frame: &AnalysisFrame,
    palette: &Palette,
    x0: f32,
    y0: f32,
    rect_w: f32,
    rect_h: f32,
    cols: usize,
) {
    let cols = cols.clamp(16, SCROLL_LEN - 1);
    let step = rect_w / cols as f32;
    let lane_h = rect_h / 3.0;
    let lw = (step * 0.50).clamp(1.6, 3.0);
    let start = SCROLL_LEN - cols - 1;

    // (samples, frac, color, spectrum bin slice [lo..hi) mapped along horizontal scroll position)
    let lanes = [
        (
            &frame.scroll_treble,
            frame.scroll_treble_frac,
            palette.mid,
            42usize,
            N_BINS,
        ),
        (
            &frame.scroll_mid,
            frame.scroll_mid_frac,
            palette.ink,
            16usize,
            42usize,
        ),
        (
            &frame.scroll_bass,
            frame.scroll_bass_frac,
            palette.low,
            0usize,
            16usize,
        ),
    ];

    for (l, (arr, raw_frac, col, bin_lo, bin_hi)) in lanes.iter().enumerate() {
        let cy = y0 + lane_h * (l as f32 + 0.5);
        let frac = raw_frac.clamp(0.0, 0.999);

        for c in 0..=cols {
            let v = arr[start + c];
            if v < 0.04 {
                continue;
            }
            let x = x0 + (c as f32 - frac) * step;
            if x < x0 || x > x0 + rect_w {
                continue;
            }
            let pos_norm = ((x - x0) / rect_w).clamp(0.0, 1.0);
            let edge_fade = ((x - x0) / (step * 2.0)).clamp(0.0, 1.0);
            let age = (0.18 + 0.82 * pos_norm) * edge_fade;

            // Smoothly interpolate live spectrum at this bar's horizontal scroll position
            let spec = sample_spectrum_interp(&frame.bins, *bin_lo, *bin_hi, pos_norm);
            let height_norm = (v * 0.66 + spec * (0.34 + v * 0.24)).clamp(0.0, 1.0);
            let hh = height_norm * lane_h * 0.46;
            list.line(
                x,
                cy - hh,
                x,
                cy + hh,
                lw,
                Palette::with_alpha(*col, age * (0.35 + height_norm * 0.65)),
            );
        }
    }
}

/// Linearly interpolates `bins[lo..hi)` at normalized horizontal position `u` in `[0.0, 1.0]`.
fn sample_spectrum_interp(bins: &[f32; N_BINS], lo: usize, hi: usize, u: f32) -> f32 {
    let lo = lo.min(N_BINS - 1);
    let hi = hi.max(lo + 1).min(N_BINS);
    let span = (hi - lo - 1) as f32;
    let f = u.clamp(0.0, 1.0) * span;
    let i0 = lo + (f.floor() as usize);
    let i1 = (i0 + 1).min(hi - 1);
    let t = f - f.floor();
    bins[i0] * (1.0 - t) + bins[i1] * t
}
