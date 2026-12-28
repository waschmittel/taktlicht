//! Refresh-rate-independent probable track-change detector based on inter-track silence gaps.
//!
//! A probable track change fires once (for a single frame) when:
//! 1. Active audio (`level >= ACTIVE_THRESHOLD`) has played for at least `MIN_PLAY_SECS`,
//! 2. Audio then drops to silence / near-silence (`level <= SILENCE_THRESHOLD`) continuously for at
//!    least `MIN_SILENCE_SECS`, and
//! 3. Audio resumes above `ACTIVE_THRESHOLD` for at least `RESUME_CONFIRM_SECS` (filtering brief
//!    clicks/pops during silence).

const ACTIVE_THRESHOLD: f32 = 0.015;
const SILENCE_THRESHOLD: f32 = 0.005;
const MIN_PLAY_SECS: f32 = 6.0;
const MIN_SILENCE_SECS: f32 = 1.2;
const RESUME_CONFIRM_SECS: f32 = 0.15;

#[derive(Debug, Clone, Copy, PartialEq)]
enum State {
    Playing { active_secs: f32, silence_secs: f32 },
    GapDetected { resume_secs: f32 },
}

#[derive(Debug, Clone)]
pub(crate) struct TrackChangeDetector {
    state: State,
}

impl TrackChangeDetector {
    pub(crate) fn new() -> Self {
        Self {
            state: State::Playing {
                active_secs: 0.0,
                silence_secs: 0.0,
            },
        }
    }

    /// Advances the detector by `dt` seconds with the current linear audio level (`0.0..=1.0`).
    /// Returns `true` on the single frame a probable new track begins after a silence gap.
    pub(crate) fn step(&mut self, dt: f32, level: f32) -> bool {
        let dt = dt.clamp(0.0, 0.05);
        if dt <= 0.0 {
            return false;
        }
        let level = if level.is_finite() {
            level.max(0.0)
        } else {
            0.0
        };

        match &mut self.state {
            State::Playing {
                active_secs,
                silence_secs,
            } => {
                if level >= ACTIVE_THRESHOLD {
                    *active_secs = (*active_secs + dt).min(MIN_PLAY_SECS + 1.0);
                    *silence_secs = 0.0;
                } else if level <= SILENCE_THRESHOLD {
                    *silence_secs += dt;
                    if *silence_secs >= MIN_SILENCE_SECS {
                        if *active_secs >= MIN_PLAY_SECS {
                            self.state = State::GapDetected { resume_secs: 0.0 };
                        } else {
                            *active_secs = 0.0;
                            *silence_secs = 0.0;
                        }
                    }
                }
                false
            }
            State::GapDetected { resume_secs } => {
                if level >= ACTIVE_THRESHOLD {
                    *resume_secs += dt;
                    if *resume_secs >= RESUME_CONFIRM_SECS {
                        let carried = *resume_secs;
                        self.state = State::Playing {
                            active_secs: carried,
                            silence_secs: 0.0,
                        };
                        return true;
                    }
                } else if level <= SILENCE_THRESHOLD {
                    *resume_secs = 0.0;
                }
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_for(det: &mut TrackChangeDetector, secs: f32, dt: f32, level: f32) -> usize {
        let steps = (secs / dt).round() as usize;
        let mut triggers = 0;
        for _ in 0..steps {
            if det.step(dt, level) {
                triggers += 1;
            }
        }
        triggers
    }

    #[test]
    fn fires_once_after_playback_silence_gap_and_resume() {
        let mut det = TrackChangeDetector::new();
        // Initial silence -> first track starts: must NOT trigger
        assert_eq!(run_for(&mut det, 3.0, 1.0 / 60.0, 0.0), 0);
        assert_eq!(run_for(&mut det, 8.0, 1.0 / 60.0, 0.18), 0);
        // Short 0.6s dramatic rest mid-song -> resumes: must NOT trigger
        assert_eq!(run_for(&mut det, 0.6, 1.0 / 60.0, 0.0), 0);
        assert_eq!(run_for(&mut det, 2.0, 1.0 / 60.0, 0.18), 0);
        // True inter-track silence (1.5s) -> click pop (50ms) -> more silence -> next track starts
        assert_eq!(run_for(&mut det, 1.5, 1.0 / 60.0, 0.001), 0);
        assert_eq!(run_for(&mut det, 0.05, 1.0 / 60.0, 0.25), 0);
        assert_eq!(run_for(&mut det, 0.4, 1.0 / 60.0, 0.0), 0);
        assert_eq!(run_for(&mut det, 1.0, 1.0 / 60.0, 0.20), 1);
        // Immediate second gap before MIN_PLAY_SECS must NOT double-trigger
        assert_eq!(run_for(&mut det, 1.5, 1.0 / 60.0, 0.0), 0);
        assert_eq!(run_for(&mut det, 1.0, 1.0 / 60.0, 0.20), 0);
    }

    #[test]
    fn behaves_identically_at_60hz_and_120hz() {
        for dt in [1.0 / 60.0, 1.0 / 120.0] {
            let mut det = TrackChangeDetector::new();
            assert_eq!(run_for(&mut det, 7.0, dt, 0.15), 0);
            assert_eq!(run_for(&mut det, 1.4, dt, 0.0), 0);
            assert_eq!(run_for(&mut det, 0.5, dt, 0.15), 1);
        }
    }
}
