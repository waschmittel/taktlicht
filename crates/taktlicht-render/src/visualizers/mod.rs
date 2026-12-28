//! Registry and dispatch for all 25 Taktlicht visualizers.

pub mod beat;
pub mod clocks;
pub mod scrolling;
pub mod spectrum;

use crate::palette::Palette;
use crate::primitives::DrawList;
use crate::{ClockTime, VisualizerId};
use taktlicht_dsp::AnalysisFrame;

/// Viewport, clock, palette, and layout parameters passed to `render_visualizer`.
#[derive(Debug, Clone, Copy)]
pub struct RenderContext {
    pub width: f32,
    pub height: f32,
    pub clock: ClockTime,
    pub palette: Palette,
    pub vu_bands: usize,
}

/// Populates `list` with crisp SDF primitives for the requested `VisualizerId`.
pub fn render_visualizer(
    id: VisualizerId,
    list: &mut DrawList,
    frame: &AnalysisFrame,
    ctx: &RenderContext,
) {
    let width = ctx.width;
    let height = ctx.height;
    let clock = ctx.clock;
    let palette = &ctx.palette;
    let vu_bands = ctx.vu_bands;
    list.clear();
    if width < 4.0 || height < 4.0 {
        return;
    }

    match id {
        VisualizerId::V00VerticalSquircleVu => {
            spectrum::draw_00_vertical_squircle_vu(list, frame, palette, width, height, vu_bands)
        }
        VisualizerId::V01FloatingPeakDots => {
            spectrum::draw_01_floating_peak_dots(list, frame, palette, width, height)
        }
        VisualizerId::V02StereoMirrorSpectrum => {
            spectrum::draw_02_stereo_mirror_spectrum(list, frame, palette, width, height)
        }
        VisualizerId::V04SquircleMatrixScope => {
            spectrum::draw_04_squircle_matrix_scope(list, frame, palette, width, height)
        }
        VisualizerId::V07HairlineNeedleForest => {
            spectrum::draw_07_hairline_needle_forest(list, frame, palette, width, height)
        }
        VisualizerId::V08ThickConcentricRings => {
            beat::draw_08_thick_concentric_rings(list, frame, palette, width, height)
        }
        VisualizerId::V11StereoMultibandPillars => {
            spectrum::draw_11_stereo_multiband_pillars(list, frame, palette, width, height)
        }
        VisualizerId::V22AuroraCurtains => {
            spectrum::draw_22_aurora_curtains(list, frame, palette, width, height)
        }
        VisualizerId::V30AmbientClockHalo => {
            clocks::draw_30_ambient_clock_halo(list, frame, clock, palette, width, height)
        }
        VisualizerId::V31bScrollingThickVu => {
            scrolling::draw_31b_scrolling_thick_vu(list, frame, palette, width, height)
        }
        VisualizerId::V32StereoScrollingLines => {
            scrolling::draw_32_stereo_scrolling_lines(list, frame, palette, width, height)
        }
        VisualizerId::V33Parallax3BandLines => {
            scrolling::draw_33_parallax_3band_lines(list, frame, palette, width, height)
        }
        VisualizerId::V36BeatShockwaveGrid => {
            beat::draw_36_beat_shockwave_grid(list, frame, palette, width, height)
        }
        VisualizerId::V37BeatHorizonPulse => {
            beat::draw_37_beat_horizon_pulse(list, frame, palette, width, height)
        }
        VisualizerId::V38PerimeterFrameClock => {
            clocks::draw_38_perimeter_frame_clock(list, frame, clock, palette, width, height)
        }
        VisualizerId::V39SpectralBeatWoofers => {
            beat::draw_39_spectral_beat_woofers(list, frame, palette, width, height)
        }
        VisualizerId::V42BassCorePolarCrown => {
            beat::draw_42_bass_core_polar_crown(list, frame, palette, width, height)
        }
        VisualizerId::V44BeatClockHiresVu => {
            clocks::draw_44_beat_clock_hires_vu(list, frame, clock, palette, width, height)
        }
        VisualizerId::V45SquircleVuFloatingClock => {
            clocks::draw_45_squircle_vu_floating_clock(list, frame, clock, palette, width, height)
        }
        VisualizerId::V46SquircleMatrixClock => {
            clocks::draw_46_squircle_matrix_clock(list, frame, clock, palette, width, height)
        }
        VisualizerId::V47AnalogBraunBeatClock => {
            clocks::draw_47_analog_braun_beat_clock(list, frame, clock, palette, width, height)
        }
        VisualizerId::V49HorizonMirrorClock => {
            clocks::draw_49_horizon_mirror_clock(list, frame, clock, palette, width, height)
        }
        VisualizerId::V50StereoPillarsClock => {
            clocks::draw_50_stereo_pillars_clock(list, frame, clock, palette, width, height)
        }
        VisualizerId::V51CornerClockParallax => {
            clocks::draw_51_corner_clock_parallax(list, frame, clock, palette, width, height)
        }
        VisualizerId::V52AuroraCurtainClock => {
            clocks::draw_52_aurora_curtain_clock(list, frame, clock, palette, width, height)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PaletteId;
    use taktlicht_dsp::{Analyzer, GrooveKind};

    #[test]
    fn all_25_visualizers_emit_valid_finite_primitives_on_active_audio() {
        let mut analyzer = Analyzer::new(48_000, 1_700_000_000.0);
        let mut frame = AnalysisFrame::silent();
        for i in 0..90 {
            frame = analyzer.step_demo(
                1.0 / 60.0,
                1_700_000_000.0 + (i as f64 / 60.0),
                GrooveKind::House,
            );
        }
        let ctx = RenderContext {
            width: 1280.0,
            height: 800.0,
            clock: ClockTime {
                hour: 21,
                minute: 45,
            },
            palette: PaletteId::StudioGreen.palette(),
            vu_bands: 24,
        };
        let mut list = DrawList::with_capacity(1024);

        for id in VisualizerId::ALL {
            render_visualizer(id, &mut list, &frame, &ctx);
            assert!(
                !list.is_empty(),
                "visualizer {:?} emitted zero primitives on active audio",
                id
            );
            for p in list.instances() {
                assert!(
                    p.p0[0].is_finite() && p.p0[1].is_finite(),
                    "{:?} non-finite p0",
                    id
                );
                assert!(
                    p.p1[0].is_finite() && p.p1[1].is_finite(),
                    "{:?} non-finite p1",
                    id
                );
                assert!(
                    p.color0.iter().all(|c| c.is_finite()),
                    "{:?} non-finite color",
                    id
                );
            }
        }
    }

    #[test]
    fn oled_silence_discipline_keeps_non_clock_visualizers_black() {
        let silent = AnalysisFrame::silent();
        let ctx = RenderContext {
            width: 1280.0,
            height: 800.0,
            clock: ClockTime {
                hour: 12,
                minute: 0,
            },
            palette: PaletteId::Monochrome.palette(),
            vu_bands: 24,
        };
        let mut list = DrawList::with_capacity(256);

        // Non-clock VU/spectrum visualizers should emit 0 (or at most 1 whisper horizon/ring) when completely silent
        for id in [
            VisualizerId::V00VerticalSquircleVu,
            VisualizerId::V01FloatingPeakDots,
            VisualizerId::V04SquircleMatrixScope,
            VisualizerId::V07HairlineNeedleForest,
            VisualizerId::V08ThickConcentricRings,
            VisualizerId::V22AuroraCurtains,
            VisualizerId::V31bScrollingThickVu,
            VisualizerId::V33Parallax3BandLines,
            VisualizerId::V36BeatShockwaveGrid,
            VisualizerId::V37BeatHorizonPulse,
        ] {
            render_visualizer(id, &mut list, &silent, &ctx);
            assert!(
                list.is_empty(),
                "visualizer {:?} should emit 0 primitives in pure silence, got {}",
                id,
                list.len()
            );
        }
    }

    #[test]
    fn visualizer_02_is_exact_vertical_mirror() {
        let mut analyzer = Analyzer::new(48_000, 1_700_000_000.0);
        let frame = analyzer.step_demo(0.05, 1_700_000_000.0, GrooveKind::House);
        let ctx = RenderContext {
            width: 1280.0,
            height: 800.0,
            clock: ClockTime {
                hour: 12,
                minute: 0,
            },
            palette: PaletteId::StudioGreen.palette(),
            vu_bands: 24,
        };
        let mut list = DrawList::with_capacity(128);
        render_visualizer(
            VisualizerId::V02StereoMirrorSpectrum,
            &mut list,
            &frame,
            &ctx,
        );

        // First primitive is the horizon line; remaining primitives must come in exact mirrored pairs
        let bars = &list.instances()[1..];
        assert!(!bars.is_empty() && bars.len().is_multiple_of(2));
        let cy = ctx.height * 0.5;
        for &[top, bot] in bars.as_chunks::<2>().0 {
            assert!(
                (top.p0[0] - bot.p0[0]).abs() < 1e-4,
                "x positions must match"
            );
            assert!(
                (top.p1[1] - bot.p1[1]).abs() < 1e-4,
                "heights must match 1:1"
            );
            assert!(
                ((cy - top.p0[1]) - (bot.p0[1] - cy)).abs() < 1e-4,
                "centers must be equidistant from horizon"
            );
            assert_eq!(
                top.color0[0..3],
                bot.color1[0..3],
                "reflection RGB hue must match primary bar"
            );
            assert!(
                bot.color1[3] < top.color0[3] && bot.color0[3] < bot.color1[3],
                "reflection must sit dimmer at horizon and fade gently toward bottom tip"
            );
        }
    }

    #[test]
    fn visualizer_38_perimeter_bars_never_overlap_at_corners_and_has_no_corner_arcs() {
        for (w, h) in [
            (1280.0_f32, 800.0_f32),
            (1920.0, 1080.0),
            (800.0, 600.0),
            (320.0, 200.0),
        ] {
            let layout = clocks::PerimeterLayout::compute(w, h);
            let max_inward_extent = layout.margin + layout.max_reach + 2.2 + 2.4;
            assert!(
                layout.corner_clear > max_inward_extent,
                "at {w}x{h}, corner_clear ({}) must exceed max bar + peak extent ({})",
                layout.corner_clear,
                max_inward_extent
            );
        }

        let mut analyzer = Analyzer::new(48_000, 1_700_000_000.0);
        let frame = analyzer.step_demo(0.05, 1_700_000_000.0, GrooveKind::House);
        let ctx = RenderContext {
            width: 1280.0,
            height: 800.0,
            clock: ClockTime {
                hour: 12,
                minute: 34,
            },
            palette: PaletteId::StudioGreen.palette(),
            vu_bands: 24,
        };
        let mut list = DrawList::with_capacity(256);
        render_visualizer(
            VisualizerId::V38PerimeterFrameClock,
            &mut list,
            &frame,
            &ctx,
        );
        assert!(
            list.instances()
                .iter()
                .all(|p| p.params[0] != crate::primitives::KIND_RING),
            "#38 must not draw rounded corner arcs"
        );
    }

    #[test]
    fn all_centered_digital_clocks_are_visually_centered_horizontally() {
        let mut analyzer = Analyzer::new(48_000, 1_700_000_000.0);
        let frame = analyzer.step_demo(0.05, 1_700_000_000.0, GrooveKind::House);
        let w = 1280.0_f32;
        let h = 800.0_f32;

        let centered_clocks = [
            VisualizerId::V30AmbientClockHalo,
            VisualizerId::V38PerimeterFrameClock,
            VisualizerId::V44BeatClockHiresVu,
            VisualizerId::V45SquircleVuFloatingClock,
            VisualizerId::V49HorizonMirrorClock,
            VisualizerId::V50StereoPillarsClock,
            VisualizerId::V52AuroraCurtainClock,
        ];

        for vis in centered_clocks {
            for (hour, minute) in [(11, 48), (23, 11), (1, 59), (14, 0)] {
                let ctx = RenderContext {
                    width: w,
                    height: h,
                    clock: ClockTime { hour, minute },
                    palette: PaletteId::StudioGreen.palette(),
                    vu_bands: 24,
                };
                let mut list = DrawList::with_capacity(256);
                render_visualizer(vis, &mut list, &frame, &ctx);

                let glyphs: Vec<_> = list
                    .instances()
                    .iter()
                    .filter(|p| p.params[0] == crate::primitives::KIND_GLYPH)
                    .collect();
                assert_eq!(glyphs.len(), 5);
                let min_x = glyphs
                    .iter()
                    .map(|g| g.p0[0] - g.p1[0])
                    .fold(f32::INFINITY, f32::min);
                let max_x = glyphs
                    .iter()
                    .map(|g| g.p0[0] + g.p1[0])
                    .fold(f32::NEG_INFINITY, f32::max);
                let mid_x = 0.5 * (min_x + max_x);
                assert!(
                    (mid_x - w * 0.5).abs() < 0.5,
                    "#{} for {hour:02}:{minute:02}, clock visual center ({mid_x:.2}) must equal viewport center ({:.2})",
                    vis.code(),
                    w * 0.5
                );
            }
        }
    }

    #[test]
    fn smooth_scroll_visualizers_shift_subpixel_between_steps() {
        let mut frame_a = AnalysisFrame::silent();
        frame_a.scroll_mono.fill(0.5);
        frame_a.scroll_peak.fill(0.7);
        frame_a.scroll_l.fill(0.5);
        frame_a.scroll_r.fill(0.5);
        frame_a.scroll_bass.fill(0.5);
        frame_a.scroll_mid.fill(0.5);
        frame_a.scroll_treble.fill(0.5);
        frame_a.scroll_main_frac = 0.10;
        frame_a.scroll_bass_frac = 0.10;
        frame_a.scroll_mid_frac = 0.10;
        frame_a.scroll_treble_frac = 0.10;

        let mut frame_b = frame_a.clone();
        frame_b.scroll_main_frac = 0.60;
        frame_b.scroll_bass_frac = 0.60;
        frame_b.scroll_mid_frac = 0.60;
        frame_b.scroll_treble_frac = 0.60;

        let ctx = RenderContext {
            width: 1280.0,
            height: 800.0,
            clock: ClockTime {
                hour: 12,
                minute: 0,
            },
            palette: PaletteId::StudioGreen.palette(),
            vu_bands: 24,
        };

        for vis in [
            VisualizerId::V31bScrollingThickVu,
            VisualizerId::V32StereoScrollingLines,
            VisualizerId::V33Parallax3BandLines,
            VisualizerId::V44BeatClockHiresVu,
            VisualizerId::V51CornerClockParallax,
        ] {
            let mut list_a = DrawList::with_capacity(512);
            let mut list_b = DrawList::with_capacity(512);
            render_visualizer(vis, &mut list_a, &frame_a, &ctx);
            render_visualizer(vis, &mut list_b, &frame_b, &ctx);

            let bar_xs = |list: &DrawList| -> Vec<f32> {
                list.instances()
                    .iter()
                    .filter(|p| {
                        let k = p.params[0];
                        k == crate::primitives::KIND_RECT
                            || (k == crate::primitives::KIND_CAPSULE
                                && (p.p0[0] - p.p1[0]).abs() < 1e-3)
                    })
                    .map(|p| p.p0[0])
                    .collect()
            };
            let xs_a = bar_xs(&list_a);
            let xs_b = bar_xs(&list_b);
            let xa = xs_a
                .iter()
                .copied()
                .find(|&x| (450.0..=750.0).contains(&x))
                .unwrap();
            let shifted_left = xs_b.iter().any(|&xb| xb < xa - 1.0 && xb > xa - 25.0);
            assert!(
                shifted_left,
                "visualizer #{} must glide smoothly left on fractional scroll advance (xa={xa:.2})",
                vis.code()
            );
        }
    }

    #[test]
    fn visualizer_37_diamond_beam_tapers_steeply_from_center_to_wings() {
        let mut frame = AnalysisFrame::silent();
        frame.beat = 0.9;
        frame.beat_env = 0.95;
        frame.rms = 0.7;
        frame.bins.fill(0.5);

        let ctx = RenderContext {
            width: 1280.0,
            height: 800.0,
            clock: ClockTime {
                hour: 12,
                minute: 0,
            },
            palette: PaletteId::StudioGreen.palette(),
            vu_bands: 24,
        };
        let mut list = DrawList::with_capacity(128);
        render_visualizer(VisualizerId::V37BeatHorizonPulse, &mut list, &frame, &ctx);
        // Right-side center bar (index 0) must be much taller than outer wing bar (second-to-last)
        let center_h = list.instances()[0].p1[1] * 2.0;
        let wing_h = list.instances()[list.len() - 2].p1[1] * 2.0;
        assert!(
            center_h > wing_h * 4.0 && center_h < ctx.height * 0.45,
            "expected sculpted diamond silhouette (center_h={center_h:.1}, wing_h={wing_h:.1})"
        );
    }

    #[test]
    fn visualizers_08_and_39_use_chromatic_tokens_instead_of_neutral_ink() {
        let mut analyzer = Analyzer::new(48_000, 1_700_000_000.0);
        let mut frame = AnalysisFrame::silent();
        for i in 0..45 {
            frame = analyzer.step_demo(
                1.0 / 60.0,
                1_700_000_000.0 + (i as f64 / 60.0),
                GrooveKind::House,
            );
        }
        let pal = PaletteId::StudioGreen.palette();
        let ctx = RenderContext {
            width: 1280.0,
            height: 800.0,
            clock: ClockTime {
                hour: 12,
                minute: 0,
            },
            palette: pal,
            vu_bands: 24,
        };

        for vis in [
            VisualizerId::V08ThickConcentricRings,
            VisualizerId::V39SpectralBeatWoofers,
        ] {
            let mut list = DrawList::with_capacity(256);
            render_visualizer(vis, &mut list, &frame, &ctx);
            assert!(!list.is_empty());
            for p in list.instances() {
                assert_ne!(
                    p.color0[0..3],
                    pal.ink[0..3],
                    "visualizer #{} should use chromatic palette tokens instead of neutral ink",
                    vis.code()
                );
            }
        }
    }

    #[test]
    fn parallax_scroll_lanes_stay_horizontally_centered_and_reflect_spectrum_at_scroll_position() {
        let mut frame = AnalysisFrame::silent();
        frame.scroll_bass.fill(0.45);
        frame.scroll_mid.fill(0.45);
        frame.scroll_treble.fill(0.45);
        // Strong energy on right half of each frequency slice, zero on left half
        frame.bins[8..16].fill(0.95);
        frame.bins[29..42].fill(0.95);
        frame.bins[53..64].fill(0.95);

        let ctx = RenderContext {
            width: 1280.0,
            height: 800.0,
            clock: ClockTime {
                hour: 12,
                minute: 0,
            },
            palette: PaletteId::StudioGreen.palette(),
            vu_bands: 24,
        };
        let mut list = DrawList::with_capacity(256);
        render_visualizer(VisualizerId::V33Parallax3BandLines, &mut list, &frame, &ctx);

        let pad_y = (ctx.height * 0.028).max(10.0);
        let lane_h = (ctx.height - pad_y * 2.0) / 3.0;
        let expected_cys = [
            pad_y + lane_h * 0.5,
            pad_y + lane_h * 1.5,
            pad_y + lane_h * 2.5,
        ];

        let mut left_h_sum = 0.0_f32;
        let mut left_n = 0usize;
        let mut right_h_sum = 0.0_f32;
        let mut right_n = 0usize;

        for p in list.instances() {
            let cy = 0.5 * (p.p0[1] + p.p1[1]);
            let min_dist = expected_cys
                .iter()
                .map(|&ecy| (cy - ecy).abs())
                .fold(f32::INFINITY, f32::min);
            assert!(
                min_dist < 1e-3,
                "parallax lines must sit centered on lane axis with no wave sway (cy={cy:.2})"
            );
            let h = (p.p1[1] - p.p0[1]).abs();
            if p.p0[0] < ctx.width * 0.4 {
                left_h_sum += h;
                left_n += 1;
            } else if p.p0[0] > ctx.width * 0.6 {
                right_h_sum += h;
                right_n += 1;
            }
        }
        let avg_left = left_h_sum / left_n.max(1) as f32;
        let avg_right = right_h_sum / right_n.max(1) as f32;
        assert!(
            avg_right > avg_left * 1.25,
            "right-side spectrum energy must boost heights on right side (left={avg_left:.1}, right={avg_right:.1})"
        );
    }

    #[test]
    fn visualizer_46_numbers_show_spectrum_and_only_colon_shows_beat() {
        let pal = PaletteId::StudioGreen.palette();
        let ctx = RenderContext {
            width: 1280.0,
            height: 800.0,
            clock: ClockTime {
                hour: 20,
                minute: 48,
            },
            palette: pal,
            vu_bands: 24,
        };

        // Case 1: Pure beat pulse with silent spectrum -> ONLY the centered colon uses palette.low; all digits stay ink
        let mut beat_only = AnalysisFrame::silent();
        beat_only.beat = 1.0;
        let mut list_beat = DrawList::with_capacity(256);
        render_visualizer(
            VisualizerId::V46SquircleMatrixClock,
            &mut list_beat,
            &beat_only,
            &ctx,
        );
        let mut colon_hits = 0usize;
        for p in list_beat.instances() {
            let near_center = (p.p0[0] - ctx.width * 0.5).abs() < 45.0;
            if near_center {
                assert_eq!(p.color0[0..3], pal.low[0..3]);
                assert!(p.color0[3] > 0.95);
                colon_hits += 1;
            } else {
                assert_eq!(
                    p.color0[0..3],
                    pal.ink[0..3],
                    "digits must not light up on beat alone when spectrum is silent"
                );
                assert!(
                    (p.color0[3] - 0.30).abs() < 1e-3,
                    "unfilled digits should sit at calm 0.30 dimmed ink alpha"
                );
            }
        }
        assert_eq!(colon_hits, 4, "colon has 4 squircle cells");

        // Case 2: Treble-only spectrum (right half) with zero beat -> right digits fill with spectrum colors, left digits stay ink
        let mut treble_only = AnalysisFrame::silent();
        treble_only.bins[32..64].fill(0.95);
        let mut list_spec = DrawList::with_capacity(256);
        render_visualizer(
            VisualizerId::V46SquircleMatrixClock,
            &mut list_spec,
            &treble_only,
            &ctx,
        );
        let mut right_colored = 0usize;
        for p in list_spec.instances() {
            if p.p0[0] < ctx.width * 0.45 {
                assert_eq!(
                    p.color0[0..3],
                    pal.ink[0..3],
                    "left-side bass digits must remain ink when only treble bins are active"
                );
            } else if p.p0[0] > ctx.width * 0.55 && p.color0[0..3] != pal.ink[0..3] {
                right_colored += 1;
            }
        }
        assert!(
            right_colored > 15,
            "right-side minute digits must display active treble spectrum (got {right_colored} cells)"
        );
    }
}
