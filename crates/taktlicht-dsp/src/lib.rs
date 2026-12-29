//! Platform-independent real-time audio DSP, FFT, beat detection, physics, and synthetic demo grooves.

mod fft;
mod physics;
mod synth;
mod tempo;
mod track;

pub use synth::GrooveKind;

use fft::StereoFft;
use physics::PhysicsState;

/// Number of logarithmically spaced frequency bands across ~28 Hz – 18 kHz.
pub const N_BINS: usize = 64;
/// Number of waveform samples in `AnalysisFrame::wave_l`.
pub const N_WAVE: usize = 128;
/// Length of rolling scrolling VU history buffers.
pub const SCROLL_LEN: usize = 84;
/// Squircle matrix oscilloscope columns (`#04`).
pub const OSC_COLS: usize = 44;
/// Squircle matrix oscilloscope rows (`#04`).
pub const OSC_ROWS: usize = 20;
/// FFT window length in stereo samples.
pub const FFT_SIZE: usize = 2048;

#[derive(Debug, Clone, Copy)]
pub struct Shockwave {
    pub r: f32,
    pub speed: f32,
    pub strength: f32,
    pub is_accent: bool,
}

/// Immutable per-frame analysis snapshot consumed by `taktlicht-render`.
#[derive(Debug, Clone)]
pub struct AnalysisFrame {
    pub time: f32,
    pub bins: [f32; N_BINS],
    pub bins_l: [f32; N_BINS],
    pub bins_r: [f32; N_BINS],
    pub peaks: [f32; N_BINS],
    pub peaks_l: [f32; N_BINS],
    pub peaks_r: [f32; N_BINS],
    pub wave_l: [f32; N_WAVE],
    pub rms: f32,
    pub rms_l: f32,
    pub rms_r: f32,
    pub bass: f32,
    pub mid: f32,
    pub treble: f32,
    pub beat: f32,
    pub beat_env: f32,
    pub beat_count: u64,
    /// Continuous second-hand position in `[0.0, 60.0)` delayed to step on beats.
    pub beat_second_display: f32,
    pub woofer_pos_l: f32,
    pub woofer_pos_r: f32,
    pub shockwaves: Vec<Shockwave>,
    pub osc_trail: [f32; OSC_COLS * OSC_ROWS],
    pub scroll_mono: [f32; SCROLL_LEN],
    pub scroll_peak: [f32; SCROLL_LEN],
    pub scroll_l: [f32; SCROLL_LEN],
    pub scroll_r: [f32; SCROLL_LEN],
    pub scroll_bass: [f32; SCROLL_LEN],
    pub scroll_mid: [f32; SCROLL_LEN],
    pub scroll_treble: [f32; SCROLL_LEN],
    /// Fractional sub-column scroll progress `[0.0, 1.0)` for silky smooth 60/120fps scrolling (`#32`, `#33`, `#51`).
    pub scroll_main_frac: f32,
    pub scroll_bass_frac: f32,
    pub scroll_mid_frac: f32,
    pub scroll_treble_frac: f32,
    /// `true` on the single frame a probable new track begins after an inter-track silence gap.
    pub track_changed: bool,
}

impl AnalysisFrame {
    /// Returns a completely silent analysis frame (all zeros).
    pub fn silent() -> Self {
        Self {
            time: 0.0,
            bins: [0.0; N_BINS],
            bins_l: [0.0; N_BINS],
            bins_r: [0.0; N_BINS],
            peaks: [0.0; N_BINS],
            peaks_l: [0.0; N_BINS],
            peaks_r: [0.0; N_BINS],
            wave_l: [0.0; N_WAVE],
            rms: 0.0,
            rms_l: 0.0,
            rms_r: 0.0,
            bass: 0.0,
            mid: 0.0,
            treble: 0.0,
            beat: 0.0,
            beat_env: 0.0,
            beat_count: 0,
            beat_second_display: 0.0,
            woofer_pos_l: 0.0,
            woofer_pos_r: 0.0,
            shockwaves: Vec::new(),
            osc_trail: [0.0; OSC_COLS * OSC_ROWS],
            scroll_mono: [0.0; SCROLL_LEN],
            scroll_peak: [0.0; SCROLL_LEN],
            scroll_l: [0.0; SCROLL_LEN],
            scroll_r: [0.0; SCROLL_LEN],
            scroll_bass: [0.0; SCROLL_LEN],
            scroll_mid: [0.0; SCROLL_LEN],
            scroll_treble: [0.0; SCROLL_LEN],
            scroll_main_frac: 0.0,
            scroll_bass_frac: 0.0,
            scroll_mid_frac: 0.0,
            scroll_treble_frac: 0.0,
            track_changed: false,
        }
    }

    /// Downsamples 64 mono bands & peaks into `n` buckets via max-pooling.
    pub fn sample_bins(&self, n: usize) -> (Vec<f32>, Vec<f32>) {
        sample_slice(&self.bins, &self.peaks, n)
    }

    /// Downsamples 64 left-channel bands & peaks into `n` buckets via max-pooling.
    pub fn sample_bins_l(&self, n: usize) -> (Vec<f32>, Vec<f32>) {
        sample_slice(&self.bins_l, &self.peaks_l, n)
    }

    /// Downsamples 64 right-channel bands & peaks into `n` buckets via max-pooling.
    pub fn sample_bins_r(&self, n: usize) -> (Vec<f32>, Vec<f32>) {
        sample_slice(&self.bins_r, &self.peaks_r, n)
    }
}

fn sample_slice(src: &[f32; N_BINS], src_peaks: &[f32; N_BINS], n: usize) -> (Vec<f32>, Vec<f32>) {
    let n = n.max(1);
    let mut vals = Vec::with_capacity(n);
    let mut peaks = Vec::with_capacity(n);
    for i in 0..n {
        let s = (i * N_BINS) / n;
        let e = (((i + 1) * N_BINS) / n).max(s + 1).min(N_BINS);
        let mut v = 0.0_f32;
        let mut p = 0.0_f32;
        for k in s..e {
            v = v.max(src[k]);
            p = p.max(src_peaks[k]);
        }
        vals.push(v);
        peaks.push(p);
    }
    (vals, peaks)
}

/// Stateful stereo audio analyzer converting either live PCM or synthetic demo grooves into `AnalysisFrame`s.
pub struct Analyzer {
    fft: StereoFft,
    ring_l: [f32; FFT_SIZE],
    ring_r: [f32; FFT_SIZE],
    write_idx: usize,
    physics: PhysicsState,
    raw_l: [f32; N_BINS],
    raw_r: [f32; N_BINS],
    wave_l: [f32; N_WAVE],
    synth_time: f32,
    time_since_pcm: f32,
}

impl Analyzer {
    pub fn new(sample_rate: u32, initial_epoch_secs: f64) -> Self {
        Self {
            fft: StereoFft::new(sample_rate),
            ring_l: [0.0; FFT_SIZE],
            ring_r: [0.0; FFT_SIZE],
            write_idx: 0,
            physics: PhysicsState::new(initial_epoch_secs),
            raw_l: [0.0; N_BINS],
            raw_r: [0.0; N_BINS],
            wave_l: [0.0; N_WAVE],
            synth_time: 0.0,
            time_since_pcm: 1.0,
        }
    }

    /// Ingests interleaved PCM samples (`channels >= 1`, `f32` in `-1.0..=1.0`).
    pub fn push_interleaved(&mut self, samples: &[f32], channels: usize, sample_rate: u32) {
        if samples.is_empty() || channels == 0 {
            return;
        }
        self.time_since_pcm = 0.0;
        self.fft.configure_sample_rate(sample_rate);
        for frame in samples.chunks_exact(channels) {
            let l = frame[0];
            let r = if channels >= 2 { frame[1] } else { l };
            self.ring_l[self.write_idx] = if l.is_finite() { l } else { 0.0 };
            self.ring_r[self.write_idx] = if r.is_finite() { r } else { 0.0 };
            self.write_idx = (self.write_idx + 1) % FFT_SIZE;
        }
    }

    /// Advances live-audio FFT analysis & physics by `dt` seconds.
    pub fn step_live(&mut self, dt: f32, now_epoch_secs: f64) -> AnalysisFrame {
        let clamped_dt = dt.clamp(0.0, 0.05);
        self.time_since_pcm = (self.time_since_pcm + clamped_dt).min(5.0);
        if self.time_since_pcm > 0.15 {
            // Clear stale ring samples when the OS audio source pauses or stops delivering
            // callbacks so the visualizer never freezes on the last 42 ms of a song.
            self.ring_l.fill(0.0);
            self.ring_r.fill(0.0);
        }
        let live = self.fft.analyze(
            clamped_dt,
            &self.ring_l,
            &self.ring_r,
            self.write_idx,
            &mut self.raw_l,
            &mut self.raw_r,
            &mut self.wave_l,
        );
        self.physics.step(
            dt,
            now_epoch_secs,
            &self.raw_l,
            &self.raw_r,
            &self.wave_l,
            Some(live),
            None,
        );
        self.physics.snapshot()
    }

    /// Advances synthetic demo groove & physics by `dt` seconds.
    pub fn step_demo(&mut self, dt: f32, now_epoch_secs: f64, groove: GrooveKind) -> AnalysisFrame {
        let clamped = dt.clamp(0.0, 0.05);
        self.synth_time += clamped;
        let sample = synth::evaluate_groove(self.synth_time, groove);
        self.wave_l = sample.wave_l;
        self.physics.step(
            clamped,
            now_epoch_secs,
            &sample.target_l,
            &sample.target_r,
            &self.wave_l,
            None,
            Some((sample.beat_pulse, sample.beat_index)),
        );
        self.physics.snapshot()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    #[test]
    fn silence_stays_at_exact_zero() {
        let mut analyzer = Analyzer::new(48_000, 1_700_000_000.0);
        let frame = analyzer.step_live(1.0 / 60.0, 1_700_000_000.0);
        assert_eq!(frame.rms, 0.0);
        assert!(frame.bins.iter().all(|&b| b == 0.0));
        assert!(frame.osc_trail.iter().all(|&c| c == 0.0));
    }

    #[test]
    fn fft_separates_low_and_high_sine_tones() {
        let sr = 48_000_u32;
        let mut low_a = Analyzer::new(sr, 1_700_000_000.0);
        let mut high_a = Analyzer::new(sr, 1_700_000_000.0);

        let gen_stereo = |freq: f32| -> Vec<f32> {
            let mut out = Vec::with_capacity(FFT_SIZE * 2);
            for i in 0..FFT_SIZE {
                let s = (2.0 * PI * freq * (i as f32 / sr as f32)).sin() * 0.8;
                out.push(s);
                out.push(s);
            }
            out
        };

        low_a.push_interleaved(&gen_stereo(100.0), 2, sr);
        high_a.push_interleaved(&gen_stereo(6_000.0), 2, sr);

        let f_low = low_a.step_live(0.05, 1_700_000_000.0);
        let f_high = high_a.step_live(0.05, 1_700_000_000.0);

        let peak_bin = |bins: &[f32; N_BINS]| {
            bins.iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .map(|(i, _)| i)
                .unwrap()
        };

        let i_low = peak_bin(&f_low.bins);
        let i_high = peak_bin(&f_high.bins);
        assert!(
            i_low < 18,
            "100 Hz should peak in bass range, got bin {i_low}"
        );
        assert!(
            i_high > 45,
            "6 kHz should peak in treble range, got bin {i_high}"
        );
    }

    #[test]
    fn parallax_scroll_advances_treble_four_times_faster_than_bass() {
        let mut analyzer = Analyzer::new(48_000, 1_700_000_000.0);
        // Feed a short pulse then advance 0.44s (20 treble ticks, 10 mid ticks, 5 bass ticks)
        let mut frame = analyzer.step_demo(0.02, 1_700_000_000.0, GrooveKind::House);
        // Push known energy and check buffer fills more columns on treble than bass
        for step in 0..22 {
            frame = analyzer.step_demo(0.02, 1_700_000_000.0, GrooveKind::House);
            let _ = step;
        }
        let non_zero = |arr: &[f32; SCROLL_LEN]| arr.iter().filter(|&&v| v > 1e-4).count();
        let nz_treble = non_zero(&frame.scroll_treble);
        let nz_mid = non_zero(&frame.scroll_mid);
        let nz_bass = non_zero(&frame.scroll_bass);
        assert!(
            nz_treble > nz_mid && nz_mid > nz_bass,
            "expected treble ({nz_treble}) > mid ({nz_mid}) > bass ({nz_bass})"
        );
    }

    #[test]
    fn beat_delayed_second_hand_moves_on_every_beat_and_stays_faithful_to_wall_clock() {
        // 1_700_000_040 % 60 == 0, so +58 starts cleanly at :58 to exercise 59 -> 0 rollover
        let base = 1_700_000_098.0_f64;
        assert_eq!((base as i64).rem_euclid(60), 58);
        let mut analyzer = Analyzer::new(48_000, base);

        // Advance 3.0 seconds of 122 BPM House music (~6 beats): every beat must advance the hand!
        let mut frame = AnalysisFrame::silent();
        let mut prev_beats = 0u64;
        let mut prev_disp = frame.beat_second_display;
        let mut beat_moves = 0usize;
        for i in 0..180 {
            let elapsed = (i as f64 + 1.0) / 60.0;
            let now_sec = base + elapsed;
            frame = analyzer.step_demo(1.0 / 60.0, now_sec, GrooveKind::House);
            if frame.beat_count > prev_beats {
                prev_beats = frame.beat_count;
                // Let 4 frames settle or check subsequent delta; hand must step forward on each beat
                let diff = (frame.beat_second_display - prev_disp).rem_euclid(60.0);
                if diff > 0.05 {
                    beat_moves += 1;
                }
                prev_disp = frame.beat_second_display;
            }
        }
        // 122 BPM over 3s = ~6 beats; second hand must visibly step on nearly every single beat (not just once per second!)
        assert!(
            beat_moves >= 5,
            "second hand must move on every beat at 122 BPM, got {beat_moves} moves over {prev_beats} beats"
        );
        // After 3 seconds from :58, wall clock is :01 (1.0s). Beat-delayed second should sit near 0.2..1.2!
        assert!(
            frame.beat_second_display <= 1.2 || frame.beat_second_display >= 59.5,
            "expected rollover near :01, got {}",
            frame.beat_second_display
        );

        // Silence catch-up: start at :10 (1_700_000_050 % 60 == 10) and advance 3s in silence
        let silent_base = 1_700_000_050.0_f64;
        assert_eq!((silent_base as i64).rem_euclid(60), 10);
        let mut silent = Analyzer::new(48_000, silent_base);
        let mut f = AnalysisFrame::silent();
        for i in 0..180 {
            let now_sec = silent_base + (i as f64 + 1.0) / 60.0;
            f = silent.step_live(1.0 / 60.0, now_sec);
        }
        assert!(
            (11.5..=13.5).contains(&f.beat_second_display),
            "expected silence catch-up near :12..:13, got {}",
            f.beat_second_display
        );
    }

    #[test]
    fn all_demo_grooves_stay_finite_and_bounded() {
        for groove in GrooveKind::ALL {
            let mut analyzer = Analyzer::new(48_000, 1_700_000_000.0);
            for i in 0..120 {
                let frame =
                    analyzer.step_demo(1.0 / 60.0, 1_700_000_000.0 + (i as f64 / 60.0), groove);
                assert!(frame.rms.is_finite() && (0.0..=1.0).contains(&frame.rms));
                assert!(frame.woofer_pos_l.is_finite() && frame.woofer_pos_l <= 1.35);
                assert!(
                    frame
                        .bins
                        .iter()
                        .all(|v| v.is_finite() && (0.0..=1.0).contains(v))
                );
            }
        }
    }

    /// Simulates a heavily brickwall-limited 130 BPM Eurodance track WITH off-beat hi-hats AND
    /// syncopated ghost bass hits at arbitrary refresh rate `fps`.
    fn simulate_loud_eurodance_pcm(
        seconds: f32,
        fps: f32,
        sr: u32,
    ) -> (AnalysisFrame, f32, f32, u64, f32) {
        let mut analyzer = Analyzer::new(sr, 1_700_000_040.0);
        let dt = 1.0 / fps;
        let frames = (seconds * fps).round() as usize;
        let samples_per_frame = (sr as f32 * dt).round() as usize;
        let beat_period = 60.0 / 130.0; // 130 BPM
        let mut sample_idx = 0usize;
        let mut max_beat = 0.0_f32;
        let mut min_beat_after_warmup = 1.0_f32;
        let mut frame = AnalysisFrame::silent();

        for f in 0..frames {
            let mut pcm = Vec::with_capacity(samples_per_frame * 2);
            for _ in 0..samples_per_frame {
                let t = sample_idx as f32 / sr as f32;
                let bp = t.rem_euclid(beat_period);
                let kick_env = (-bp * 18.0).exp();
                let kick_freq = 55.0 + 95.0 * (-bp * 28.0).exp();
                let kick = (2.0 * PI * kick_freq * bp).sin() * kick_env * 0.65;
                // Syncopated 16th-note ghost bass pulse (should NOT cause double-time false beats!)
                let sub_p = (t + beat_period * 0.25).rem_euclid(beat_period);
                let ghost_bass = (2.0 * PI * 98.0 * t).sin() * (-sub_p * 22.0).exp() * 0.22;
                let duck = 1.0 - kick_env * 0.25;
                let synth_bass = (2.0 * PI * 110.0 * t).sin() * 0.26 * duck;
                let synth_lead = ((2.0 * PI * 440.0 * t).sin() * 0.22
                    + (2.0 * PI * 880.0 * t).sin() * 0.12)
                    * duck;
                let hat_p = (t + beat_period * 0.5).rem_euclid(beat_period);
                let hat = (2.0 * PI * 7_500.0 * t).sin() * (-hat_p * 32.0).exp() * 0.22;

                // Soft brickwall mastering limiter (tanh) simulating -7 LUFS 90s Eurodance
                let l = ((kick + ghost_bass + synth_bass + synth_lead + hat) * 1.35).tanh() * 0.92;
                let r = ((kick + ghost_bass + synth_bass * 0.92 + synth_lead * 1.08 - hat) * 1.35)
                    .tanh()
                    * 0.92;
                pcm.push(l);
                pcm.push(r);
                sample_idx += 1;
            }
            analyzer.push_interleaved(&pcm, 2, sr);
            let now_sec = 1_700_000_040.0 + (f as f64 * dt as f64);
            frame = analyzer.step_live(dt, now_sec);
            // Measure colon pulse swing after tempo lock warmup (~2.2 s)
            if f as f32 * dt > 2.2 {
                max_beat = max_beat.max(frame.beat);
                min_beat_after_warmup = min_beat_after_warmup.min(frame.beat);
            }
        }

        let beats = frame.beat_count;
        let bpm = analyzer.physics.tempo.estimated_bpm();
        (frame, max_beat, min_beat_after_warmup, beats, bpm)
    }

    #[test]
    fn live_beat_detector_and_scrolling_vu_stay_dynamic_on_loud_dance_music() {
        // Test at BOTH 60 Hz and 120 Hz ProMotion on brickwall-limited 130 BPM Eurodance + off-beat ghosts
        for fps in [60.0_f32, 120.0_f32] {
            let (frame, max_beat, min_beat, beats, bpm) =
                simulate_loud_eurodance_pcm(7.0, fps, 48_000);

            assert!(
                (122.0..=138.0).contains(&bpm),
                "[{fps}Hz] tempo tracker must lock near 130 BPM (ignoring off-beat ghosts), got {bpm:.1} BPM"
            );
            // After ~1.5s warmup, remaining ~5.5s at 130 BPM has ~11-12 quarter-note beats
            assert!(
                (8..=15).contains(&beats),
                "[{fps}Hz] expected steady quarter-note beat count (8..=15 in 7s), got {beats}"
            );
            assert!(
                max_beat > 0.65 && min_beat < 0.20,
                "[{fps}Hz] clock colon beat pulse must visibly swing high->low (max={max_beat:.2}, min={min_beat:.2})"
            );

            let recent = &frame.scroll_mono[SCROLL_LEN - 32..];
            let vu_max = recent.iter().copied().fold(0.0_f32, f32::max);
            let vu_min = recent.iter().copied().fold(1.0_f32, f32::min);
            assert!(
                vu_max > 0.65 && vu_min < 0.55 && (vu_max - vu_min) > 0.25,
                "[{fps}Hz] scrolling VU must stay dynamic on brickwall dance audio (min={vu_min:.2}, max={vu_max:.2})"
            );

            let recent_bass = &frame.scroll_bass[SCROLL_LEN - 24..];
            let b_max = recent_bass.iter().copied().fold(0.0_f32, f32::max);
            let b_min = recent_bass.iter().copied().fold(1.0_f32, f32::min);
            assert!(
                b_max > 0.60 && (b_max - b_min) > 0.25,
                "[{fps}Hz] parallax bass lane must breathe dynamically (min={b_min:.2}, max={b_max:.2})"
            );

            // Smooth sub-row anti-aliased #04 wave: thin core + smooth fractional cells
            let strong_cells = frame.osc_trail.iter().filter(|&&v| v >= 0.25).count();
            let avg_rows_per_col = strong_cells as f32 / OSC_COLS as f32;
            let aa_cells = frame
                .osc_trail
                .iter()
                .filter(|&&v| (0.06..0.85).contains(&v))
                .count();
            assert!(
                (0.9..=4.2).contains(&avg_rows_per_col) && aa_cells > 10,
                "[{fps}Hz] expected smooth sub-row anti-aliased wave (avg={avg_rows_per_col:.2}, aa={aa_cells})"
            );
        }
    }

    #[test]
    fn tempo_tracker_does_not_invent_beats_on_beatless_drone() {
        let sr = 48_000_u32;
        let mut analyzer = Analyzer::new(sr, 1_700_000_040.0);
        let dt = 1.0 / 60.0;
        let samples_per_frame = (sr as f32 * dt).round() as usize;
        let mut sample_idx = 0usize;
        let mut frame = AnalysisFrame::silent();

        for f in 0..240 {
            let mut pcm = Vec::with_capacity(samples_per_frame * 2);
            for _ in 0..samples_per_frame {
                let t = sample_idx as f32 / sr as f32;
                let drone = (2.0 * PI * 110.0 * t).sin() * 0.25
                    + (2.0 * PI * 165.0 * t).sin() * 0.20
                    + (2.0 * PI * 220.0 * t).sin() * 0.15;
                pcm.push(drone);
                pcm.push(drone);
                sample_idx += 1;
            }
            analyzer.push_interleaved(&pcm, 2, sr);
            frame = analyzer.step_live(dt, 1_700_000_040.0 + (f as f64 / 60.0));
        }
        assert_eq!(
            frame.beat_count, 0,
            "steady beatless drone must not produce phantom beats"
        );
    }

    #[test]
    fn quiet_passage_stays_low_amplitude_after_loud_chorus() {
        let sr = 48_000_u32;
        let dt = 1.0 / 60.0;
        let samples_per_frame = (sr as f32 * dt).round() as usize;
        let mut analyzer = Analyzer::new(sr, 1_700_000_040.0);
        let mut sample_idx = 0usize;
        let mut push_segment = |seconds: f32, gain: f32| -> AnalysisFrame {
            let frames = (seconds * 60.0).round() as usize;
            let mut last = AnalysisFrame::silent();
            for f in 0..frames {
                let mut pcm = Vec::with_capacity(samples_per_frame * 2);
                for _ in 0..samples_per_frame {
                    let t = sample_idx as f32 / sr as f32;
                    let s = ((2.0 * PI * 110.0 * t).sin() * 0.55
                        + (2.0 * PI * 440.0 * t).sin() * 0.35
                        + (2.0 * PI * 2400.0 * t).sin() * 0.20)
                        * gain;
                    pcm.push(s);
                    pcm.push(s);
                    sample_idx += 1;
                }
                analyzer.push_interleaved(&pcm, 2, sr);
                last = analyzer.step_live(dt, 1_700_000_040.0 + f as f64 * dt as f64);
            }
            last
        };

        // 4s loud chorus followed by 10s quiet verse (-18 dB = 0.125x amplitude)
        let loud_frame = push_segment(4.0, 0.85);
        let loud_rms = loud_frame.rms;
        let quiet_frame = push_segment(10.0, 0.10);
        let quiet_rms = quiet_frame.rms;
        let quiet_mean_bin = quiet_frame.bins.iter().sum::<f32>() / N_BINS as f32;

        assert!(
            loud_rms > 0.65,
            "loud chorus should reach high VU amplitude, got {loud_rms:.2}"
        );
        assert!(
            quiet_rms < 0.35,
            "10s quiet passage must stay calm rather than AGC-inflating to full scale (got rms={quiet_rms:.2})"
        );
        assert!(
            quiet_mean_bin < 0.35,
            "quiet passage spectrum bars must stay calm (got mean_bin={quiet_mean_bin:.2})"
        );
    }

    #[test]
    fn stale_ring_clears_to_silence_when_pcm_stops() {
        let sr = 48_000_u32;
        let mut analyzer = Analyzer::new(sr, 1_700_000_040.0);
        let loud: Vec<f32> = (0..FFT_SIZE * 2)
            .map(|i| (2.0 * PI * 220.0 * (i / 2) as f32 / sr as f32).sin() * 0.8)
            .collect();
        analyzer.push_interleaved(&loud, 2, sr);
        let active = analyzer.step_live(1.0 / 60.0, 1_700_000_040.0);
        assert!(active.rms > 0.2);

        // Stop pushing PCM for 0.6s -> must decay cleanly to silence instead of freezing
        let mut frame = active;
        for i in 0..36 {
            frame = analyzer.step_live(1.0 / 60.0, 1_700_000_040.0 + (i + 1) as f64 / 60.0);
        }
        assert!(
            frame.rms < 0.02,
            "visualizer must drop to silence when PCM stops arriving (got rms={:.3})",
            frame.rms
        );
    }
}
