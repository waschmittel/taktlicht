//! Hann-windowed stereo FFT mapped onto 64 logarithmic perceptual frequency bands,
//! plus linear spectral-flux onset energy, true stereo PCM RMS, and a phase-locked low-passed waveform.

use crate::{FFT_SIZE, N_BINS, N_WAVE};
use rustfft::{Fft, FftPlanner, num_complex::Complex};
use std::sync::Arc;

const MIN_FREQ_HZ: f32 = 28.0;
const MAX_FREQ_HZ: f32 = 18_000.0;
const RMS_WINDOW: usize = 1024; // ~21 ms at 48 kHz: fast enough to separate 130+ BPM kicks
const WAVE_SRC: usize = 1024;
const WAVE_STRIDE: usize = 4; // 128 * 4 = 512 samples (~10.7 ms at 48 kHz -> ~1.5-2.5 smooth cycles)

/// Linear-domain audio measurements extracted directly from live PCM + FFT (not dB-compressed).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct LiveMetrics {
    pub rms_l: f32,
    pub rms_r: f32,
    pub lin_bass: f32,
    pub lin_mid: f32,
    pub lin_treble: f32,
    pub onset_flux: f32,
}

const ONSET_BANDS: usize = 6;
/// Frequency edges (Hz) for the 6 Parseval-invariant onset sub-bands:
/// Sub (30-80), Kick (80-160), Punch (160-320), Snare (320-700), Mid (700-1600), Attack (1600-3500).
const ONSET_EDGES_HZ: [f32; ONSET_BANDS + 1] = [30.0, 80.0, 160.0, 320.0, 700.0, 1600.0, 3500.0];
const ONSET_WEIGHTS: [f32; ONSET_BANDS] = [2.6, 2.4, 1.3, 0.9, 0.45, 0.25];

pub(crate) struct StereoFft {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    buf_l: Vec<Complex<f32>>,
    buf_r: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    prev_onset_bands: [f32; ONSET_BANDS],
    wave_agc: f32,
    sample_rate: u32,
    band_ranges: [(usize, usize); N_BINS],
    band_gains: [f32; N_BINS],
}

impl StereoFft {
    pub(crate) fn new(sample_rate: u32) -> Self {
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(FFT_SIZE);
        let scratch_len = fft.get_inplace_scratch_len();

        let window: Vec<f32> = (0..FFT_SIZE)
            .map(|i| {
                let phase = (2.0 * std::f32::consts::PI * i as f32) / (FFT_SIZE as f32 - 1.0);
                0.5 * (1.0 - phase.cos())
            })
            .collect();

        let mut this = Self {
            fft,
            window,
            buf_l: vec![Complex::new(0.0, 0.0); FFT_SIZE],
            buf_r: vec![Complex::new(0.0, 0.0); FFT_SIZE],
            scratch: vec![Complex::new(0.0, 0.0); scratch_len],
            prev_onset_bands: [0.0; ONSET_BANDS],
            wave_agc: 0.25,
            sample_rate: 0,
            band_ranges: [(0, 1); N_BINS],
            band_gains: [1.0; N_BINS],
        };
        this.configure_sample_rate(sample_rate.max(8_000));
        this
    }

    pub(crate) fn configure_sample_rate(&mut self, sample_rate: u32) {
        let sr = sample_rate.max(8_000);
        if self.sample_rate == sr {
            return;
        }
        self.sample_rate = sr;
        let nyquist = (sr as f32 * 0.5).min(MAX_FREQ_HZ);
        let max_bin = FFT_SIZE / 2 - 1;
        let bin_hz = sr as f32 / FFT_SIZE as f32;
        let log_min = MIN_FREQ_HZ.ln();
        let log_max = nyquist.max(MIN_FREQ_HZ * 2.0).ln();

        for i in 0..N_BINS {
            let f0 = (log_min + (log_max - log_min) * (i as f32 / N_BINS as f32)).exp();
            let f1 = (log_min + (log_max - log_min) * ((i + 1) as f32 / N_BINS as f32)).exp();
            let b0 = ((f0 / bin_hz).floor() as usize).clamp(1, max_bin);
            let b1 = ((f1 / bin_hz).ceil() as usize).clamp(b0 + 1, max_bin + 1);
            self.band_ranges[i] = (b0, b1);

            // Mild perceptual tilt (+5 dB across spectrum) so treble doesn't disappear on pink-like music
            let norm = i as f32 / (N_BINS as f32 - 1.0);
            self.band_gains[i] = 1.0 + norm * 1.15;
        }
    }

    /// Runs stereo FFT on the latest `FFT_SIZE` samples from circular buffers `ring_l`/`ring_r`
    /// ending at `write_idx`, returning normalized `[0.0, 1.0]` bands, a clean low-passed
    /// oscilloscope waveform, and linear-domain `LiveMetrics` for beat detection and dynamic VU.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn analyze(
        &mut self,
        dt: f32,
        ring_l: &[f32; FFT_SIZE],
        ring_r: &[f32; FFT_SIZE],
        write_idx: usize,
        out_l: &mut [f32; N_BINS],
        out_r: &mut [f32; N_BINS],
        out_wave: &mut [f32; N_WAVE],
    ) -> LiveMetrics {
        let mut energy = 0.0_f32;
        let mut rms_sq_l = 0.0_f32;
        let mut rms_sq_r = 0.0_f32;
        let rms_start = FFT_SIZE - RMS_WINDOW;

        for i in 0..FFT_SIZE {
            let idx = (write_idx + i) % FFT_SIZE;
            let sl = ring_l[idx];
            let sr = ring_r[idx];
            energy += sl * sl + sr * sr;
            if i >= rms_start {
                rms_sq_l += sl * sl;
                rms_sq_r += sr * sr;
            }
            let w = self.window[i];
            self.buf_l[i] = Complex::new(sl * w, 0.0);
            self.buf_r[i] = Complex::new(sr * w, 0.0);
        }

        // Pure digital silence guard: keep OLED black with zero noise floor
        if energy < 1e-10 {
            out_l.fill(0.0);
            out_r.fill(0.0);
            out_wave.fill(0.0);
            self.prev_onset_bands.fill(0.0);
            return LiveMetrics::default();
        }

        self.fft
            .process_with_scratch(&mut self.buf_l, &mut self.scratch);
        self.fft
            .process_with_scratch(&mut self.buf_r, &mut self.scratch);

        let inv_scale = 2.0 / (FFT_SIZE as f32 * 0.5); // Hann coherent gain compensation
        for i in 0..N_BINS {
            let (b0, b1) = self.band_ranges[i];
            let mut sum_l = 0.0_f32;
            let mut sum_r = 0.0_f32;
            let count = (b1 - b0).max(1) as f32;
            for b in b0..b1 {
                sum_l += self.buf_l[b].norm();
                sum_r += self.buf_r[b].norm();
            }
            let mag_l = (sum_l / count) * inv_scale * self.band_gains[i];
            let mag_r = (sum_r / count) * inv_scale * self.band_gains[i];
            out_l[i] = mag_to_normalized(mag_l);
            out_r[i] = mag_to_normalized(mag_r);
        }

        // Linear-domain 6-band energy flux & 3-band energies (Parseval-invariant across steady chords
        // and immune to loud dB compression).
        let bin_hz = self.sample_rate as f32 / FFT_SIZE as f32;
        let mut onset_band_sq = [0.0_f32; ONSET_BANDS];
        let mut bass_sq = 0.0_f32;
        let mut bass_n = 0.0_f32;
        let mut mid_sq = 0.0_f32;
        let mut mid_n = 0.0_f32;
        let mut treble_sq = 0.0_f32;
        let mut treble_n = 0.0_f32;

        for b in 1..(FFT_SIZE / 2) {
            let freq = b as f32 * bin_hz;
            if freq > MAX_FREQ_HZ {
                break;
            }
            let mag = 0.5 * (self.buf_l[b].norm() + self.buf_r[b].norm()) * inv_scale;
            let pwr = mag * mag;

            for ob in 0..ONSET_BANDS {
                if freq >= ONSET_EDGES_HZ[ob] && freq < ONSET_EDGES_HZ[ob + 1] {
                    onset_band_sq[ob] += pwr;
                    break;
                }
            }

            if (28.0..200.0).contains(&freq) {
                bass_sq += pwr;
                bass_n += 1.0;
            } else if (200.0..2500.0).contains(&freq) {
                mid_sq += pwr;
                mid_n += 1.0;
            } else if (2500.0..=16_000.0).contains(&freq) {
                treble_sq += pwr;
                treble_n += 1.0;
            }
        }

        // ProMotion-independent spectral flux: compare each Parseval sub-band RMS against a ~45 ms EMA
        // with a 4% relative deadband so steady chords/pads never produce Hann-sidelobe ripple flux.
        let ref_alpha = 1.0 - (-22.0 * dt.clamp(0.001, 0.05)).exp();
        let mut onset_flux = 0.0_f32;
        for ob in 0..ONSET_BANDS {
            let band_rms = onset_band_sq[ob].sqrt();
            let diff = (band_rms - self.prev_onset_bands[ob] * 1.04).max(0.0);
            self.prev_onset_bands[ob] += (band_rms - self.prev_onset_bands[ob]) * ref_alpha;
            onset_flux += diff * ONSET_WEIGHTS[ob];
        }

        // Clean, phase-locked oscilloscope waveform for #04:
        // Zero-phase forward+backward 1-pole low-pass (~420 Hz) isolates the warm fundamental wave
        // so curves flow smoothly across the 44x20 squircle matrix.
        let mut smooth = [0.0_f32; WAVE_SRC];
        let wave_start = FFT_SIZE - WAVE_SRC;
        for (i, slot) in smooth.iter_mut().enumerate() {
            let idx = (write_idx + wave_start + i) % FFT_SIZE;
            *slot = 0.5 * (ring_l[idx] + ring_r[idx]);
        }
        let lp_alpha =
            (2.0 * std::f32::consts::PI * 420.0 / self.sample_rate as f32).clamp(0.025, 0.25);
        for i in 1..WAVE_SRC {
            smooth[i] = smooth[i - 1] + lp_alpha * (smooth[i] - smooth[i - 1]);
        }
        for i in (0..(WAVE_SRC - 1)).rev() {
            smooth[i] = smooth[i + 1] + lp_alpha * (smooth[i] - smooth[i + 1]);
        }

        // Trigger on the steepest rising zero-crossing so the wave locks stably in phase
        let max_trigger = WAVE_SRC.saturating_sub(N_WAVE * WAVE_STRIDE + 1);
        let search_start = 64.min(max_trigger);
        let mut trigger = search_start;
        let mut best_slope = -1.0_f32;
        for i in search_start..max_trigger {
            let prev = smooth[i - 1];
            let cur = smooth[i];
            if prev <= 0.0 && cur > 0.0 {
                let slope = cur - prev;
                if slope > best_slope {
                    best_slope = slope;
                    trigger = i;
                }
            }
        }

        let mut local_peak = 0.0_f32;
        for i in 0..N_WAVE {
            let v = smooth[trigger + i * WAVE_STRIDE].abs();
            if v > local_peak {
                local_peak = v;
            }
        }
        // Slow ProMotion-independent wave AGC with a musical floor so loud tracks never clip
        // flat against the walls, while long quiet passages stay genuinely calm and small.
        let wave_atk = 1.0 - (-14.0 * dt.clamp(0.001, 0.05)).exp();
        let wave_rel = 1.0 - (-0.06 * dt.clamp(0.001, 0.05)).exp();
        self.wave_agc += (local_peak - self.wave_agc)
            * if local_peak > self.wave_agc {
                wave_atk
            } else {
                wave_rel
            };
        let wave_scale = 0.84 / self.wave_agc.max(0.22);
        for (i, slot) in out_wave.iter_mut().enumerate() {
            let s = smooth[trigger + i * WAVE_STRIDE] * wave_scale;
            *slot = s.clamp(-0.96, 0.96);
        }

        LiveMetrics {
            rms_l: (rms_sq_l / RMS_WINDOW as f32).sqrt().min(1.0),
            rms_r: (rms_sq_r / RMS_WINDOW as f32).sqrt().min(1.0),
            lin_bass: if bass_n > 0.0 {
                (bass_sq / bass_n).sqrt()
            } else {
                0.0
            },
            lin_mid: if mid_n > 0.0 {
                (mid_sq / mid_n).sqrt()
            } else {
                0.0
            },
            lin_treble: if treble_n > 0.0 {
                (treble_sq / treble_n).sqrt()
            } else {
                0.0
            },
            onset_flux,
        }
    }
}

/// Maps linear FFT magnitude onto `[0.0, 1.0]` over a ~50 dB musical window (`-52 dB .. -2 dB`)
/// with a mild perceptual curve so quiet passages stay calm while loud peaks remain punchy.
fn mag_to_normalized(mag: f32) -> f32 {
    if mag <= 1e-6 {
        return 0.0;
    }
    let db = 20.0 * mag.log10();
    ((db + 52.0) / 50.0).clamp(0.0, 1.0).powf(1.35)
}
