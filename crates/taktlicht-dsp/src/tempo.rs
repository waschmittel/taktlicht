//! Tempo-locked musical beat & rhythm tracker (100 Hz log-compressed Onset Strength Signal +
//! temporally smoothed periodic comb autocorrelation + octave-guarded candidate hysteresis +
//! locked-period circular phasor PLL).
//!
//! Instead of firing blindly on every drum or bass transient—or jumping erratically during drum
//! fills, syncopation, or half-time breakdowns—`TempoTracker` identifies the song's dominant
//! steady tempo (`68..176 BPM`), holds it through transient fills/breakdowns via a smoothed
//! tempogram and multi-window confirmation hysteresis, and phase-locks a steady beat clock to the
//! musical grid while unlocking cleanly during silence or beatless ambient passages.

use std::f32::consts::TAU;

const OSS_HZ: f32 = 100.0;
const OSS_DT: f32 = 1.0 / OSS_HZ;
const OSS_LEN: usize = 700; // 7.0 seconds of 10 ms onset strength history
const MIN_LAG: usize = 34; // 176.5 BPM
const MAX_LAG: usize = 88; // 68.2 BPM
const ANALYSIS_WINDOW: usize = 600; // 6.0 s autocorrelation window (7..17 beats)
const PHASE_WINDOW: usize = 320; // 3.2 s circular phasor window for responsive yet steady phase
const ANALYZE_EVERY_TICKS: usize = 20; // re-estimate tempo & phase every 0.20 s
const CANDIDATE_CONFIRM_TICKS: u8 = 8; // 1.6 s of consecutive agreement before switching locked tempo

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

    // Temporally smoothed comb tempogram (prevents single-bar fills from overturning established meter)
    smooth_scores: [f32; MAX_LAG + 1],
    tempogram_seeded: bool,

    // Candidate confirmation hysteresis for tempo changes while locked
    candidate_lag: f32,
    candidate_streak: u8,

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
            smooth_scores: [0.0; MAX_LAG + 1],
            tempogram_seeded: false,
            candidate_lag: 50.0,
            candidate_streak: 0,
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

    #[cfg(test)]
    pub(crate) fn is_locked(&self) -> bool {
        self.is_locked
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
            if self.silence_secs > 0.65 {
                // Clear stale OSS & tempogram history after a real silence gap so the next song
                // acquires its own tempo cleanly without correlating against the previous song.
                self.oss_filled = 0;
                self.oss_write = 0;
                self.ticks_since_analyze = 0;
                self.local_mean = 0.0;
                self.smooth_scores.fill(0.0);
                self.tempogram_seeded = false;
                self.candidate_streak = 0;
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
            let raw_novelty = (sample - self.local_mean * 0.90).max(0.0);
            // Mild logarithmic compression prevents a single loud crash/drop from dominating autocorrelation
            let novelty = (1.0 + 10.0 * raw_novelty).ln() * 0.1;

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

        if !has_audio || self.oss_energy < 0.0020 {
            return None;
        }

        // Smoothly slew period toward validated target period (confirmed tempo changes snap inside
        // estimate_tempo_and_phase only after multi-window hysteresis confirmation, never on 1 noisy tick)
        let slew = 1.0 - (-1.4 * dt).exp();
        self.period_sec += (self.target_period_sec - self.period_sec) * slew;

        if !self.is_locked {
            return None;
        }

        // Advance phase-locked beat clock strictly along the musical tempo grid
        let prev_phase = self.phase;
        let mut next_phase = prev_phase + dt / self.period_sec;

        // Calm circular PLL pull toward locked-period comb phase (keeps beat aligned to downbeats
        // while staying completely immune to individual off-beat drums, fills, or syncopation)
        let phase_err = wrap_signed(self.target_phase - next_phase.rem_euclid(1.0));
        let pll_gain = 2.0 * dt;
        // Clamp negative corrections so PLL never pulls a beat backward across the 1.0 boundary twice
        let correction = (phase_err * pll_gain).clamp(-0.025, 0.045);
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

        let mut raw_scores = [0.0_f32; MAX_LAG + 1];
        let mut r1_scores = [0.0_f32; MAX_LAG + 1];
        let mut inst_scores = [0.0_f32; MAX_LAG + 1];
        let mut raw_sum = 0.0_f32;
        let mut lag_count = 0.0_f32;

        // Zero-lag OSS energy for normalized periodicity ratio r1(lag) / r0
        let mut r0 = 0.0_f32;
        for age in 0..available {
            let v = oss_at(age);
            r0 += v * v;
        }
        r0 /= available.max(1) as f32;

        for lag in MIN_LAG..=MAX_LAG {
            let limit1 = available.saturating_sub(lag);
            if limit1 < 20 {
                continue;
            }
            let mut r1 = 0.0_f32;
            for age in 0..limit1 {
                // Mild recency taper across the 6 s window
                let w = 1.0 - 0.30 * (age as f32 / available as f32);
                r1 += w * oss_at(age) * oss_at(age + lag);
            }
            r1 /= limit1 as f32;

            // 2-beat & 3-beat harmonic comb reinforcement favors true quarter-note meter over
            // 16th-note jitter and 3:2 dotted-eighth traps
            let mut r2 = 0.0_f32;
            let lag2 = lag * 2;
            if available > lag2 + 16 {
                let limit2 = available - lag2;
                for age in 0..limit2 {
                    r2 += oss_at(age) * oss_at(age + lag2);
                }
                r2 /= limit2 as f32;
            }

            let mut r3 = 0.0_f32;
            let lag3 = lag * 3;
            if available > lag3 + 16 {
                let limit3 = available - lag3;
                for age in 0..limit3 {
                    r3 += oss_at(age) * oss_at(age + lag3);
                }
                r3 /= limit3 as f32;
            }

            let raw = r1 + 0.55 * r2 + 0.25 * r3;
            r1_scores[lag] = r1;
            raw_scores[lag] = raw;
            raw_sum += raw;
            lag_count += 1.0;

            // Ellis (2007) perceptual tempo prior centered at 120 BPM (lag = 50 @ 100 Hz)
            let oct = (lag as f32 / 50.0).log2();
            let prior = (-0.5 * (oct / 0.48).powi(2)).exp();
            inst_scores[lag] = raw * prior;
        }

        let mean_raw = raw_sum / lag_count.max(1.0);
        if mean_raw < 1e-7 || r0 < 1e-6 {
            self.confidence *= 0.6;
            if self.confidence < 1.1 {
                self.is_locked = false;
                self.candidate_streak = 0;
            }
            return;
        }

        // Normalize instantaneous tempogram by mean_raw so loudness changes don't bias the EMA
        let ema_alpha = if !self.tempogram_seeded {
            1.0
        } else if self.is_locked {
            0.20
        } else {
            0.45
        };
        for lag in MIN_LAG..=MAX_LAG {
            let norm_sc = inst_scores[lag] / mean_raw;
            self.smooth_scores[lag] += (norm_sc - self.smooth_scores[lag]) * ema_alpha;
        }
        self.tempogram_seeded = true;

        // Global best lag on the temporally smoothed tempogram
        let mut best_lag = MIN_LAG;
        let mut best_score = -1.0_f32;
        for (lag, &sc) in self
            .smooth_scores
            .iter()
            .enumerate()
            .take(MAX_LAG + 1)
            .skip(MIN_LAG)
        {
            if sc > best_score {
                best_score = sc;
                best_lag = lag;
            }
        }
        let best_refined = refine_lag_parabolic(&self.smooth_scores, best_lag);

        // Local best lag near the currently locked tempo (±5%) for gentle natural drift tracking
        let cur_lag = (self.period_sec * OSS_HZ).clamp(MIN_LAG as f32, MAX_LAG as f32);
        let local_min = ((cur_lag * 0.95).floor() as usize).clamp(MIN_LAG, MAX_LAG);
        let local_max = ((cur_lag * 1.05).ceil() as usize).clamp(MIN_LAG, MAX_LAG);
        let mut local_lag = cur_lag.round() as usize;
        let mut local_score = -1.0_f32;
        for (lag, &sc) in self
            .smooth_scores
            .iter()
            .enumerate()
            .take(local_max + 1)
            .skip(local_min)
        {
            if sc > local_score {
                local_score = sc;
                local_lag = lag;
            }
        }
        let local_refined = refine_lag_parabolic(&self.smooth_scores, local_lag);

        // Evaluate rhythmic validity at the active lag (locked local lag if locked, else global best)
        let eval_lag = if self.is_locked { local_lag } else { best_lag };
        let eval_raw = raw_scores[eval_lag].max(raw_scores[best_lag]);
        let eval_r1 = r1_scores[eval_lag].max(r1_scores[best_lag]);
        let instant_conf = eval_raw / mean_raw;
        // Normalized periodicity rejects one-off startup clicks & non-periodic drones
        let periodicity = eval_r1 / r0.max(1e-8);
        let recent_window = available.min(100);
        let mut recent_peak = 0.0_f32;
        for age in 0..recent_window {
            recent_peak = recent_peak.max(oss_at(age));
        }
        let has_rhythmic_transients =
            periodicity > 0.14 && recent_peak > 0.020 && eval_raw > 0.0002;

        let effective_conf = if has_rhythmic_transients {
            instant_conf
        } else {
            0.0
        };
        self.confidence += (effective_conf - self.confidence) * 0.30;

        let was_locked = self.is_locked;
        if has_rhythmic_transients && self.confidence > 1.55 {
            self.is_locked = true;
        } else if !has_rhythmic_transients || self.confidence < 1.15 {
            self.is_locked = false;
            self.candidate_streak = 0;
        }

        // Tempo selection with octave-guarded candidate confirmation hysteresis
        let mut switched_tempo = false;
        if !self.is_locked || !was_locked {
            self.target_period_sec = (best_refined / OSS_HZ).clamp(0.33, 0.90);
            self.candidate_streak = 0;
        } else {
            let rel_diff = (best_refined - cur_lag).abs() / cur_lag;
            if rel_diff <= 0.06 {
                // Global winner agrees with our locked tempo: track gentle micro-drift smoothly
                self.target_period_sec = (local_refined / OSS_HZ).clamp(0.33, 0.90);
                self.candidate_streak = 0;
            } else {
                // A distant lag won the smoothed tempogram: require strong margin + multi-window confirmation
                let required_ratio = if is_harmonic_alias(best_refined, cur_lag) {
                    1.75
                } else {
                    1.38
                };
                if best_score > local_score.max(1e-4) * required_ratio {
                    if self.candidate_streak > 0
                        && ((best_refined - self.candidate_lag).abs() / self.candidate_lag) < 0.05
                    {
                        self.candidate_lag = self.candidate_lag * 0.7 + best_refined * 0.3;
                        self.candidate_streak = self.candidate_streak.saturating_add(1);
                    } else {
                        self.candidate_lag = best_refined;
                        self.candidate_streak = 1;
                    }

                    if self.candidate_streak >= CANDIDATE_CONFIRM_TICKS {
                        let new_period = (self.candidate_lag / OSS_HZ).clamp(0.33, 0.90);
                        self.period_sec = new_period;
                        self.target_period_sec = new_period;
                        self.candidate_streak = 0;
                        switched_tempo = true;
                    }
                } else {
                    self.candidate_streak = self.candidate_streak.saturating_sub(1);
                }

                // While holding the locked tempo, only gently nudge toward local peak if it is still strong
                if !switched_tempo && local_score > 1.1 {
                    self.target_period_sec = (local_refined / OSS_HZ).clamp(0.33, 0.90);
                }
            }
        }

        // Compute global beat phase at the LOCKED period (never a jittery instantaneous lag!)
        // over the recent PHASE_WINDOW so phase remains silky-stable.
        let phase_lag = if self.is_locked && was_locked && !switched_tempo {
            self.period_sec * OSS_HZ
        } else {
            self.target_period_sec * OSS_HZ
        };
        let phase_avail = available.min(PHASE_WINDOW);
        let mut cos_sum = 0.0_f32;
        let mut sin_sum = 0.0_f32;
        for age in 0..phase_avail {
            let v = oss_at(age);
            if v <= 1e-5 {
                continue;
            }
            let recency = (-(age as f32) / 160.0).exp();
            let w = v.powf(1.35) * recency;
            let angle = (age as f32 / phase_lag) * TAU;
            cos_sum += w * angle.cos();
            sin_sum += w * angle.sin();
        }
        if cos_sum.hypot(sin_sum) > 1e-6 {
            let phase_now = (sin_sum.atan2(cos_sum) / TAU).rem_euclid(1.0);
            self.target_phase = phase_now;
            if (!was_locked && self.is_locked) || switched_tempo {
                // Snap cleanly onto the musical grid on initial lock or confirmed song/tempo switch
                self.period_sec = self.target_period_sec;
                self.phase = phase_now;
            }
        }
    }
}

/// Parabolic sub-sample refinement around `best_lag` for exact fractional BPM resolution.
#[inline]
fn refine_lag_parabolic(scores: &[f32; MAX_LAG + 1], best_lag: usize) -> f32 {
    if best_lag > MIN_LAG && best_lag < MAX_LAG {
        let yl = scores[best_lag - 1];
        let yc = scores[best_lag];
        let yr = scores[best_lag + 1];
        let denom = yl - 2.0 * yc + yr;
        if denom.abs() > 1e-9 {
            return best_lag as f32 + (0.5 * (yl - yr) / denom).clamp(-0.5, 0.5);
        }
    }
    best_lag as f32
}

/// Returns `true` when `cand_lag` is an octave (`2×`, `0.5×`) or triplet/dotted (`3/2×`, `2/3×`,
/// `4/3×`, `3/4×`) harmonic alias of `cur_lag`.
#[inline]
fn is_harmonic_alias(cand_lag: f32, cur_lag: f32) -> bool {
    let ratio = cand_lag / cur_lag.max(1.0);
    const ALIASES: [f32; 6] = [0.5, 2.0, 2.0 / 3.0, 1.5, 0.75, 4.0 / 3.0];
    ALIASES.iter().any(|&a| ((ratio - a).abs() / a) < 0.08)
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

#[cfg(test)]
mod tests {
    use super::*;

    fn push_groove_segment(
        tracker: &mut TempoTracker,
        bpm: f32,
        secs: f32,
        dt: f32,
        t_start: f32,
        mut flux_fn: impl FnMut(f32, f32) -> f32,
    ) -> (f32, f32, usize) {
        let period = 60.0 / bpm;
        let steps = (secs / dt).round() as usize;
        let mut min_bpm = f32::INFINITY;
        let mut max_bpm = 0.0_f32;
        let mut beats = 0usize;
        for i in 0..steps {
            let t = t_start + i as f32 * dt;
            let flux = flux_fn(t, period);
            if tracker.step(dt, flux, flux >= 0.0).is_some() {
                beats += 1;
            }
            if tracker.is_locked() {
                let est = tracker.estimated_bpm();
                min_bpm = min_bpm.min(est);
                max_bpm = max_bpm.max(est);
            }
        }
        (min_bpm, max_bpm, beats)
    }

    #[test]
    fn holds_steady_tempo_through_drum_fill_and_halftime_breakdown() {
        let mut tracker = TempoTracker::new();
        let dt = 1.0 / 60.0;
        let mut t = 0.0_f32;

        // 1) Establish steady 124 BPM groove for 6 seconds
        let _ = push_groove_segment(&mut tracker, 124.0, 6.0, dt, t, |time, p| {
            let ph = time.rem_euclid(p) / p;
            if ph < 0.08 {
                0.85
            } else if (ph - 0.5).abs() < 0.04 {
                0.22 // off-beat hi-hat
            } else {
                0.02
            }
        });
        t += 6.0;
        assert!(tracker.is_locked());
        let locked_bpm = tracker.estimated_bpm();
        assert!(
            (121.0..=127.0).contains(&locked_bpm),
            "expected lock near 124 BPM, got {locked_bpm:.1}"
        );

        // 2) 2-second chaotic 16th-note drum fill + loud crash outlier -> tempo must NOT jump erratically!
        let (fill_min, fill_max, _) =
            push_groove_segment(&mut tracker, 124.0, 2.0, dt, t, |time, p| {
                let sub = (time * 4.0).rem_euclid(p) / p;
                if (time - 6.5).abs() < 0.03 {
                    4.5 // huge crash cymbal outlier
                } else if sub < 0.12 {
                    0.75
                } else {
                    0.05
                }
            });
        t += 2.0;
        assert!(
            (118.0..=130.0).contains(&fill_min) && (118.0..=130.0).contains(&fill_max),
            "drum fill caused erratic BPM swing: {fill_min:.1}..{fill_max:.1} BPM"
        );

        // 3) 2.5-second half-time snare-only breakdown (every 2 beats = 62 BPM) -> must NOT flip octave!
        let (half_min, half_max, _) =
            push_groove_segment(&mut tracker, 124.0, 2.5, dt, t, |time, p| {
                let p2 = p * 2.0;
                let ph = time.rem_euclid(p2) / p2;
                if ph < 0.06 { 0.80 } else { 0.02 }
            });
        assert!(
            (118.0..=130.0).contains(&half_min) && (118.0..=130.0).contains(&half_max),
            "half-time breakdown caused octave flip: {half_min:.1}..{half_max:.1} BPM"
        );
    }

    #[test]
    fn adapts_cleanly_to_genuine_new_song_tempo() {
        let mut tracker = TempoTracker::new();
        let dt = 1.0 / 60.0;

        // Song 1: 128 BPM for 5 seconds
        let _ = push_groove_segment(&mut tracker, 128.0, 5.0, dt, 0.0, |time, p| {
            if time.rem_euclid(p) / p < 0.08 {
                0.85
            } else {
                0.02
            }
        });
        assert!(
            (124.0..=132.0).contains(&tracker.estimated_bpm()),
            "expected ~128 BPM, got {:.1}",
            tracker.estimated_bpm()
        );

        // 1.2s inter-track silence
        for _ in 0..72 {
            tracker.step(dt, 0.0, false);
        }
        assert!(
            !tracker.is_locked(),
            "should unlock during inter-track silence"
        );

        // Song 2: 96 BPM for 4 seconds -> should lock cleanly to 96 BPM
        let _ = push_groove_segment(&mut tracker, 96.0, 4.0, dt, 6.2, |time, p| {
            if time.rem_euclid(p) / p < 0.08 {
                0.85
            } else {
                0.02
            }
        });
        assert!(tracker.is_locked());
        let new_bpm = tracker.estimated_bpm();
        assert!(
            (92.0..=100.0).contains(&new_bpm),
            "expected new song lock near 96 BPM, got {new_bpm:.1}"
        );
    }

    #[test]
    fn adapts_to_sustained_crossfade_tempo_change_without_silence() {
        let mut tracker = TempoTracker::new();
        let dt = 1.0 / 60.0;

        // Song 1: 120 BPM for 6 seconds
        let _ = push_groove_segment(&mut tracker, 120.0, 6.0, dt, 0.0, |time, p| {
            if time.rem_euclid(p) / p < 0.08 {
                0.85
            } else {
                0.02
            }
        });
        assert!((116.0..=124.0).contains(&tracker.estimated_bpm()));

        // Direct DJ cut to 95 BPM (no silence) sustained for 9 seconds -> hysteresis confirms and switches!
        let _ = push_groove_segment(&mut tracker, 95.0, 9.0, dt, 6.0, |time, p| {
            if time.rem_euclid(p) / p < 0.08 {
                0.85
            } else {
                0.02
            }
        });
        let after_bpm = tracker.estimated_bpm();
        assert!(
            (91.0..=99.0).contains(&after_bpm),
            "expected confirmed switch to ~95 BPM, got {after_bpm:.1}"
        );
    }
}
