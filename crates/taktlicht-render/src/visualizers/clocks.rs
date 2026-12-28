//! Clock Visualizations (10): #30, #38, #44, #45, #46, #47, #49, #50, #51, #52.

use crate::ClockTime;
use crate::clock::{ClockAlign, ClockWeight, draw_beat_clock, glyph_5x7};
use crate::palette::Palette;
use crate::primitives::DrawList;
use crate::visualizers::scrolling::draw_parallax_lanes_in_rect;
use std::f32::consts::{FRAC_PI_2, TAU};
use taktlicht_dsp::{AnalysisFrame, SCROLL_LEN};

/// #30 — Ambient Clock + Audio Halo (beat-colon center clock + 48 radial halo ticks).
pub fn draw_30_ambient_clock_halo(
    list: &mut DrawList,
    frame: &AnalysisFrame,
    clock: ClockTime,
    palette: &Palette,
    w: f32,
    h: f32,
) {
    let cx = w * 0.5;
    let cy = h * 0.5;
    let sc = w.min(h);
    let r = sc * 0.365;
    let n = 48usize;
    let (vals, _) = frame.sample_bins(n);

    for (i, &v) in vals.iter().enumerate() {
        if v < 0.04 {
            continue;
        }
        let a = (i as f32 / n as f32) * TAU - FRAC_PI_2;
        let len = v * sc * 0.108;
        let col = if v > 0.72 { palette.mid } else { palette.low };
        list.line(
            cx + a.cos() * r,
            cy + a.sin() * r,
            cx + a.cos() * (r + len),
            cy + a.sin() * (r + len),
            2.2,
            Palette::with_alpha(col, 0.35 + v * 0.65),
        );
    }

    let font_h = sc * 0.19;
    draw_beat_clock(
        list,
        cx,
        cy,
        font_h,
        ClockWeight::Light,
        ClockAlign::Center,
        clock,
        frame.beat,
        palette,
    );
}

/// Geometry helper for `#38` so unit tests can mathematically verify zero corner bar overlap.
#[derive(Debug, Clone, Copy)]
pub struct PerimeterLayout {
    pub margin: f32,
    pub max_reach: f32,
    pub corner_clear: f32,
    pub count_x: usize,
    pub count_y: usize,
}

impl PerimeterLayout {
    pub fn compute(w: f32, h: f32) -> Self {
        let sc = w.min(h);
        let margin = (sc * 0.018).max(8.0);
        let max_reach = sc * 0.16;
        // Strict clearance: horizontal bars start at x >= corner_clear, vertical bars at y >= corner_clear.
        // Because corner_clear > margin + max_reach + peak_gap + peak_thick, horizontal and vertical rails can NEVER overlap.
        let corner_clear = margin + max_reach + 10.0;
        Self {
            margin,
            max_reach,
            corner_clear,
            count_x: 18,
            count_y: 8,
        }
    }
}

/// #38 — Perimeter Frame + Clock (non-overlapping perimeter rails, peak caps, center beat clock).
pub fn draw_38_perimeter_frame_clock(
    list: &mut DrawList,
    frame: &AnalysisFrame,
    clock: ClockTime,
    palette: &Palette,
    w: f32,
    h: f32,
) {
    let layout = PerimeterLayout::compute(w, h);
    let m = layout.margin;
    let max_reach = layout.max_reach;
    let cc = layout.corner_clear;
    let (vals, peaks) = frame.sample_bins(layout.count_x);

    let gx = 3.0_f32;
    let gy = 3.0_f32;
    let span_x = (w - cc * 2.0).max(12.0);
    let span_y = (h - cc * 2.0).max(12.0);
    let sx = (span_x - gx * (layout.count_x as f32 - 1.0)) / layout.count_x as f32;
    let sy = (span_y - gy * (layout.count_y as f32 - 1.0)) / layout.count_y as f32;

    for i in 0..layout.count_x {
        let x = cc + i as f32 * (sx + gx);
        let v = vals[i];
        let pk = peaks[i];
        let reach = v * max_reach;
        let r = (sx * 0.45).min(reach * 0.45).min(3.5);
        if reach > 1.2 {
            let col = Palette::with_alpha(palette.vu_color(v), 0.35 + v * 0.65);
            list.rect(x, m, sx, reach, r, col);
            list.rect(x, h - m - reach, sx, reach, r, col);
        }
        if pk > 0.05 {
            let pr = pk * max_reach;
            let pcol = Palette::with_alpha(palette.vu_color(pk), 0.92);
            list.rect(x, m + pr + 2.2, sx, 2.4, 1.2, pcol);
            list.rect(x, h - m - pr - 4.6, sx, 2.4, 1.2, pcol);
        }
    }

    for j in 0..layout.count_y {
        let bi = ((j * layout.count_x) / layout.count_y).min(layout.count_x - 1);
        let y = cc + j as f32 * (sy + gy);
        let v = vals[bi];
        let pk = peaks[bi];
        let reach = v * max_reach;
        let r = (sy * 0.45).min(reach * 0.45).min(3.5);
        if reach > 1.2 {
            let col = Palette::with_alpha(palette.vu_color(v), 0.30 + v * 0.62);
            list.rect(m, y, reach, sy, r, col);
            list.rect(w - m - reach, y, reach, sy, r, col);
        }
        if pk > 0.05 {
            let pr = pk * max_reach;
            let pcol = Palette::with_alpha(palette.vu_color(pk), 0.90);
            list.rect(m + pr + 2.2, y, 2.4, sy, 1.2, pcol);
            list.rect(w - m - pr - 4.6, y, 2.4, sy, 1.2, pcol);
        }
    }

    let font_h = (w * 0.14).min(h * 0.27);
    draw_beat_clock(
        list,
        w * 0.5,
        h * 0.5,
        font_h,
        ClockWeight::ExtraLight,
        ClockAlign::Center,
        clock,
        frame.beat,
        palette,
    );
}

/// #44 — Beat Clock + Hi-Res Smooth-Scrolling VU (64x14 micro-squircles + `#31b`-style floating peak caps).
pub fn draw_44_beat_clock_hires_vu(
    list: &mut DrawList,
    frame: &AnalysisFrame,
    clock: ClockTime,
    palette: &Palette,
    w: f32,
    h: f32,
) {
    let font_h = (w * 0.17).min(h * 0.29);
    draw_beat_clock(
        list,
        w * 0.5,
        h * 0.29,
        font_h,
        ClockWeight::Light,
        ClockAlign::Center,
        clock,
        frame.beat,
        palette,
    );

    let cols = 64usize;
    let segs = 14usize;
    let pad_x = (w * 0.018).max(8.0);
    let top_y = h * 0.56;
    let bot_y = h * 0.968;
    let uw = (w - pad_x * 2.0).max(10.0);
    let uh = (bot_y - top_y).max(10.0);
    let step = uw / cols as f32;
    let cg = (step * 0.16).clamp(1.2, 2.6);
    let cw = (step - cg).max(1.5);
    let sg = 1.2_f32;
    let sh = ((uh - sg * (segs as f32 - 1.0)) / segs as f32).max(1.4);
    let frac = frame.scroll_main_frac.clamp(0.0, 0.999);
    let start = SCROLL_LEN - cols - 1;
    let right_bound = pad_x + uw;

    for c in 0..=cols {
        let raw_x = pad_x + (c as f32 - frac) * step;
        let draw_x = raw_x.max(pad_x);
        let draw_r = (raw_x + cw).min(right_bound);
        let draw_w = draw_r - draw_x;
        if draw_w <= 0.6 {
            continue;
        }
        let pos_norm = ((raw_x - pad_x) / uw).clamp(0.0, 1.0);
        let edge_l = ((raw_x - pad_x + cw) / (step * 1.6)).clamp(0.0, 1.0);
        let edge_r = ((right_bound - raw_x) / (step * 0.9)).clamp(0.0, 1.0);
        let age = (0.18 + 0.82 * pos_norm) * edge_l * edge_r;

        let lit = (frame.scroll_mono[start + c].clamp(0.0, 1.0) * segs as f32).round() as usize;
        let pk_val = frame.scroll_peak[start + c].clamp(0.0, 1.0);

        for s in 0..lit {
            let y = top_y + (segs - 1 - s) as f32 * (sh + sg);
            list.rect(
                draw_x,
                y,
                draw_w,
                sh,
                1.0_f32.min(draw_w * 0.45),
                Palette::with_alpha(palette.vu_color(s as f32 / segs as f32), age),
            );
        }

        // Crisp continuous-height floating peak cap matching #31b
        if pk_val > 0.05 {
            let py = bot_y - pk_val * uh;
            list.rect(
                draw_x,
                py - 2.4,
                draw_w,
                2.8,
                1.4_f32.min(draw_w * 0.45),
                Palette::with_alpha(palette.vu_color(pk_val), age * 0.92),
            );
        }
    }
}

/// #45 — Squircle VU + Floating Minimal Clock (lower-half 24-band squircle spectrum + upper beat clock).
pub fn draw_45_squircle_vu_floating_clock(
    list: &mut DrawList,
    frame: &AnalysisFrame,
    clock: ClockTime,
    palette: &Palette,
    w: f32,
    h: f32,
) {
    let bands = 24usize;
    let segs = 14usize;
    let (vals, peaks) = frame.sample_bins(bands);
    let pad_x = (w * 0.018).max(8.0);
    let top_y = h * 0.40;
    let bot_y = h * 0.970;
    let uw = w - pad_x * 2.0;
    let uh = bot_y - top_y;
    let cg = 3.0_f32;
    let sg = 2.2_f32;
    let cw = ((uw - cg * (bands as f32 - 1.0)) / bands as f32).max(3.0);
    let sh = ((uh - sg * (segs as f32 - 1.0)) / segs as f32).max(2.0);

    for b in 0..bands {
        let x = pad_x + b as f32 * (cw + cg);
        let lit = (vals[b] * segs as f32).round() as usize;
        let p_idx = if peaks[b] > 0.04 {
            Some(
                ((peaks[b] * segs as f32).ceil() as usize)
                    .saturating_sub(1)
                    .min(segs - 1),
            )
        } else {
            None
        };
        for s in 0..segs {
            let is_lit = s < lit;
            let is_peak = !is_lit && p_idx == Some(s);
            if !is_lit && !is_peak {
                continue;
            }
            let y = top_y + (segs - 1 - s) as f32 * (sh + sg);
            let alpha = if is_peak { 0.88 } else { 0.85 };
            list.rect(
                x,
                y,
                cw,
                sh,
                2.2,
                Palette::with_alpha(palette.vu_color(s as f32 / segs as f32), alpha),
            );
        }
    }

    let font_h = (w * 0.16).min(h * 0.27);
    draw_beat_clock(
        list,
        w * 0.5,
        h * 0.21,
        font_h,
        ClockWeight::ExtraLight,
        ClockAlign::Center,
        clock,
        frame.beat,
        palette,
    );
}

/// #46 — Squircle-Matrix Spectrum Clock (retro 5x7 squircle numerals with calm dimmed ink,
/// smooth fractional per-column live spectrum fill, peak-hold highlights, and beat-only `:`).
pub fn draw_46_squircle_matrix_clock(
    list: &mut DrawList,
    frame: &AnalysisFrame,
    clock: ClockTime,
    palette: &Palette,
    w: f32,
    h: f32,
) {
    let text = format!("{:02}:{:02}", clock.hour, clock.minute);
    let glyphs: Vec<&[&str; 7]> = text.chars().map(glyph_5x7).collect();
    let total_cols: usize = glyphs.iter().map(|g| g[0].len()).sum::<usize>() + glyphs.len() - 1;
    let rows = 7usize;

    // 4 digits x 5 columns = 20 spectrum columns spanning bass (left of HH) -> treble (right of MM)
    let digit_cols: usize = text
        .chars()
        .enumerate()
        .filter(|&(_, ch)| ch != ':')
        .map(|(gi, _)| glyphs[gi][0].len())
        .sum();
    let (spec_vals, spec_peaks) = frame.sample_bins(digit_cols.max(1));

    let max_cell = ((w * 0.94) / total_cols as f32).min((h * 0.86) / rows as f32);
    let ox = (w - total_cols as f32 * max_cell) * 0.5;
    let oy = (h - rows as f32 * max_cell) * 0.5;
    let gap = (max_cell * 0.22).max(1.4);
    let cell = (max_cell - gap).max(1.5);
    let rad = (cell * 0.34).min(3.5);
    let beat_colon = Palette::with_alpha(palette.low, 0.22 + frame.beat.clamp(0.0, 1.0) * 0.78);
    let dim_ink = Palette::with_alpha(palette.ink, 0.30);

    let mut col_off = 0usize;
    let mut digit_col_off = 0usize;
    for (gi, ch) in text.chars().enumerate() {
        let g = glyphs[gi];
        let is_colon = ch == ':';
        for (r, row_str) in g.iter().enumerate() {
            let from_bot = rows - 1 - r;
            for (c, byte) in row_str.bytes().enumerate() {
                if byte != b'1' {
                    continue;
                }
                let x = ox + (col_off + c) as f32 * max_cell + gap * 0.5;
                let y = oy + r as f32 * max_cell + gap * 0.5;
                let col = if is_colon {
                    beat_colon
                } else {
                    let bi = (digit_col_off + c).min(spec_vals.len() - 1);
                    let v = spec_vals[bi].clamp(0.0, 1.0);
                    let pk = spec_peaks[bi].clamp(0.0, 1.0);
                    let level_f = v * rows as f32;
                    let full_rows = level_f.floor() as usize;
                    let frac = level_f - full_rows as f32;
                    let pk_row = if pk > 0.06 {
                        Some(
                            ((pk * rows as f32).ceil() as usize)
                                .saturating_sub(1)
                                .min(rows - 1),
                        )
                    } else {
                        None
                    };

                    if from_bot < full_rows {
                        let base = palette.vu_color(from_bot as f32 / rows as f32);
                        Palette::with_alpha(base, 0.96)
                    } else if from_bot == full_rows && frac > 0.04 {
                        let vu = palette.vu_color(from_bot as f32 / rows as f32);
                        [
                            dim_ink[0] + (vu[0] - dim_ink[0]) * frac,
                            dim_ink[1] + (vu[1] - dim_ink[1]) * frac,
                            dim_ink[2] + (vu[2] - dim_ink[2]) * frac,
                            0.30 + (0.96 - 0.30) * frac,
                        ]
                    } else if pk_row == Some(from_bot) {
                        Palette::with_alpha(palette.vu_color(pk), 0.85)
                    } else {
                        dim_ink
                    }
                };
                list.rect(x, y, cell, cell, rad, col);
            }
        }
        col_off += g[0].len() + 1;
        if !is_colon {
            digit_col_off += g[0].len();
        }
    }
}

/// #47 — Analog Braun Hands + Beat-Synced Second & Peaks (12 thicker frequency ticks + flat wider peak caps).
pub fn draw_47_analog_braun_beat_clock(
    list: &mut DrawList,
    frame: &AnalysisFrame,
    clock: ClockTime,
    palette: &Palette,
    w: f32,
    h: f32,
) {
    let cx = w * 0.5;
    let cy = h * 0.5;
    let sc = w.min(h);
    let r = sc * 0.32;
    let max_ext = sc * 0.145;
    let (vals, peaks) = frame.sample_bins(12);

    let cardinal_lw = (sc * 0.011).max(5.0);
    let regular_lw = (sc * 0.0075).max(3.6);
    let cap_thick = (sc * 0.0046).max(2.6);

    for i in 0..12 {
        let a = (i as f32 / 12.0) * TAU - FRAC_PI_2;
        let ca = a.cos();
        let sa = a.sin();
        let tx = -sa;
        let ty = ca;
        let v = vals[i];
        let pk = peaks[i];
        let base_out = r + 3.5;
        let tip_r = base_out + v * max_ext;

        let col = if v > 0.65 {
            palette.mid
        } else if v > 0.18 {
            palette.low
        } else {
            Palette::with_alpha(palette.ink, 0.48)
        };
        let lw = if i.is_multiple_of(3) {
            cardinal_lw
        } else {
            regular_lw
        };
        list.line(
            cx + ca * (r - 2.0),
            cy + sa * (r - 2.0),
            cx + ca * tip_r,
            cy + sa * tip_r,
            lw,
            col,
        );

        // Flat, wider tangential peak cap outside each radial hour tick
        if pk > 0.06 {
            let pr = base_out + pk * max_ext + cap_thick * 2.4;
            let px = cx + ca * pr;
            let py = cy + sa * pr;
            let cap_half_w = lw * 1.25;
            list.line(
                px - tx * cap_half_w,
                py - ty * cap_half_w,
                px + tx * cap_half_w,
                py + ty * cap_half_w,
                cap_thick,
                Palette::with_alpha(palette.vu_color(pk), 0.94),
            );
        }
    }

    let ha = ((((clock.hour % 12) as f32) + clock.minute as f32 / 60.0) / 12.0) * TAU - FRAC_PI_2;
    let ma = (clock.minute as f32 / 60.0) * TAU - FRAC_PI_2;
    let sa = (frame.beat_second_display / 60.0) * TAU - FRAC_PI_2;

    list.line(
        cx,
        cy,
        cx + ha.cos() * r * 0.52,
        cy + ha.sin() * r * 0.52,
        (sc * 0.011).max(5.0),
        palette.ink,
    );
    list.line(
        cx,
        cy,
        cx + ma.cos() * r * 0.78,
        cy + ma.sin() * r * 0.78,
        (sc * 0.0075).max(3.6),
        palette.ink,
    );
    list.line(
        cx,
        cy,
        cx + sa.cos() * r * 0.88,
        cy + sa.sin() * r * 0.88,
        (sc * 0.0046).max(2.6),
        palette.low,
    );
    list.circle(cx, cy, (sc * 0.009).max(4.6), palette.low);
}

/// #49 — Horizon Mirror Clock (beat-colon time atop hairline horizon with downward reflected spectrum).
pub fn draw_49_horizon_mirror_clock(
    list: &mut DrawList,
    frame: &AnalysisFrame,
    clock: ClockTime,
    palette: &Palette,
    w: f32,
    h: f32,
) {
    let cy = h * 0.54;
    let pad_x = (w * 0.018).max(8.0);
    let bands = 34usize;
    let (vals, _) = frame.sample_bins(bands);
    let gap = 3.0_f32;
    let bw = ((w - pad_x * 2.0 - gap * (bands as f32 - 1.0)) / bands as f32).max(2.0);

    list.line(
        pad_x,
        cy,
        w - pad_x,
        cy,
        1.0,
        Palette::with_alpha(palette.ink, 0.16),
    );

    for (i, &v) in vals.iter().enumerate() {
        if v < 0.03 {
            continue;
        }
        let bh = v * h * 0.42;
        let x = pad_x + i as f32 * (bw + gap);
        list.rect(
            x,
            cy + 2.5,
            bw,
            bh,
            bw * 0.45,
            Palette::with_alpha(palette.vu_color(v), 0.72),
        );
    }

    let font_h = (w * 0.16).min(h * 0.28);
    draw_beat_clock(
        list,
        w * 0.5,
        cy - font_h * 0.62,
        font_h,
        ClockWeight::ExtraLight,
        ClockAlign::Center,
        clock,
        frame.beat,
        palette,
    );
}

/// #50 — Stereo Pillars Flanking Clock (5 L + 5 R multi-band pillars framing calm center beat clock).
pub fn draw_50_stereo_pillars_clock(
    list: &mut DrawList,
    frame: &AnalysisFrame,
    clock: ClockTime,
    palette: &Palette,
    w: f32,
    h: f32,
) {
    let per_side = 5usize;
    let (lv_all, lp_all) = frame.sample_bins_l(per_side);
    let (rv_all, rp_all) = frame.sample_bins_r(per_side);

    let pad_x = (w * 0.018).max(8.0);
    let pad_y = (h * 0.028).max(10.0);
    let max_h = h - pad_y * 2.0;
    let side_w = w * 0.27;
    let gap = 3.5_f32;
    let bw = ((side_w - gap * (per_side as f32 - 1.0)) / per_side as f32).max(3.0);
    let base_fade = Palette::with_alpha(palette.low, 0.14);
    let peak_col = Palette::with_alpha(palette.ink, 0.85);

    for i in 0..per_side {
        let lx = pad_x + (per_side - 1 - i) as f32 * (bw + gap);
        let lbh = lv_all[i] * max_h;
        if lbh > 1.0 {
            list.rect_vgrad(
                [lx, pad_y + max_h - lbh, bw, lbh],
                3.0,
                base_fade,
                palette.vu_color(lv_all[i]),
            );
        }
        if lp_all[i] > 0.04 {
            list.rect(
                lx,
                pad_y + max_h - lp_all[i] * max_h,
                bw,
                1.6,
                0.8,
                peak_col,
            );
        }

        let rx = w - pad_x - side_w + i as f32 * (bw + gap);
        let rbh = rv_all[i] * max_h;
        if rbh > 1.0 {
            list.rect_vgrad(
                [rx, pad_y + max_h - rbh, bw, rbh],
                3.0,
                base_fade,
                palette.vu_color(rv_all[i]),
            );
        }
        if rp_all[i] > 0.04 {
            list.rect(
                rx,
                pad_y + max_h - rp_all[i] * max_h,
                bw,
                1.6,
                0.8,
                peak_col,
            );
        }
    }

    let font_h = (w * 0.145).min(h * 0.30);
    draw_beat_clock(
        list,
        w * 0.5,
        h * 0.5,
        font_h,
        ClockWeight::ExtraLight,
        ClockAlign::Center,
        clock,
        frame.beat,
        palette,
    );
}

/// #51 — Corner Clock + Parallax Scroll (top-right HH:MM beat-colon clock, NO seconds + smooth parallax 3-band scroll).
pub fn draw_51_corner_clock_parallax(
    list: &mut DrawList,
    frame: &AnalysisFrame,
    clock: ClockTime,
    palette: &Palette,
    w: f32,
    h: f32,
) {
    let pad_x = (w * 0.018).max(8.0);
    let font_h = (w * 0.135).min(h * 0.24);
    draw_beat_clock(
        list,
        w - pad_x,
        h * 0.18,
        font_h,
        ClockWeight::ExtraLight,
        ClockAlign::Right,
        clock,
        frame.beat,
        palette,
    );

    draw_parallax_lanes_in_rect(
        list,
        frame,
        palette,
        pad_x,
        h * 0.38,
        (w - pad_x * 2.0).max(10.0),
        h * 0.59,
        60,
    );
}

/// #52 — Aurora Curtain Clock (whisper-thin beat-colon clock over sparse vertical OLED aurora curtains).
pub fn draw_52_aurora_curtain_clock(
    list: &mut DrawList,
    frame: &AnalysisFrame,
    clock: ClockTime,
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
        list.aurora_strand(x, top_y, bot_y, thick, Palette::with_alpha(base, v * 0.68));
    }

    let font_h = (w * 0.17).min(h * 0.32);
    draw_beat_clock(
        list,
        w * 0.5,
        h * 0.5,
        font_h,
        ClockWeight::ExtraLight,
        ClockAlign::Center,
        clock,
        frame.beat,
        palette,
    );
}
