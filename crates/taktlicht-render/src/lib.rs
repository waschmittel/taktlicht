//! Cross-platform `wgpu` OLED visual engine: 25 visualizers, 9 palettes, 4 display emulations.

pub mod clock;
pub mod gpu;
pub mod palette;
pub mod primitives;
pub mod visualizers;

pub use gpu::GpuRenderer;
pub use palette::{Palette, PaletteId, Rgba};
pub use primitives::{DrawList, PrimitiveInstance};
pub use visualizers::{RenderContext, render_visualizer};

use serde::{Deserialize, Serialize};
use std::str::FromStr;

/// Local wall-clock hour & minute passed into Clock Visualizers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockTime {
    pub hour: u8,
    pub minute: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum DisplayMode {
    #[default]
    OledPure,
    Crt,
    CrtPhosphor,
    Vfd,
}

impl DisplayMode {
    pub const ALL: [DisplayMode; 4] = [Self::OledPure, Self::Crt, Self::CrtPhosphor, Self::Vfd];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::OledPure => "oled",
            Self::Crt => "crt",
            Self::CrtPhosphor => "crt-phosphor",
            Self::Vfd => "vfd",
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::OledPure => "OLED Pure",
            Self::Crt => "CRT",
            Self::CrtPhosphor => "CRT + Phosphor",
            Self::Vfd => "VFD",
        }
    }

    pub const fn shader_id(self) -> u32 {
        match self {
            Self::OledPure => 0,
            Self::Crt => 1,
            Self::CrtPhosphor => 2,
            Self::Vfd => 3,
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::OledPure => Self::Crt,
            Self::Crt => Self::CrtPhosphor,
            Self::CrtPhosphor => Self::Vfd,
            Self::Vfd => Self::OledPure,
        }
    }
}

impl FromStr for DisplayMode {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "oled" | "oled-pure" | "pure" => Ok(Self::OledPure),
            "crt" => Ok(Self::Crt),
            "crt-phosphor" | "crt+phosphor" | "phosphor" => Ok(Self::CrtPhosphor),
            "vfd" => Ok(Self::Vfd),
            other => Err(format!(
                "unknown display mode '{other}' (expected oled, crt, crt-phosphor, or vfd)"
            )),
        }
    }
}

/// All 25 locked Taktlicht visualizers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum VisualizerId {
    #[default]
    #[serde(rename = "00")]
    V00VerticalSquircleVu,
    #[serde(rename = "01")]
    V01FloatingPeakDots,
    #[serde(rename = "02")]
    V02StereoMirrorSpectrum,
    #[serde(rename = "04")]
    V04SquircleMatrixScope,
    #[serde(rename = "07")]
    V07HairlineNeedleForest,
    #[serde(rename = "08")]
    V08ThickConcentricRings,
    #[serde(rename = "11")]
    V11StereoMultibandPillars,
    #[serde(rename = "22")]
    V22AuroraCurtains,
    #[serde(rename = "30")]
    V30AmbientClockHalo,
    #[serde(rename = "31b")]
    V31bScrollingThickVu,
    #[serde(rename = "32")]
    V32StereoScrollingLines,
    #[serde(rename = "33")]
    V33Parallax3BandLines,
    #[serde(rename = "36")]
    V36BeatShockwaveGrid,
    #[serde(rename = "37")]
    V37BeatHorizonPulse,
    #[serde(rename = "38")]
    V38PerimeterFrameClock,
    #[serde(rename = "39")]
    V39SpectralBeatWoofers,
    #[serde(rename = "42")]
    V42BassCorePolarCrown,
    #[serde(rename = "44")]
    V44BeatClockHiresVu,
    #[serde(rename = "45")]
    V45SquircleVuFloatingClock,
    #[serde(rename = "46")]
    V46SquircleMatrixClock,
    #[serde(rename = "47")]
    V47AnalogBraunBeatClock,
    #[serde(rename = "49")]
    V49HorizonMirrorClock,
    #[serde(rename = "50")]
    V50StereoPillarsClock,
    #[serde(rename = "51")]
    V51CornerClockParallax,
    #[serde(rename = "52")]
    V52AuroraCurtainClock,
}

impl VisualizerId {
    pub const ALL: [VisualizerId; 25] = [
        Self::V00VerticalSquircleVu,
        Self::V01FloatingPeakDots,
        Self::V02StereoMirrorSpectrum,
        Self::V04SquircleMatrixScope,
        Self::V07HairlineNeedleForest,
        Self::V08ThickConcentricRings,
        Self::V11StereoMultibandPillars,
        Self::V22AuroraCurtains,
        Self::V31bScrollingThickVu,
        Self::V32StereoScrollingLines,
        Self::V33Parallax3BandLines,
        Self::V36BeatShockwaveGrid,
        Self::V37BeatHorizonPulse,
        Self::V39SpectralBeatWoofers,
        Self::V42BassCorePolarCrown,
        Self::V30AmbientClockHalo,
        Self::V38PerimeterFrameClock,
        Self::V44BeatClockHiresVu,
        Self::V45SquircleVuFloatingClock,
        Self::V46SquircleMatrixClock,
        Self::V47AnalogBraunBeatClock,
        Self::V49HorizonMirrorClock,
        Self::V50StereoPillarsClock,
        Self::V51CornerClockParallax,
        Self::V52AuroraCurtainClock,
    ];

    pub const fn code(self) -> &'static str {
        match self {
            Self::V00VerticalSquircleVu => "00",
            Self::V01FloatingPeakDots => "01",
            Self::V02StereoMirrorSpectrum => "02",
            Self::V04SquircleMatrixScope => "04",
            Self::V07HairlineNeedleForest => "07",
            Self::V08ThickConcentricRings => "08",
            Self::V11StereoMultibandPillars => "11",
            Self::V22AuroraCurtains => "22",
            Self::V30AmbientClockHalo => "30",
            Self::V31bScrollingThickVu => "31b",
            Self::V32StereoScrollingLines => "32",
            Self::V33Parallax3BandLines => "33",
            Self::V36BeatShockwaveGrid => "36",
            Self::V37BeatHorizonPulse => "37",
            Self::V38PerimeterFrameClock => "38",
            Self::V39SpectralBeatWoofers => "39",
            Self::V42BassCorePolarCrown => "42",
            Self::V44BeatClockHiresVu => "44",
            Self::V45SquircleVuFloatingClock => "45",
            Self::V46SquircleMatrixClock => "46",
            Self::V47AnalogBraunBeatClock => "47",
            Self::V49HorizonMirrorClock => "49",
            Self::V50StereoPillarsClock => "50",
            Self::V51CornerClockParallax => "51",
            Self::V52AuroraCurtainClock => "52",
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::V00VerticalSquircleVu => "Vertical Squircle Spectrum VU",
            Self::V01FloatingPeakDots => "Floating Peak Dots",
            Self::V02StereoMirrorSpectrum => "Mirror Spectrum",
            Self::V04SquircleMatrixScope => "Squircle Matrix Oscilloscope",
            Self::V07HairlineNeedleForest => "Hairline Needle Forest",
            Self::V08ThickConcentricRings => "Thick Breathing Concentric Rings",
            Self::V11StereoMultibandPillars => "Stereo Multi-Band Pillars",
            Self::V22AuroraCurtains => "Aurora Vertical Curtains",
            Self::V30AmbientClockHalo => "Ambient Clock + Audio Halo",
            Self::V31bScrollingThickVu => "Scrolling Thick-Line VU Tape",
            Self::V32StereoScrollingLines => "Stereo Scrolling Line Ribbon",
            Self::V33Parallax3BandLines => "Parallax 3-Band Scrolling Lines",
            Self::V36BeatShockwaveGrid => "Beat-Shockwave Squircle Grid",
            Self::V37BeatHorizonPulse => "Beat Horizon Pulse Bar",
            Self::V38PerimeterFrameClock => "Perimeter Frame + Clock",
            Self::V39SpectralBeatWoofers => "Dynamic Spectral Beat Woofers",
            Self::V42BassCorePolarCrown => "Bass-Core Ring + Polar Tick Crown",
            Self::V44BeatClockHiresVu => "Beat Clock + Hi-Res Scrolling VU",
            Self::V45SquircleVuFloatingClock => "Squircle VU + Floating Minimal Clock",
            Self::V46SquircleMatrixClock => "Squircle-Matrix Beat Clock",
            Self::V47AnalogBraunBeatClock => "Analog Braun Hands + Beat Second & Peaks",
            Self::V49HorizonMirrorClock => "Horizon Mirror Clock",
            Self::V50StereoPillarsClock => "Stereo Pillars Flanking Clock",
            Self::V51CornerClockParallax => "Corner Clock + Parallax Scroll",
            Self::V52AuroraCurtainClock => "Aurora Curtain Clock",
        }
    }

    pub const fn category(self) -> &'static str {
        match self {
            Self::V00VerticalSquircleVu
            | Self::V01FloatingPeakDots
            | Self::V02StereoMirrorSpectrum
            | Self::V04SquircleMatrixScope
            | Self::V07HairlineNeedleForest
            | Self::V11StereoMultibandPillars
            | Self::V22AuroraCurtains => "Core & Spectrum",
            Self::V31bScrollingThickVu
            | Self::V32StereoScrollingLines
            | Self::V33Parallax3BandLines => "Scrolling VU",
            Self::V08ThickConcentricRings
            | Self::V36BeatShockwaveGrid
            | Self::V37BeatHorizonPulse
            | Self::V39SpectralBeatWoofers
            | Self::V42BassCorePolarCrown => "Beat & Motion",
            Self::V30AmbientClockHalo
            | Self::V38PerimeterFrameClock
            | Self::V44BeatClockHiresVu
            | Self::V45SquircleVuFloatingClock
            | Self::V46SquircleMatrixClock
            | Self::V47AnalogBraunBeatClock
            | Self::V49HorizonMirrorClock
            | Self::V50StereoPillarsClock
            | Self::V51CornerClockParallax
            | Self::V52AuroraCurtainClock => "Clock Visualizations",
        }
    }

    pub fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|&v| v == self).unwrap_or(0);
        Self::ALL[(idx + 1) % Self::ALL.len()]
    }

    pub fn prev(self) -> Self {
        let idx = Self::ALL.iter().position(|&v| v == self).unwrap_or(0);
        Self::ALL[(idx + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

impl FromStr for VisualizerId {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let norm = s.trim().trim_start_matches('#').to_ascii_lowercase();
        for id in Self::ALL {
            if id.code() == norm {
                return Ok(id);
            }
        }
        Err(format!(
            "unknown visualizer '{s}' (run `--list` to see all 25 codes)"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visualizer_and_display_ids_round_trip() {
        assert_eq!(VisualizerId::ALL.len(), 25);
        for id in VisualizerId::ALL {
            assert_eq!(id.code().parse::<VisualizerId>().unwrap(), id);
            assert_eq!(
                format!("#{}", id.code()).parse::<VisualizerId>().unwrap(),
                id
            );
        }
        for mode in DisplayMode::ALL {
            assert_eq!(mode.as_str().parse::<DisplayMode>().unwrap(), mode);
        }
    }
}
