//! Tempo-locked musical beat & rhythm tracker (100 Hz Onset Strength Signal + periodic comb
//! autocorrelation + circular phasor phase-locked loop).
//!
//! Instead of firing blindly on every drum or bass transient, `TempoTracker` identifies the
//! song's dominant steady tempo (`68..176 BPM`) and phase-locks a beat clock to the musical grid,
//! ignoring off-beat hi-hats, fills, and syncopated bass notes while unlocking cleanly during
//! silence or beatless ambient passages.

use std::f32::consts::TAU;

const OSS_HZ: f32 = 100.0;
const OSS_DT: f32 = 1.0 / OSS_HZ;
const OSS_LEN: usize = 400; // 4.0 seconds of 10 ms onset strength history
const MIN_LAG: usize = 34; // 176.5 BPM
const MAX_LAG: usize = 88; // 68.2 BPM
const ANALYSIS_WINDOW: usize = 300; // 3.0 s autocorrelation window
const ANALYZE_EVERY_TICKS: usize = 20; // re-estimate tempo & phase every 0.20 s

pub(crate) struct TempoTracker {
    oss: [f32; OSS_LEN],
    oss_write: usize,
    oss_filled: usize,
    oss_acc: f32,
    ticks_since_analyze: usize,

    // Per-10ms peak capture so fast transients are never missed at 60 Hz or 120 Hz
    pending_flux: f32,
    local_mean: f32,
    oss_energy: f32,

    // Locked tempo state
    period_sec: f32,
    target_period_sec: f32,
    phase: f32,
    target_phase: f32,
    confidence: f32,
    is_locked: bool,
    cooldown: f32,
    silence_secs: f32,
}

impl TempoTracker {
    pub(crate) fn new() -> Self {
        Self {
            oss: [0.0; OSS_LEN],
            oss_write: 0,
            oss_filled: 0,
            oss_acc: 0.0,
            ticks_since_analyze: 0,
            pending_flux: 0.0,
            local_mean: 0.0,
            oss_energy: 0.0,
            period_sec: 0.5, // 120 BPM neutral default
            target_period_sec: 0.5,
            phase: 0.0,
            target_phase: 0.0,
            confidence: 0.0,
            is_locked: false,
            cooldown: 0.0,
            silence_secs: 2.0,
        }
    }

    #[cfg(test)]
    pub(crate) fn estimated_bpm(&self) -> f32 {
        60.0 / self.period_sec.max(0.2)
    }

    /// Steps the tempo tracker by `dt` seconds given the current frame's linear `onset_flux`
    /// and whether audio is currently active. Returns `Some(strength)` ONLY when the locked
    /// rhythmic beat lands (never on random off-beat drums/bass).
    pub(crate) fn step(&mut self, dt: f32, onset_flux: f32, has_audio: bool) -> Option<f32> {
        self.cooldown = (self.cooldown - dt).max(0.0);

        if !has_audio {
            self.silence_secs = (self.silence_secs + dt).min(10.0);
            if self.silence_secs > 0.35 {
                self.confidence *= (-4.0 * dt).exp();
                self.oss_energy *= (-5.0 * dt).exp();
                if self.confidence < 0.8 {
                    self.is_locked = false;
                }
            }
        } else {
            self.silence_secs = 0.0;
        }

        // Capture peak onset flux across sub-10ms frames (e.g. 120 Hz) without injecting fake zeros on 60 Hz frames
        let flux = if has_audio { onset_flux } else { 0.0 };
        self.pending_flux = self.pending_flux.max(flux);
        self.oss_acc += dt;

        let mut pushed_any = false;
        while self.oss_acc >= OSS_DT {
            self.oss_acc -= OSS_DT;
            let sample = self.pending_flux;
            pushed_any = true;

            // Adaptive local mean subtraction turns steady loud floors into 0.0 and rhythmic hits into crisp spikes
            self.local_mean += (sample - self.local_mean) * 0.035;
            let novelty = (sample - self.local_mean * 0.90).max(0.0);

            self.oss[self.oss_write] = novelty;
            self.oss_write = (self.oss_write + 1) % OSS_LEN;
            self.oss_filled = (self.oss_filled + 1).min(OSS_LEN);

            // Track short-term rhythmic energy (~0.6 s window) so breakdowns/beatless drones unlock
            self.oss_energy += (novelty - self.oss_energy) * 0.025;

            // Advance target_phase along with wall time between periodic analyses
            self.target_phase = (self.target_phase + OSS_DT / self.period_sec).rem_euclid(1.0);

            self.ticks_since_analyze += 1;
            if self.ticks_since_analyze >= ANALYZE_EVERY_TICKS && self.oss_filled >= 120 {
                self.ticks_since_analyze = 0;
                self.estimate_tempo_and_phase();
            }
        }
        if pushed_any {
            self.pending_flux = 0.0;
        }

        if !has_audio || self.oss_energy < 0.0025 {
            return None;
        }

        // Smoothly slew period toward newly estimated target period
        let period_diff = (self.target_period_sec - self.period_sec).abs() / self.period_sec;
        if period_diff > 0.12 && self.confidence > 2.2 {
            // Song/tempo change: switch cleanly rather than gliding through wrong intermediate BPMs
            self.period_sec = self.target_period_sec;
            self.phase = self.target_phase;
        } else {
            let slew = 1.0 - (-2.5 * dt).exp();
            self.period_sec += (self.target_period_sec - self.period_sec) * slew;
        }

        if !self.is_locked {
            return None;
        }

        // Advance phase-locked beat clock strictly along the musical tempo grid
        let prev_phase = self.phase;
        let mut next_phase = prev_phase + dt / self.period_sec;

        // Gentle circular PLL pull toward global comb phase (keeps beat locked to downbeats
        // while remaining completely immune to individual off-beat drums or syncopated bass)
        let phase_err = wrap_signed(self.target_phase - next_phase.rem_euclid(1.0));
        let pll_gain = 3.2 * dt;
        // Clamp negative corrections so PLL never pulls a beat backward across the 1.0 boundary twice
        let correction = (phase_err * pll_gain).clamp(-0.04, 0.08);
        next_phase = (next_phase + correction).max(prev_phase);

        if next_phase >= 1.0 {
            self.phase = next_phase - next_phase.floor();
            if self.cooldown <= 0.0 {
                self.cooldown = self.period_sec * 0.65;
                let strength = (0.72 + (self.confidence - 1.5).clamp(0.0, 2.5) * 0.11).min(1.0);
                return Some(strength);
            }
        } else {
            self.phase = next_phase;
        }

        None
    }

    fn estimate_tempo_and_phase(&mut self) {
        let available = self.oss_filled.min(ANALYSIS_WINDOW);
        if available < MAX_LAG + 20 {
            return;
        }

        let oss_at = |age: usize| -> f32 {
            // age = 0 is the most recently written sample
            let idx = (self.oss_write + OSS_LEN - 1 - age) % OSS_LEN;
            self.oss[idx]
        };

        let mut scores = [0.0_f32; MAX_LAG + 1];
        let mut raw_scores = [0.0_f32; MAX_LAG + 1];
        let mut r1_scores = [0.0_f32; MAX_LAG + 1];
        let mut raw_sum = 0.0_f32;
        let mut lag_count = 0.0_f32;

        // Zero-lag OSS energy for normalized periodicity ratio r1(lag) / r0
        let mut r0 = 0.0_f32;
        for age in 0..available {
            let v = oss_at(age);
            r0 += v * v;
        }
        r0 /= available.max(1) as f32;

        let cur_lag = self.period_sec * OSS_HZ;

        for lag in MIN_LAG..=MAX_LAG {
            let limit1 = available.saturating_sub(lag);
            if limit1 < 20 {
                continue;
            }
            let mut r1 = 0.0_f32;
            for age in 0..limit1 {
                // Slightly weight recent beats higher so tempo changes adapt faster
                let w = 1.0 - 0.35 * (age as f32 / available as f32);
                r1 += w * oss_at(age) * oss_at(age + lag);
            }
            r1 /= limit1 as f32;

            // Half-bar / 2-beat harmonic reinforcement favors true quarter-note meter over 16th-note jitter
            let mut r2 = 0.0_f32;
            let lag2 = lag * 2;
            if available > lag2 + 16 {
                let limit2 = available - lag2;
                for age in 0..limit2 {
                    r2 += oss_at(age) * oss_at(age + lag2);
                }
                r2 /= limit2 as f32;
            }

            let raw = r1 + 0.55 * r2;
            r1_scores[lag] = r1;
            raw_scores[lag] = raw;
            raw_sum += raw;
            lag_count += 1.0;

            // Ellis (2007) perceptual tempo prior centered at 120 BPM (lag = 50 @ 100 Hz)
            let oct = (lag as f32 / 50.0).log2();
            let prior = (-0.5 * (oct / 0.48).powi(2)).exp();

            // Mild hysteresis around currently locked tempo to prevent octave/half-time flipping
            let continuity = if self.is_locked && ((lag as f32 - cur_lag).abs() / cur_lag) < 0.07 {
                1.18
            } else {
                1.0
            };

            scores[lag] = raw * prior * continuity;
        }

        let mean_raw = raw_sum / lag_count.max(1.0);
        if mean_raw < 1e-7 || r0 < 1e-6 {
            self.confidence *= 0.6;
            if self.confidence < 1.1 {
                self.is_locked = false;
            }
            return;
        }

        let mut best_lag = MIN_LAG;
        let mut best_score = -1.0_f32;
        for (lag, &sc) in scores.iter().enumerate().take(MAX_LAG + 1).skip(MIN_LAG) {
            if sc > best_score {
                best_score = sc;
                best_lag = lag;
            }
        }

        // Parabolic sub-sample refinement for exact BPM (e.g. 130.0 BPM = 46.15 samples)
        let refined_lag = if best_lag > MIN_LAG && best_lag < MAX_LAG {
            let yl = scores[best_lag - 1];
            let yc = scores[best_lag];
            let yr = scores[best_lag + 1];
            let denom = yl - 2.0 * yc + yr;
            if denom.abs() > 1e-9 {
                best_lag as f32 + (0.5 * (yl - yr) / denom).clamp(-0.5, 0.5)
            } else {
                best_lag as f32
            }
        } else {
            best_lag as f32
        };

        let instant_conf = raw_scores[best_lag] / mean_raw;
        // Normalized periodicity rejects one-off startup clicks & non-periodic drones (single spike -> ~0.0; real groove -> 0.25..0.85)
        let periodicity = r1_scores[best_lag] / r0.max(1e-8);
        let recent_window = available.min(100);
        let mut recent_peak = 0.0_f32;
        for age in 0..recent_window {
            recent_peak = recent_peak.max(oss_at(age));
        }
        let has_rhythmic_transients =
            periodicity > 0.14 && recent_peak > 0.025 && raw_scores[best_lag] > 0.0003;

        let effective_conf = if has_rhythmic_transients {
            instant_conf
        } else {
            0.0
        };
        self.confidence += (effective_conf - self.confidence) * 0.35;

        let was_locked = self.is_locked;
        if has_rhythmic_transients && self.confidence > 1.55 {
            self.is_locked = true;
        } else if !has_rhythmic_transients || self.confidence < 1.20 {
            self.is_locked = false;
        }

        self.target_period_sec = (refined_lag / OSS_HZ).clamp(0.33, 0.90);

        // Compute global beat phase via weighted circular phasor sum over recent OSS.
        // Because age = t_now - t_beat = +phase * P (mod P), atan2(sin, cos) / TAU gives exact current phase.
        let mut cos_sum = 0.0_f32;
        let mut sin_sum = 0.0_f32;
        for age in 0..available {
            let v = oss_at(age);
            if v <= 1e-5 {
                continue;
            }
            let recency = (-(age as f32) / 180.0).exp();
            // Emphasize strong downbeat spikes over weaker subdivision hits
            let w = v.powf(1.35) * recency;
            let angle = (age as f32 / refined_lag) * TAU;
            cos_sum += w * angle.cos();
            sin_sum += w * angle.sin();
        }
        if cos_sum.hypot(sin_sum) > 1e-6 {
            let phase_now = (sin_sum.atan2(cos_sum) / TAU).rem_euclid(1.0);
            self.target_phase = phase_now;
            if !was_locked && self.is_locked {
                // Snap straight onto the locked beat phase on initial acquisition
                self.period_sec = self.target_period_sec;
                self.phase = phase_now;
            }
        }
    }
}

/// Wraps an angular/phase difference into `[-0.5, 0.5]`.
#[inline]
fn wrap_signed(mut d: f32) -> f32 {
    d = d.rem_euclid(1.0);
    if d > 0.5 {
        d -= 1.0;
    }
    d
}
