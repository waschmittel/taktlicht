//! 9 OLED-first semantic 6-token color schemes, completely independent of visualizers & display modes.

use serde::{Deserialize, Serialize};
use std::str::FromStr;

/// RGBA color in `[0.0, 1.0]` perceptual sRGB space.
pub type Rgba = [f32; 4];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum PaletteId {
    #[default]
    StudioGreen,
    Monochrome,
    WarmAmber,
    Synthwave,
    VfdCyanMint,
    P31Phosphor,
    CrimsonNight,
    NordicIce,
    SunsetHeat,
}

impl PaletteId {
    pub const ALL: [PaletteId; 9] = [
        Self::StudioGreen,
        Self::Monochrome,
        Self::WarmAmber,
        Self::Synthwave,
        Self::VfdCyanMint,
        Self::P31Phosphor,
        Self::CrimsonNight,
        Self::NordicIce,
        Self::SunsetHeat,
    ];

    /// Bitmask with all 9 color schemes enabled (`0x1FF`).
    pub const ALL_MASK: u32 = (1u32 << Self::ALL.len()) - 1;

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&p| p == self).unwrap_or(0)
    }

    pub fn bit(self) -> u32 {
        1u32 << self.index()
    }

    /// Clamps `mask` to valid palette bits; falls back to `ALL_MASK` if empty.
    pub const fn normalize_mask(mask: u32) -> u32 {
        let valid = mask & Self::ALL_MASK;
        if valid == 0 { Self::ALL_MASK } else { valid }
    }

    /// Builds a normalized bitmask from a list of enabled palettes (empty = all enabled).
    pub fn mask_from_list(list: &[PaletteId]) -> u32 {
        if list.is_empty() {
            return Self::ALL_MASK;
        }
        let mut mask = 0u32;
        for &id in list {
            mask |= id.bit();
        }
        Self::normalize_mask(mask)
    }

    /// Advances to the next enabled palette in `mask`, wrapping around `PaletteId::ALL`.
    pub fn next_in_mask(self, mask: u32) -> Self {
        let valid = Self::normalize_mask(mask);
        let start = self.index();
        for offset in 1..=Self::ALL.len() {
            let idx = (start + offset) % Self::ALL.len();
            if (valid & (1u32 << idx)) != 0 {
                return Self::ALL[idx];
            }
        }
        self
    }

    /// Steps backward to the previous enabled palette in `mask`, wrapping around `PaletteId::ALL`.
    pub fn prev_in_mask(self, mask: u32) -> Self {
        let valid = Self::normalize_mask(mask);
        let start = self.index();
        for offset in 1..=Self::ALL.len() {
            let idx = (start + Self::ALL.len() - offset) % Self::ALL.len();
            if (valid & (1u32 << idx)) != 0 {
                return Self::ALL[idx];
            }
        }
        self
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::StudioGreen => "studio",
            Self::Monochrome => "mono",
            Self::WarmAmber => "amber",
            Self::Synthwave => "synthwave",
            Self::VfdCyanMint => "vfd",
            Self::P31Phosphor => "p31",
            Self::CrimsonNight => "crimson",
            Self::NordicIce => "ice",
            Self::SunsetHeat => "sunset",
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::StudioGreen => "Studio Green",
            Self::Monochrome => "Monochrome",
            Self::WarmAmber => "Warm Amber",
            Self::Synthwave => "Synthwave",
            Self::VfdCyanMint => "VFD Cyan-Mint",
            Self::P31Phosphor => "P31 Phosphor",
            Self::CrimsonNight => "Crimson Night",
            Self::NordicIce => "Nordic Ice",
            Self::SunsetHeat => "Sunset Heat",
        }
    }

    pub fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|&p| p == self).unwrap_or(0);
        Self::ALL[(idx + 1) % Self::ALL.len()]
    }

    pub fn prev(self) -> Self {
        let idx = Self::ALL.iter().position(|&p| p == self).unwrap_or(0);
        Self::ALL[(idx + Self::ALL.len() - 1) % Self::ALL.len()]
    }

    pub const fn palette(self) -> Palette {
        match self {
            Self::StudioGreen => Palette {
                low: hex(0x1d, 0xb9, 0x54),
                mid: hex(0xea, 0xb3, 0x08),
                high: hex(0xef, 0x44, 0x44),
                secondary: hex(0x38, 0xbd, 0xf8),
                ink: hex(0xf8, 0xfa, 0xfc),
            },
            Self::Monochrome => Palette {
                low: hex(0x94, 0xa3, 0xb8),
                mid: hex(0xe2, 0xe8, 0xf0),
                high: hex(0xff, 0xff, 0xff),
                secondary: hex(0x64, 0x74, 0x8b),
                ink: hex(0xff, 0xff, 0xff),
            },
            Self::WarmAmber => Palette {
                low: hex(0xd9, 0x77, 0x06),
                mid: hex(0xf5, 0x9e, 0x0b),
                high: hex(0xfe, 0xf0, 0x8a),
                secondary: hex(0xb4, 0x53, 0x09),
                ink: hex(0xfd, 0xe6, 0x8a),
            },
            Self::Synthwave => Palette {
                low: hex(0x06, 0xb6, 0xd4),
                mid: hex(0xec, 0x48, 0x99),
                high: hex(0xfd, 0xe0, 0x47),
                secondary: hex(0xa8, 0x55, 0xf7),
                ink: hex(0xfd, 0xf2, 0xf8),
            },
            Self::VfdCyanMint => Palette {
                low: hex(0x2d, 0xd4, 0xbf),
                mid: hex(0x5e, 0xea, 0xd4),
                high: hex(0xfb, 0x71, 0x85),
                secondary: hex(0x38, 0xbd, 0xf8),
                ink: hex(0xcc, 0xfb, 0xf1),
            },
            Self::P31Phosphor => Palette {
                low: hex(0x16, 0xa3, 0x4a),
                mid: hex(0x4a, 0xde, 0x80),
                high: hex(0xdc, 0xfc, 0xe7),
                secondary: hex(0x22, 0xc5, 0x5e),
                ink: hex(0xbb, 0xf7, 0xd0),
            },
            Self::CrimsonNight => Palette {
                low: hex(0xb9, 0x1c, 0x1c),
                mid: hex(0xef, 0x44, 0x44),
                high: hex(0xfc, 0xa5, 0xa5),
                secondary: hex(0x99, 0x1b, 0x1b),
                ink: hex(0xfe, 0xca, 0xca),
            },
            Self::NordicIce => Palette {
                low: hex(0x02, 0x84, 0xc7),
                mid: hex(0x38, 0xbd, 0xf8),
                high: hex(0xe0, 0xf2, 0xfe),
                secondary: hex(0x81, 0x8c, 0xf8),
                ink: hex(0xf0, 0xf9, 0xff),
            },
            Self::SunsetHeat => Palette {
                low: hex(0x7c, 0x3a, 0xed),
                mid: hex(0xf9, 0x73, 0x16),
                high: hex(0xfd, 0xe0, 0x47),
                secondary: hex(0xec, 0x48, 0x99),
                ink: hex(0xff, 0xf7, 0xed),
            },
        }
    }
}

impl FromStr for PaletteId {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "studio" | "studio-green" | "green" => Ok(Self::StudioGreen),
            "mono" | "monochrome" | "white" | "gray" => Ok(Self::Monochrome),
            "amber" | "warm-amber" => Ok(Self::WarmAmber),
            "synth" | "synthwave" => Ok(Self::Synthwave),
            "vfd" | "vfd-cyan-mint" | "cyan" => Ok(Self::VfdCyanMint),
            "p31" | "p31-phosphor" | "phosphor" => Ok(Self::P31Phosphor),
            "crimson" | "crimson-night" | "red" => Ok(Self::CrimsonNight),
            "ice" | "nordic-ice" | "blue" => Ok(Self::NordicIce),
            "sunset" | "sunset-heat" => Ok(Self::SunsetHeat),
            other => Err(format!(
                "unknown palette '{other}' (expected studio, mono, amber, synthwave, vfd, p31, crimson, ice, or sunset)"
            )),
        }
    }
}

/// Resolved 6-token semantic palette consumed by all visualizers.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub low: Rgba,
    pub mid: Rgba,
    pub high: Rgba,
    pub secondary: Rgba,
    pub ink: Rgba,
}

impl Palette {
    /// Classic 24-segment studio VU color tiering (`0..16 low`, `16..21 mid`, `21..24 high`).
    #[inline]
    pub const fn vu_color(self, norm: f32) -> Rgba {
        if norm >= 21.0 / 24.0 {
            self.high
        } else if norm >= 16.0 / 24.0 {
            self.mid
        } else {
            self.low
        }
    }

    #[inline]
    pub const fn with_alpha(c: Rgba, alpha: f32) -> Rgba {
        [c[0], c[1], c[2], alpha]
    }
}

const fn hex(r: u8, g: u8, b: u8) -> Rgba {
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luma(c: Rgba) -> f32 {
        0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
    }

    #[test]
    fn all_palettes_round_trip_and_meet_oled_legibility() {
        for id in PaletteId::ALL {
            assert_eq!(id.as_str().parse::<PaletteId>().unwrap(), id);
            let p = id.palette();
            // Ink (clocks/hands) must stay clearly readable even after CRT scanline attenuation
            assert!(
                luma(p.ink) > 0.45,
                "{:?} ink luminance too dark for CRT/VFD: {}",
                id,
                luma(p.ink)
            );
            // Low, mid, and high must be strictly visible above #000000
            assert!(luma(p.low) > 0.08, "{:?} low too dark", id);
            assert!(luma(p.mid) > 0.18, "{:?} mid too dark", id);
            assert!(luma(p.high) > 0.20, "{:?} high too dark", id);
        }
    }

    #[test]
    fn palette_cycle_mask_steps_only_through_enabled_palettes() {
        let subset = [
            PaletteId::StudioGreen,
            PaletteId::Synthwave,
            PaletteId::NordicIce,
        ];
        let mask = PaletteId::mask_from_list(&subset);
        assert_eq!(mask.count_ones(), 3);
        assert_eq!(
            PaletteId::StudioGreen.next_in_mask(mask),
            PaletteId::Synthwave
        );
        assert_eq!(
            PaletteId::Synthwave.next_in_mask(mask),
            PaletteId::NordicIce
        );
        assert_eq!(
            PaletteId::NordicIce.next_in_mask(mask),
            PaletteId::StudioGreen
        );
        assert_eq!(
            PaletteId::StudioGreen.prev_in_mask(mask),
            PaletteId::NordicIce
        );
        // Empty mask falls back to all 9 palettes
        assert_eq!(PaletteId::mask_from_list(&[]), PaletteId::ALL_MASK);
        // Single-palette mask returns itself
        let single = PaletteId::WarmAmber.bit();
        assert_eq!(
            PaletteId::WarmAmber.next_in_mask(single),
            PaletteId::WarmAmber
        );
    }
}
