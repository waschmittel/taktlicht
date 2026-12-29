//! Frame-rate-independent ballistics, adaptive linear-flux beat detection, auto-leveled VU &
//! parallax dynamics, woofer springs, thin oscilloscope matrix persistence, and beat-delayed second hand.

use crate::fft::LiveMetrics;
use crate::tempo::TempoTracker;
use crate::track::TrackChangeDetector;
use crate::{AnalysisFrame, N_BINS, N_WAVE, OSC_COLS, OSC_ROWS, SCROLL_LEN, Shockwave};

pub(crate) struct PhysicsState {
    pub time: f32,
    pub bins_l: [f32; N_BINS],
    pub bins_r: [f32; N_BINS],
    pub bins: [f32; N_BINS],
    pub peaks: [f32; N_BINS],
    pub peaks_l: [f32; N_BINS],
    pub peaks_r: [f32; N_BINS],
    peak_hold: [f32; N_BINS],
    peak_vel: [f32; N_BINS],

    pub rms: f32,
    pub rms_l: f32,
    pub rms_r: f32,
    pub bass: f32,
    pub mid: f32,
    pub treble: f32,

    // Slow AGC peak + partial-floor envelopes for dynamic scrolling VU & parallax lanes
    // (prevents pegging at the top even on brickwall-limited pop/Eurodance tracks)
    agc_vu: f32,
    floor_vu: f32,
    agc_bass: f32,
    floor_bass: f32,
    agc_mid: f32,
    floor_mid: f32,
    agc_treble: f32,
    floor_treble: f32,
    dyn_bass: f32,
    dyn_mid: f32,
    dyn_treble: f32,

    // Real-audio tempo-locked rhythm & beat-phase tracker
    pub(crate) tempo: TempoTracker,
    time_since_beat: f32,
    pub beat: f32,
    pub beat_env: f32,
    pub beat_count: u64,
    last_synth_beat: i64,

    // Beat-delayed real-time second hand (#47) using sub-second wall-clock precision so every beat ticks
    beat_sec_target: f64,
    beat_sec_display: f64,

    // Dynamic punchy spring-damper woofer cones (#39 & #42)
    pub woofer_pos_l: f32,
    woofer_vel_l: f32,
    pub woofer_pos_r: f32,
    woofer_vel_r: f32,

    // Shockwave pulses (#36)
    pub shockwaves: Vec<Shockwave>,

    // Squircle matrix oscilloscope trail & temporally smoothed wave (#04)
    pub osc_trail: [f32; OSC_COLS * OSC_ROWS],
    smooth_wave: [f32; N_WAVE],

    // Scrolling VU history (#31b, #32, #44) & Parallax lanes (#33, #51)
    pub scroll_mono: [f32; SCROLL_LEN],
    pub scroll_peak: [f32; SCROLL_LEN],
    pub scroll_l: [f32; SCROLL_LEN],
    pub scroll_r: [f32; SCROLL_LEN],
    pub scroll_bass: [f32; SCROLL_LEN],
    pub scroll_mid: [f32; SCROLL_LEN],
    pub scroll_treble: [f32; SCROLL_LEN],
    t_main: f32,
    t_bass: f32,
    t_mid: f32,
    t_treble: f32,
    running_peak: f32,

    track_detector: TrackChangeDetector,
    track_changed: bool,
}

impl PhysicsState {
    pub(crate) fn new(initial_epoch_secs: f64) -> Self {
        Self {
            time: 0.0,
            bins_l: [0.0; N_BINS],
            bins_r: [0.0; N_BINS],
            bins: [0.0; N_BINS],
            peaks: [0.0; N_BINS],
            peaks_l: [0.0; N_BINS],
            peaks_r: [0.0; N_BINS],
            peak_hold: [0.0; N_BINS],
            peak_vel: [0.0; N_BINS],
            rms: 0.0,
            rms_l: 0.0,
            rms_r: 0.0,
            bass: 0.0,
            mid: 0.0,
            treble: 0.0,
            agc_vu: 0.25,
            floor_vu: 0.0,
            agc_bass: 0.11,
            floor_bass: 0.0,
            agc_mid: 0.055,
            floor_mid: 0.0,
            agc_treble: 0.028,
            floor_treble: 0.0,
            dyn_bass: 0.0,
            dyn_mid: 0.0,
            dyn_treble: 0.0,
            tempo: TempoTracker::new(),
            time_since_beat: 2.0,
            beat: 0.0,
            beat_env: 0.0,
            beat_count: 0,
            last_synth_beat: -1,
            beat_sec_target: initial_epoch_secs,
            beat_sec_display: initial_epoch_secs,
            woofer_pos_l: 0.0,
            woofer_vel_l: 0.0,
            woofer_pos_r: 0.0,
            woofer_vel_r: 0.0,
            shockwaves: Vec::with_capacity(8),
            osc_trail: [0.0; OSC_COLS * OSC_ROWS],
            smooth_wave: [0.0; N_WAVE],
            scroll_mono: [0.0; SCROLL_LEN],
            scroll_peak: [0.0; SCROLL_LEN],
            scroll_l: [0.0; SCROLL_LEN],
            scroll_r: [0.0; SCROLL_LEN],
            scroll_bass: [0.0; SCROLL_LEN],
            scroll_mid: [0.0; SCROLL_LEN],
            scroll_treble: [0.0; SCROLL_LEN],
            t_main: 0.0,
            t_bass: 0.0,
            t_mid: 0.0,
            t_treble: 0.0,
            running_peak: 0.0,
            track_detector: TrackChangeDetector::new(),
            track_changed: false,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn step(
        &mut self,
        dt: f32,
        now_epoch_secs: f64,
        target_l: &[f32; N_BINS],
        target_r: &[f32; N_BINS],
        wave_l: &[f32; N_WAVE],
        live: Option<LiveMetrics>,
        synth_beat: Option<(f32, i64)>,
    ) {
        let dt = dt.clamp(0.0, 0.05);
        self.time += dt;

        // Smooth spectrum bands with asymmetric ProMotion-independent attack/release
        let attack = 1.0 - (-25.0 * dt).exp();
        let release = 1.0 - (-8.5 * dt).exp();

        let mut bass_sum = 0.0_f32;
        let mut mid_sum = 0.0_f32;
        let mut treble_sum = 0.0_f32;
        let mut sum_l = 0.0_f32;
        let mut sum_r = 0.0_f32;

        for i in 0..N_BINS {
            let tl = target_l[i].clamp(0.0, 1.0);
            let tr = target_r[i].clamp(0.0, 1.0);
            self.bins_l[i] +=
                (tl - self.bins_l[i]) * if tl > self.bins_l[i] { attack } else { release };
            self.bins_r[i] +=
                (tr - self.bins_r[i]) * if tr > self.bins_r[i] { attack } else { release };
            let v = 0.5 * (self.bins_l[i] + self.bins_r[i]);
            self.bins[i] = v;

            self.peaks_l[i] = self.bins_l[i].max(self.peaks_l[i] - dt * 0.52);
            self.peaks_r[i] = self.bins_r[i].max(self.peaks_r[i] - dt * 0.52);

            if v >= self.peaks[i] {
                self.peaks[i] = v;
                self.peak_hold[i] = 0.36;
                self.peak_vel[i] = 0.0;
            } else if self.peak_hold[i] > 0.0 {
                self.peak_hold[i] -= dt;
            } else {
                self.peak_vel[i] += dt * 1.85;
                self.peaks[i] = v.max(self.peaks[i] - self.peak_vel[i] * dt);
            }

            sum_l += self.bins_l[i];
            sum_r += self.bins_r[i];
            if i < 16 {
                bass_sum += v;
            } else if i < 42 {
                mid_sum += v;
            } else {
                treble_sum += v;
            }
        }

        self.bass = bass_sum / 16.0;
        self.mid = mid_sum / 26.0;
        self.treble = treble_sum / 22.0;

        // Dynamic auto-leveled VU & 3-band scroll levels
        if let Some(m) = live {
            let agc_atk = 1.0 - (-12.0 * dt).exp();
            // Slow ~22s AGC release + musical reference floors ensure loud choruses never peg
            // while long quiet passages (intros, verses, acoustic breakdowns) stay genuinely calm.
            let agc_rel = 1.0 - (-0.045 * dt).exp();
            let vu_atk = 1.0 - (-40.0 * dt).exp();
            let vu_rel = 1.0 - (-13.5 * dt).exp();

            let vu_peak = m.rms_l.max(m.rms_r);
            self.agc_vu += (vu_peak - self.agc_vu)
                * if vu_peak > self.agc_vu {
                    agc_atk
                } else {
                    agc_rel
                };
            let vu_ref = self.agc_vu.max(0.22);
            let norm_l = (m.rms_l / vu_ref).clamp(0.0, 1.0);
            let norm_r = (m.rms_r / vu_ref).clamp(0.0, 1.0);
            let norm_mono = 0.5 * (norm_l + norm_r);

            // Track lower envelope slowly so brickwall-limited tracks still carve clear valleys
            let fl_up = 1.0 - (-0.45 * dt).exp();
            let fl_dn = 1.0 - (-2.2 * dt).exp();
            self.floor_vu += (norm_mono - self.floor_vu)
                * if norm_mono > self.floor_vu {
                    fl_up
                } else {
                    fl_dn
                };
            let vu_base = (self.floor_vu * 0.65).min(0.62);
            let target_vu_l = expand_dynamic(norm_l, vu_base, 1.45);
            let target_vu_r = expand_dynamic(norm_r, vu_base, 1.45);
            self.rms_l += (target_vu_l - self.rms_l)
                * if target_vu_l > self.rms_l {
                    vu_atk
                } else {
                    vu_rel
                };
            self.rms_r += (target_vu_r - self.rms_r)
                * if target_vu_r > self.rms_r {
                    vu_atk
                } else {
                    vu_rel
                };
            if vu_peak < 1e-4 {
                self.rms_l = 0.0;
                self.rms_r = 0.0;
                self.floor_vu = 0.0;
            }
            self.rms = 0.5 * (self.rms_l + self.rms_r);

            // Auto-leveled linear band energies with partial-floor contrast for #33 / #51 parallax lanes
            self.agc_bass += (m.lin_bass - self.agc_bass)
                * if m.lin_bass > self.agc_bass {
                    agc_atk
                } else {
                    agc_rel
                };
            self.agc_mid += (m.lin_mid - self.agc_mid)
                * if m.lin_mid > self.agc_mid {
                    agc_atk
                } else {
                    agc_rel
                };
            self.agc_treble += (m.lin_treble - self.agc_treble)
                * if m.lin_treble > self.agc_treble {
                    agc_atk
                } else {
                    agc_rel
                };

            let nb = (m.lin_bass / self.agc_bass.max(0.10)).clamp(0.0, 1.0);
            let nm = (m.lin_mid / self.agc_mid.max(0.05)).clamp(0.0, 1.0);
            let nt = (m.lin_treble / self.agc_treble.max(0.025)).clamp(0.0, 1.0);

            self.floor_bass +=
                (nb - self.floor_bass) * if nb > self.floor_bass { fl_up } else { fl_dn };
            self.floor_mid +=
                (nm - self.floor_mid) * if nm > self.floor_mid { fl_up } else { fl_dn };
            self.floor_treble +=
                (nt - self.floor_treble) * if nt > self.floor_treble { fl_up } else { fl_dn };

            let tb = expand_dynamic(nb, (self.floor_bass * 0.60).min(0.58), 1.40);
            let tm = expand_dynamic(nm, (self.floor_mid * 0.60).min(0.58), 1.40);
            let tt = expand_dynamic(nt, (self.floor_treble * 0.60).min(0.58), 1.40);

            self.dyn_bass +=
                (tb - self.dyn_bass) * if tb > self.dyn_bass { vu_atk } else { vu_rel };
            self.dyn_mid += (tm - self.dyn_mid) * if tm > self.dyn_mid { vu_atk } else { vu_rel };
            self.dyn_treble +=
                (tt - self.dyn_treble) * if tt > self.dyn_treble { vu_atk } else { vu_rel };
            if vu_peak < 1e-4 {
                self.dyn_bass = 0.0;
                self.dyn_mid = 0.0;
                self.dyn_treble = 0.0;
                self.floor_bass = 0.0;
                self.floor_mid = 0.0;
                self.floor_treble = 0.0;
            }
        } else {
            // Synthetic demo grooves already emit clean [0, 1] dynamic targets
            self.rms_l = ((sum_l / N_BINS as f32) * 1.15 + self.bass * 0.25).clamp(0.0, 1.0);
            self.rms_r = ((sum_r / N_BINS as f32) * 1.15 + self.mid * 0.22).clamp(0.0, 1.0);
            self.rms = 0.5 * (self.rms_l + self.rms_r);
            self.dyn_bass = self.bass;
            self.dyn_mid = self.mid;
            self.dyn_treble = self.treble;
        }

        // Beat detection: synthetic groove beat or tempo-locked musical rhythm tracker
        let beat_triggered = if let Some((pulse, beat_idx)) = synth_beat {
            self.beat = pulse.clamp(0.0, 1.0);
            if beat_idx != self.last_synth_beat {
                self.last_synth_beat = beat_idx;
                true
            } else {
                false
            }
        } else {
            let m = live.unwrap_or_default();
            let has_audio = m.rms_l.max(m.rms_r) > 0.004;
            if let Some(strength) = self.tempo.step(dt, m.onset_flux, has_audio) {
                self.beat = strength;
                true
            } else {
                self.beat *= (-9.5 * dt).exp();
                if self.beat < 0.005 {
                    self.beat = 0.0;
                }
                false
            }
        };

        self.beat_env = self.beat.max(self.beat_env * (-6.0 * dt).exp());

        if beat_triggered {
            self.time_since_beat = 0.0;
            self.beat_count = self.beat_count.wrapping_add(1);
            // Advance straight to exact sub-second wall-clock time on EVERY beat so the second
            // hand moves on every beat (even >60 BPM) while staying faithful to real time.
            if now_epoch_secs > self.beat_sec_target {
                self.beat_sec_target = now_epoch_secs;
            }
            if self.bass > 0.10 || self.beat > 0.25 {
                self.shockwaves.push(Shockwave {
                    r: 0.0,
                    speed: 1.15 + self.dyn_bass * 0.55,
                    strength: (0.55 + self.beat * 0.45).clamp(0.0, 1.0),
                    is_accent: self.beat_count.is_multiple_of(4),
                });
                if self.shockwaves.len() > 6 {
                    self.shockwaves.remove(0);
                }
            }
        } else {
            self.time_since_beat = (self.time_since_beat + dt).min(10.0);
            if now_epoch_secs < self.beat_sec_target - 5.0 {
                // Handle manual system-clock backward jumps gracefully
                self.beat_sec_target = now_epoch_secs;
                self.beat_sec_display = now_epoch_secs;
            } else if self.time_since_beat >= 1.5 {
                // During silence/beatless ambient, tick cleanly once per integer second
                let floored = now_epoch_secs.floor();
                if floored > self.beat_sec_target {
                    self.beat_sec_target = floored;
                }
            } else if now_epoch_secs - self.beat_sec_target >= 1.8 {
                // Cap maximum lag so the hand never falls far behind real time
                self.beat_sec_target = now_epoch_secs;
            }
        }

        let sec_ease = (1.0 - (-28.0 * dt as f64).exp()).clamp(0.0, 1.0);
        self.beat_sec_display += (self.beat_sec_target - self.beat_sec_display) * sec_ease;

        // Update shockwaves
        for sw in &mut self.shockwaves {
            sw.r += sw.speed * dt;
            sw.strength *= (-1.4 * dt).exp();
        }
        self.shockwaves
            .retain(|sw| sw.r <= 1.45 && sw.strength >= 0.04);

        // Dynamic punchy spring-damper woofer cones (#39 & #42)
        let w_target_l =
            (self.dyn_bass * 0.85 + self.beat * 0.72 + self.rms_l * 0.22).clamp(0.0, 1.25);
        let w_target_r =
            (self.dyn_bass * 0.78 + self.beat * 0.68 + self.rms_r * 0.26).clamp(0.0, 1.25);
        let k = 68.0_f32;
        let damp = 5.4_f32;
        self.woofer_vel_l += ((w_target_l - self.woofer_pos_l) * k - self.woofer_vel_l * damp) * dt;
        self.woofer_pos_l = (self.woofer_pos_l + self.woofer_vel_l * dt).clamp(0.0, 1.35);
        self.woofer_vel_r += ((w_target_r - self.woofer_pos_r) * k - self.woofer_vel_r * damp) * dt;
        self.woofer_pos_r = (self.woofer_pos_r + self.woofer_vel_r * dt).clamp(0.0, 1.35);

        // Stamp #04 squircle matrix oscilloscope trail: temporally smoothed wave + sub-row anti-aliasing
        let osc_decay = (-28.0 * dt).exp();
        for cell in &mut self.osc_trail {
            *cell *= osc_decay;
            if *cell < 0.015 {
                *cell = 0.0;
            }
        }
        let has_signal = self.rms > 0.005 || live.is_some_and(|m| m.rms_l.max(m.rms_r) > 0.003);
        if has_signal {
            let wave_alpha = 1.0 - (-20.0 * dt).exp();
            for i in 0..N_WAVE {
                self.smooth_wave[i] += (wave_l[i] - self.smooth_wave[i]) * wave_alpha;
            }

            let max_row = (OSC_ROWS - 1) as f32;
            let mut prev_row_f: Option<f32> = None;
            for c in 0..OSC_COLS {
                let wi =
                    ((c as f32 / (OSC_COLS - 1) as f32) * (N_WAVE - 1) as f32).floor() as usize;
                let norm_y = (0.5 - self.smooth_wave[wi] * 0.45).clamp(0.0, 1.0);
                let row_f = (norm_y * max_row).clamp(0.0, max_row);

                // Sub-row anti-aliasing: blend brightness smoothly across floor & ceil rows
                let stamp_subrow = |trail: &mut [f32; OSC_COLS * OSC_ROWS], rf: f32, gain: f32| {
                    let r0 = rf.floor() as usize;
                    let r1 = (r0 + 1).min(OSC_ROWS - 1);
                    let f = rf - r0 as f32;
                    let w0 = (1.0 - f).powf(0.85) * gain;
                    let w1 = f.powf(0.85) * gain;
                    let s0 = &mut trail[r0 * OSC_COLS + c];
                    *s0 = s0.max(w0);
                    if r1 != r0 {
                        let s1 = &mut trail[r1 * OSC_COLS + c];
                        *s1 = s1.max(w1);
                    }
                };

                stamp_subrow(&mut self.osc_trail, row_f, 1.0);

                // Smooth sub-row bridge on moderate slopes so curves stay continuous without thick blocks
                if let Some(prf) = prev_row_f {
                    let span = (row_f - prf).abs();
                    if (1.35..=5.0).contains(&span) {
                        let steps = span.ceil() as usize;
                        for s in 1..steps {
                            let t = s as f32 / steps as f32;
                            let rf = prf + (row_f - prf) * t;
                            stamp_subrow(&mut self.osc_trail, rf, 0.55);
                        }
                    }
                }
                prev_row_f = Some(row_f);
            }
        } else {
            let silence_decay = (-16.0 * dt).exp();
            for s in &mut self.smooth_wave {
                *s *= silence_decay;
                if s.abs() < 0.002 {
                    *s = 0.0;
                }
            }
        }

        // Fixed-rate scrolling history (#31b, #32, #44)
        self.running_peak = self.rms.max(self.running_peak - dt * 0.58);
        self.t_main += dt;
        while self.t_main >= 0.044 {
            self.t_main -= 0.044;
            push_shift(&mut self.scroll_mono, self.rms);
            push_shift(&mut self.scroll_peak, self.running_peak);
            push_shift(&mut self.scroll_l, self.rms_l);
            push_shift(&mut self.scroll_r, self.rms_r);
        }

        // Parallax scrolling lanes (#33 & #51): Treble 4x, Mid 2x, Bass 1x
        self.t_treble += dt;
        while self.t_treble >= 0.022 {
            self.t_treble -= 0.022;
            push_shift(&mut self.scroll_treble, self.dyn_treble);
        }
        self.t_mid += dt;
        while self.t_mid >= 0.044 {
            self.t_mid -= 0.044;
            push_shift(&mut self.scroll_mid, self.dyn_mid);
        }
        self.t_bass += dt;
        while self.t_bass >= 0.088 {
            self.t_bass -= 0.088;
            push_shift(&mut self.scroll_bass, self.dyn_bass);
        }

        // Probable track-change detection (raw linear RMS on live audio, dynamic RMS in demo mode)
        let track_level = live.map(|m| m.rms_l.max(m.rms_r)).unwrap_or(self.rms);
        self.track_changed = self.track_detector.step(dt, track_level);
    }

    pub(crate) fn snapshot(&self) -> AnalysisFrame {
        AnalysisFrame {
            time: self.time,
            bins: self.bins,
            bins_l: self.bins_l,
            bins_r: self.bins_r,
            peaks: self.peaks,
            peaks_l: self.peaks_l,
            peaks_r: self.peaks_r,
            wave_l: self.smooth_wave,
            rms: self.rms,
            rms_l: self.rms_l,
            rms_r: self.rms_r,
            bass: self.bass,
            mid: self.mid,
            treble: self.treble,
            beat: self.beat,
            beat_env: self.beat_env,
            beat_count: self.beat_count,
            beat_second_display: self.beat_sec_display.rem_euclid(60.0) as f32,
            woofer_pos_l: self.woofer_pos_l,
            woofer_pos_r: self.woofer_pos_r,
            shockwaves: self.shockwaves.clone(),
            osc_trail: self.osc_trail,
            scroll_mono: self.scroll_mono,
            scroll_peak: self.scroll_peak,
            scroll_l: self.scroll_l,
            scroll_r: self.scroll_r,
            scroll_bass: self.scroll_bass,
            scroll_mid: self.scroll_mid,
            scroll_treble: self.scroll_treble,
            scroll_main_frac: (self.t_main / 0.044).clamp(0.0, 0.999),
            scroll_bass_frac: (self.t_bass / 0.088).clamp(0.0, 0.999),
            scroll_mid_frac: (self.t_mid / 0.044).clamp(0.0, 0.999),
            scroll_treble_frac: (self.t_treble / 0.022).clamp(0.0, 0.999),
            track_changed: self.track_changed,
        }
    }
}

#[inline]
fn expand_dynamic(norm: f32, base: f32, gamma: f32) -> f32 {
    if norm <= 0.001 {
        return 0.0;
    }
    let denom = (1.0 - base).max(0.25);
    let stretched = ((norm - base) / denom).clamp(0.0, 1.0);
    let shaped = stretched.powf(gamma);
    (shaped * 0.90 + norm * 0.10).clamp(0.0, 1.0)
}

#[inline]
fn push_shift<const N: usize>(buf: &mut [f32; N], val: f32) {
    buf.copy_within(1..N, 0);
    buf[N - 1] = val;
}
