//! Built-in musical synthetic groove generator for `--demo` mode and live-audio fallback.

use crate::{N_BINS, N_WAVE};
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum GrooveKind {
    #[default]
    House,
    Jazz,
    Synthwave,
    Ambient,
}

impl GrooveKind {
    pub const ALL: [GrooveKind; 4] = [
        GrooveKind::House,
        GrooveKind::Jazz,
        GrooveKind::Synthwave,
        GrooveKind::Ambient,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::House => "house",
            Self::Jazz => "jazz",
            Self::Synthwave => "synth",
            Self::Ambient => "ambient",
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::House => "Deep House",
            Self::Jazz => "Lo-Fi Jazz",
            Self::Synthwave => "Synthwave",
            Self::Ambient => "Ambient",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::House => Self::Jazz,
            Self::Jazz => Self::Synthwave,
            Self::Synthwave => Self::Ambient,
            Self::Ambient => Self::House,
        }
    }
}

impl FromStr for GrooveKind {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "house" | "deep-house" => Ok(Self::House),
            "jazz" | "lofi" | "lo-fi" => Ok(Self::Jazz),
            "synth" | "synthwave" => Ok(Self::Synthwave),
            "ambient" => Ok(Self::Ambient),
            other => Err(format!(
                "unknown groove '{other}' (expected house, jazz, synth, or ambient)"
            )),
        }
    }
}

pub(crate) struct SynthSample {
    pub target_l: [f32; N_BINS],
    pub target_r: [f32; N_BINS],
    pub wave_l: [f32; N_WAVE],
    pub beat_pulse: f32,
    pub beat_index: i64,
}

pub(crate) fn evaluate_groove(t: f32, groove: GrooveKind) -> SynthSample {
    let mut target = [0.0_f32; N_BINS];
    let (beat_pulse, beat_index) = match groove {
        GrooveKind::House => {
            let beat = (t * 122.0) / 60.0;
            let kick = (-(beat.rem_euclid(1.0) * 7.2)).exp();
            let off_hat = (-((beat + 0.5).rem_euclid(1.0) * 14.0)).exp();
            let clap = (-((beat + 1.0).rem_euclid(2.0) * 10.0)).exp();
            let chord = (-(beat.rem_euclid(2.0) * 2.2)).exp()
                * (0.65 + 0.35 * ((beat * 0.25) * PI * 0.5).sin());
            for (i, slot) in target.iter_mut().enumerate() {
                let f = i as f32 / (N_BINS as f32 - 1.0);
                let sub = gauss(f, 0.08, 0.10) * kick * 0.97;
                let bass = gauss(f, 0.22, 0.13)
                    * (0.42 + 0.48 * (t * 4.2 + i as f32 * 0.25).sin())
                    * (0.48 + 0.52 * kick);
                let mid = gauss(f, 0.48, 0.19)
                    * chord
                    * (0.62 + 0.38 * (t * 2.6 + i as f32 * 0.45).sin());
                let perc = gauss(f, 0.68, 0.13) * clap * 0.78;
                let air = gauss(f, 0.88, 0.12)
                    * off_hat
                    * (0.62 + 0.32 * (t * 17.0 + i as f32 * 1.4).sin());
                let micro = 0.04 * (t * 9.3 + i as f32).sin().abs();
                *slot = (sub + bass + mid + perc + air + micro).clamp(0.0, 1.0);
            }
            (kick, beat.floor() as i64)
        }
        GrooveKind::Jazz => {
            let beat = (t * 86.0) / 60.0;
            let walk = (-(beat.rem_euclid(1.0) * 3.8)).exp();
            let brush = (-((beat * 2.0).rem_euclid(1.0) * 9.0)).exp() * 0.55;
            let rhodes = 0.55 + 0.45 * (t * 1.45).sin();
            for (i, slot) in target.iter_mut().enumerate() {
                let f = i as f32 / (N_BINS as f32 - 1.0);
                let upright = gauss(f, 0.14, 0.11) * walk * 0.80;
                let keys = gauss(f, 0.42, 0.22)
                    * rhodes
                    * (0.55 + 0.45 * (t * 2.1 + i as f32 * 0.35).sin())
                    * 0.70;
                let horn = gauss(f, 0.60, 0.13)
                    * (t * 1.15 - 0.5).sin().max(0.0)
                    * (0.55 + 0.45 * (t * 3.4 + i as f32 * 0.5).cos())
                    * 0.65;
                let ride = gauss(f, 0.85, 0.14)
                    * brush
                    * (0.55 + 0.45 * (t * 13.0 + i as f32 * 1.2).sin());
                *slot = (upright + keys + horn + ride).clamp(0.0, 1.0);
            }
            (walk * 0.82, beat.floor() as i64)
        }
        GrooveKind::Synthwave => {
            let beat = (t * 108.0) / 60.0;
            let kick = (-(beat.rem_euclid(1.0) * 6.5)).exp();
            let snare = (-((beat + 1.0).rem_euclid(2.0) * 5.2)).exp();
            let arp_idx = ((beat * 4.0).floor() as i64).rem_euclid(8) as f32;
            let arp_pos = 0.30 + (arp_idx / 7.0) * 0.46;
            for (i, slot) in target.iter_mut().enumerate() {
                let f = i as f32 / (N_BINS as f32 - 1.0);
                let sub = gauss(f, 0.09, 0.09) * (0.35 + 0.65 * kick);
                let arp = gauss(f, arp_pos, 0.07) * 0.92;
                let gate_snare = gauss(f, 0.56, 0.22) * snare * 0.78;
                let shimmer =
                    gauss(f, 0.89, 0.10) * (0.32 + 0.42 * (t * 11.0 + i as f32 * 0.8).sin().abs());
                *slot = (sub + arp + gate_snare + shimmer).clamp(0.0, 1.0);
            }
            (kick, beat.floor() as i64)
        }
        GrooveKind::Ambient => {
            let swell1 = (0.5 + 0.5 * (t * 0.55).sin()).powf(2.2);
            let swell2 = (0.5 + 0.5 * (t * 0.37 + 1.8).sin()).powf(2.0);
            let bell_pulse = (t * 0.9).sin().max(0.0).powi(8) * 0.85;
            let c1 = 0.22 + 0.18 * (t * 0.29).sin();
            let c2 = 0.58 + 0.20 * (t * 0.23).cos();
            for (i, slot) in target.iter_mut().enumerate() {
                let f = i as f32 / (N_BINS as f32 - 1.0);
                let pad1 = gauss(f, c1, 0.15) * swell1 * 0.72;
                let pad2 = gauss(f, c2, 0.17) * swell2 * 0.62;
                let bell = gauss(f, 0.80, 0.055) * bell_pulse * 0.82;
                *slot = (pad1 + pad2 + bell).clamp(0.0, 1.0);
            }
            (bell_pulse, (t * 0.45).floor() as i64)
        }
    };

    let mut target_l = [0.0_f32; N_BINS];
    let mut target_r = [0.0_f32; N_BINS];
    let mut bass_sum = 0.0_f32;
    let mut mid_sum = 0.0_f32;
    let mut treble_sum = 0.0_f32;
    for i in 0..N_BINS {
        let pan =
            0.22 * (t * 1.7 + i as f32 * 0.28).sin() * (0.3 + 0.7 * (i as f32 / N_BINS as f32));
        target_l[i] = (target[i] * (1.0 - pan)).clamp(0.0, 1.0);
        target_r[i] = (target[i] * (1.0 + pan)).clamp(0.0, 1.0);
        if i < 16 {
            bass_sum += target[i];
        } else if i < 42 {
            mid_sum += target[i];
        } else {
            treble_sum += target[i];
        }
    }

    let bass = bass_sum / 16.0;
    let mid = mid_sum / 26.0;
    let treble = treble_sum / 22.0;

    let mut wave_l = [0.0_f32; N_WAVE];
    let f1 = 2.0 + (bass * 2.0).floor();
    let f2 = 5.0 + mid * 4.0;
    let f3 = 12.0 + treble * 8.0;
    for (i, slot) in wave_l.iter_mut().enumerate() {
        let u = (i as f32 / N_WAVE as f32) * 2.0 * PI;
        *slot = ((u * f1 + t * 7.5).sin() * bass * 0.68
            + (u * f2 - t * 11.2 + 0.7).sin() * mid * 0.46
            + (u * f3 + t * 23.0).sin() * treble * 0.26)
            .clamp(-1.0, 1.0);
    }

    SynthSample {
        target_l,
        target_r,
        wave_l,
        beat_pulse,
        beat_index,
    }
}

#[inline]
fn gauss(x: f32, center: f32, width: f32) -> f32 {
    let d = (x - center) / width;
    (-(d * d)).exp()
}
