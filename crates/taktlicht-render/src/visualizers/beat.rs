//! Beat & Motion visualizers: #08, #36, #37, #39, #42.

use crate::palette::Palette;
use crate::primitives::DrawList;
use std::f32::consts::{FRAC_PI_2, TAU};
use taktlicht_dsp::{AnalysisFrame, N_BINS};

/// #08 — Thick Breathing Concentric Rings (7 sculptural rings swelling in thickness & luminance).
pub fn draw_08_thick_concentric_rings(
    list: &mut DrawList,
    frame: &AnalysisFrame,
    palette: &Palette,
    w: f32,
    h: f32,
) {
    let rings = 7usize;
    let (vals, _) = frame.sample_bins(rings);
    let cx = w * 0.5;
    let cy = h * 0.5;
    let max_r = w.min(h) * 0.465;
    let step = max_r / rings as f32;

    for (i, &v) in vals.iter().enumerate() {
        if v < 0.03 {
            continue;
        }
        let e = v.powf(1.35);
        let beat_lift = if i < 3 {
            frame.beat * 0.045
        } else {
            frame.beat * 0.018
        };
        let r = step * (i as f32 + 0.65) * (0.86 + e * 0.22 + beat_lift);
        let base = match i {
            0 | 1 => palette.low,
            2 | 3 => palette.secondary,
            4 | 5 => palette.mid,
            _ => {
                if e > 0.62 {
                    palette.high
                } else {
                    palette.mid
                }
            }
        };
        let thick = (step * (0.20 + e * 0.56)).max(2.5);
        list.ring(
            cx,
            cy,
            r.max(1.0),
            thick,
            Palette::with_alpha(base, 0.14 + e * 0.86),
        );
    }
}

/// #36 — Beat-Shockwave Squircle Grid (expanding concentric rings across 24x14 pitch-black matrix).
pub fn draw_36_beat_shockwave_grid(
    list: &mut DrawList,
    frame: &AnalysisFrame,
    palette: &Palette,
    w: f32,
    h: f32,
) {
    if frame.shockwaves.is_empty() {
        return;
    }
    let cols = 24usize;
    let rows = 14usize;
    let pad_x = (w * 0.018).max(8.0);
    let pad_y = (h * 0.026).max(10.0);
    let cw = (w - pad_x * 2.0) / cols as f32;
    let ch = (h - pad_y * 2.0) / rows as f32;
    let gap = 2.4_f32;
    let cell_w = (cw - gap).max(2.0);
    let cell_h = (ch - gap).max(2.0);
    let cx = (cols as f32 - 1.0) * 0.5;
    let cy = (rows as f32 - 1.0) * 0.5;
    let max_d = cx.hypot(cy).max(1.0);

    for r in 0..rows {
        for c in 0..cols {
            let d = (c as f32 - cx).hypot(r as f32 - cy) / max_d;
            let mut best = 0.0_f32;
            let mut col = palette.low;
            for sw in &frame.shockwaves {
                let delta = (d - sw.r) / 0.085;
                let ring = (-(delta * delta)).exp() * sw.strength;
                if ring > best {
                    best = ring;
                    col = if sw.is_accent {
                        palette.mid
                    } else {
                        palette.low
                    };
                }
            }
            if best < 0.09 {
                continue;
            }
            let x = pad_x + c as f32 * cw + gap * 0.5;
            let y = pad_y + r as f32 * ch + gap * 0.5;
            list.rect(
                x,
                y,
                cell_w,
                cell_h,
                2.5,
                Palette::with_alpha(col, best.min(1.0)),
            );
        }
    }
}

/// #37 — Beat Horizon Pulse (sculpted single-bar-per-column diamond/lens beam expanding
/// horizontally on beats and swelling vertically at the center with subtle spectrum ripples).
pub fn draw_37_beat_horizon_pulse(
    list: &mut DrawList,
    frame: &AnalysisFrame,
    palette: &Palette,
    w: f32,
    h: f32,
) {
    let segs = 32usize;
    let half = segs / 2;
    let cy = h * 0.5;
    let pad_x = (w * 0.018).max(8.0);
    let uw = (w - pad_x * 2.0).max(12.0);
    let gap = (uw * 0.008).clamp(2.5, 5.5);
    let sw = ((uw - gap * (segs as f32 - 1.0)) / segs as f32).max(3.0);

    let (vals, _) = frame.sample_bins(half);
    let active_half =
        ((frame.beat_env * 0.88 + frame.rms * 0.42).clamp(0.0, 1.0) * half as f32).round() as usize;

    // Center vertical peak reaches ~36% of viewport height on strong beats, collapsing to a sleek
    // horizon sliver between beats, and tapering steeply toward the wings along a bell curve.
    let center_max_h = h * (0.04 + frame.beat * 0.28 + frame.beat_env * 0.06);
    let wing_min_h = 4.0_f32;

    for (i, &val) in vals.iter().enumerate().take(active_half) {
        let norm = i as f32 / (half as f32 - 1.0).max(1.0);
        // Steep bell/diamond taper: tall at center, razor-slim at outer wings (never boxy!)
        let bell = (1.0 - norm).powf(2.4);
        let spec_ripple = 1.0 + val.powf(1.25) * 0.24;
        let h_local = (wing_min_h + center_max_h * bell * spec_ripple).min(h * 0.42);
        let rad = (sw * 0.42).min(h_local * 0.48).min(6.0);

        let energy = (norm * 0.55 + (1.0 - bell) * 0.15 + frame.beat * 0.35).clamp(0.0, 1.0);
        let alpha = (0.45 + 0.55 * (1.0 - norm * 0.45)).clamp(0.4, 1.0);
        let col = Palette::with_alpha(palette.vu_color(energy), alpha);

        let rx = w * 0.5 + gap * 0.5 + i as f32 * (sw + gap);
        let lx = w * 0.5 - gap * 0.5 - (i as f32 + 1.0) * sw - i as f32 * gap;
        list.rect(rx, cy - h_local * 0.5, sw, h_local, rad, col);
        list.rect(lx, cy - h_local * 0.5, sw, h_local, rad, col);
    }
}

/// #39 — Dynamic Spectral Beat Woofers (bold `#08`-inspired layered concentric stereo speaker rings
/// with a lively live-spectrum-deformed outer rim).
pub fn draw_39_spectral_beat_woofers(
    list: &mut DrawList,
    frame: &AnalysisFrame,
    palette: &Palette,
    w: f32,
    h: f32,
) {
    let sides = [
        (w * 0.27, h * 0.5, frame.woofer_pos_l, &frame.bins_l),
        (w * 0.73, h * 0.5, frame.woofer_pos_r, &frame.bins_r),
    ];
    let base_r = (w * 0.175).min(h * 0.34);
    let pts = 72usize;

    for (cx, cy, pos, src) in sides {
        let p = pos.clamp(0.0, 1.35);
        // Channel mid/treble averages for layered `#08`-style inner ring breathing
        let mid_e = (src[16..42].iter().sum::<f32>() / 26.0).powf(1.3);
        let hi_e = (src[42..N_BINS].iter().sum::<f32>() / (N_BINS - 42) as f32).powf(1.3);

        let dyn_r = base_r * (0.68 + p * 0.30 + frame.beat * 0.08);
        let deform = base_r * (0.34 + frame.beat * 0.16);

        // 1) Outer sculptural spectrum-deformed surround ring (bold & punchy)
        let rim_col = if p > 0.85 || frame.beat > 0.75 {
            palette.mid
        } else {
            palette.low
        };
        let rim_thick = (base_r * (0.045 + p * 0.075 + frame.beat * 0.035)).max(3.6);

        let point_at = |i: usize| -> (f32, f32) {
            let u = (i % pts) as f32 / pts as f32;
            let a = u * TAU - FRAC_PI_2;
            let sym = if u <= 0.5 { u * 2.0 } else { (1.0 - u) * 2.0 };
            let bi = ((sym * N_BINS as f32).floor() as usize).min(N_BINS - 1);
            let r = dyn_r + src[bi].powf(1.25) * deform;
            (cx + a.cos() * r, cy + a.sin() * r)
        };

        let mut prev = point_at(0);
        for i in 1..=pts {
            let cur = point_at(i);
            list.line(prev.0, prev.1, cur.0, cur.1, rim_thick, rim_col);
            prev = cur;
        }

        // 2) `#08`-inspired bold outer-mid breathing ring (mid -> high on peaks)
        if hi_e > 0.04 || p > 0.12 {
            let r_hi = dyn_r * (0.76 + hi_e * 0.09);
            let t_hi = (base_r * (0.045 + hi_e * 0.10)).max(2.5);
            let hi_col = if hi_e > 0.65 || frame.beat > 0.80 {
                palette.high
            } else {
                palette.mid
            };
            list.ring(
                cx,
                cy,
                r_hi.max(2.0),
                t_hi,
                Palette::with_alpha(hi_col, (0.16 + hi_e * 0.80).min(1.0)),
            );
        }

        // 3) `#08`-inspired thick mid suspension ring (chromatic palette.secondary swelling with mids)
        let r_mid = dyn_r * (0.54 + mid_e * 0.12);
        let t_mid = (base_r * (0.055 + mid_e * 0.12 + frame.beat * 0.03)).max(3.0);
        list.ring(
            cx,
            cy,
            r_mid.max(2.0),
            t_mid,
            Palette::with_alpha(palette.secondary, (0.22 + mid_e * 0.78).min(1.0)),
        );

        // 4) Thick inner bass-cone ring surging with woofer spring
        let r_in = dyn_r * (0.31 + p * 0.10);
        let t_in = (base_r * (0.060 + p * 0.11)).max(3.0);
        list.ring(
            cx,
            cy,
            r_in.max(2.0),
            t_in,
            Palette::with_alpha(palette.low, (0.24 + p * 0.76).min(1.0)),
        );

        // 5) Punchy center dust-cap dot on active bass/beat
        if p > 0.10 || frame.beat > 0.12 {
            list.circle(
                cx,
                cy,
                (base_r * (0.05 + p * 0.075 + frame.beat * 0.03)).max(3.5),
                Palette::with_alpha(
                    if frame.beat > 0.55 {
                        palette.high
                    } else {
                        palette.mid
                    },
                    (0.38 + p * 0.62).min(1.0),
                ),
            );
        }
    }
}

/// #42 — Bass-Core Ring + Polar Tick Crown (thick dynamic bass core + 48 radial pill ticks + outer peak dots).
pub fn draw_42_bass_core_polar_crown(
    list: &mut DrawList,
    frame: &AnalysisFrame,
    palette: &Palette,
    w: f32,
    h: f32,
) {
    let cx = w * 0.5;
    let cy = h * 0.5;
    let sc = w.min(h);

    let core_r = sc * (0.155 + frame.woofer_pos_l * 0.055);
    let core_thick = (sc * (0.034 + frame.bass * 0.034)).max(4.0);
    list.ring(cx, cy, core_r, core_thick, palette.low);

    let n = 48usize;
    let (vals, peaks) = frame.sample_bins(n);
    let inner_r = sc * 0.27;
    let max_len = sc * 0.20;
    let peak_col = Palette::with_alpha(palette.ink, 0.82);

    for i in 0..n {
        let a = (i as f32 / n as f32) * TAU - FRAC_PI_2;
        let ca = a.cos();
        let sa = a.sin();
        let v = vals[i];
        let len = v * max_len;
        if len > 1.0 {
            list.line(
                cx + ca * inner_r,
                cy + sa * inner_r,
                cx + ca * (inner_r + len),
                cy + sa * (inner_r + len),
                2.4,
                palette.vu_color(v),
            );
        }
        if peaks[i] > 0.06 {
            let pr = inner_r + peaks[i] * max_len + 4.5;
            list.circle(cx + ca * pr, cy + sa * pr, 1.5, peak_col);
        }
    }
}
