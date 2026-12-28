//! TOML user preferences persisted in the OS config directory (`config.toml`).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;
use taktlicht_render::{DisplayMode, PaletteId, VisualizerId};

/// Maximum configurable auto-cycle interval (24 hours in minutes).
pub const MAX_AUTO_CYCLE_MINUTES: u32 = 1440;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AutoCycleMode {
    #[default]
    Off,
    Timer,
    TrackChange,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AppConfig {
    pub visualizer: VisualizerId,
    pub palette: PaletteId,
    pub display: DisplayMode,
    pub vu_bands: usize,
    /// Auto-cycle trigger mode (`off`, `timer`, or `track-change`).
    pub auto_cycle_mode: AutoCycleMode,
    /// Auto-cycle timer interval in minutes (`0` when `Off`).
    pub auto_cycle_minutes: u32,
    /// Legacy seconds field read only for migrating older `config.toml` files; never written.
    #[serde(skip_serializing, default)]
    pub auto_cycle_secs: Option<u64>,
    /// Visualizers included when auto-cycling. Empty list means all 25 visualizers are enabled.
    pub enabled_visualizers: Vec<VisualizerId>,
    /// When `true`, auto-cycling a visualizer also advances the active color scheme.
    pub cycle_palettes_with_visualizer: bool,
    /// Color schemes included when palette cycling is enabled. Empty list means all 9 schemes are enabled.
    pub enabled_palettes: Vec<PaletteId>,
    /// When `true`, displays the Horizon Baseline Strip with live OS track metadata & squircle cover matrix.
    pub show_now_playing: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            visualizer: VisualizerId::V00VerticalSquircleVu,
            palette: PaletteId::StudioGreen,
            display: DisplayMode::OledPure,
            vu_bands: 24,
            auto_cycle_mode: AutoCycleMode::Off,
            auto_cycle_minutes: 0,
            auto_cycle_secs: None,
            enabled_visualizers: Vec::new(),
            cycle_palettes_with_visualizer: false,
            enabled_palettes: Vec::new(),
            show_now_playing: true,
        }
    }
}

impl AppConfig {
    /// Normalizes loaded configuration (clamps ranges, migrates legacy `auto_cycle_secs` / `auto_cycle_minutes`).
    pub fn normalize(&mut self) {
        self.vu_bands = self.vu_bands.clamp(8, 48);
        if self.auto_cycle_minutes == 0
            && let Some(legacy_secs) = self.auto_cycle_secs.take()
            && legacy_secs > 0
        {
            self.auto_cycle_minutes = legacy_secs
                .div_ceil(60)
                .clamp(1, MAX_AUTO_CYCLE_MINUTES as u64)
                as u32;
        }
        self.auto_cycle_minutes = self.auto_cycle_minutes.min(MAX_AUTO_CYCLE_MINUTES);
        self.auto_cycle_secs = None;
        match self.auto_cycle_mode {
            AutoCycleMode::Off if self.auto_cycle_minutes > 0 => {
                // Migrate pre-`auto_cycle_mode` configs that only specified `auto_cycle_minutes > 0`.
                self.auto_cycle_mode = AutoCycleMode::Timer;
            }
            AutoCycleMode::Timer if self.auto_cycle_minutes == 0 => {
                self.auto_cycle_mode = AutoCycleMode::Off;
            }
            _ => {}
        }
        self.set_cycle_mask(self.cycle_mask());
        self.set_palette_cycle_mask(self.palette_cycle_mask());
    }

    pub fn auto_cycle_duration(&self) -> Option<Duration> {
        if self.auto_cycle_mode == AutoCycleMode::Timer && self.auto_cycle_minutes > 0 {
            Some(Duration::from_secs(u64::from(self.auto_cycle_minutes) * 60))
        } else {
            None
        }
    }

    pub fn auto_cycle_on_track_change(&self) -> bool {
        self.auto_cycle_mode == AutoCycleMode::TrackChange
    }

    pub fn cycle_mask(&self) -> u32 {
        VisualizerId::mask_from_list(&self.enabled_visualizers)
    }

    pub fn enabled_count(&self) -> usize {
        self.cycle_mask().count_ones() as usize
    }

    pub fn is_visualizer_enabled(&self, id: VisualizerId) -> bool {
        (self.cycle_mask() & id.bit()) != 0
    }

    /// Replaces the cycle selection from a normalized bitmask.
    /// Stores an empty `Vec` when all 25 visualizers are enabled to keep `config.toml` clean.
    pub fn set_cycle_mask(&mut self, mask: u32) {
        let valid = VisualizerId::normalize_mask(mask);
        if valid == VisualizerId::ALL_MASK {
            self.enabled_visualizers.clear();
        } else {
            self.enabled_visualizers = VisualizerId::ALL
                .into_iter()
                .filter(|v| (valid & v.bit()) != 0)
                .collect();
        }
    }

    /// Toggles one visualizer in the cycle list, keeping at least one visualizer enabled.
    pub fn set_visualizer_enabled(&mut self, id: VisualizerId, enabled: bool) {
        let mut mask = self.cycle_mask();
        if enabled {
            mask |= id.bit();
        } else {
            let candidate = mask & !id.bit();
            if candidate != 0 {
                mask = candidate;
            }
        }
        self.set_cycle_mask(mask);
    }

    pub fn palette_cycle_mask(&self) -> u32 {
        PaletteId::mask_from_list(&self.enabled_palettes)
    }

    pub fn enabled_palette_count(&self) -> usize {
        self.palette_cycle_mask().count_ones() as usize
    }

    pub fn is_palette_enabled(&self, id: PaletteId) -> bool {
        (self.palette_cycle_mask() & id.bit()) != 0
    }

    /// Replaces the palette cycle selection from a normalized bitmask.
    /// Stores an empty `Vec` when all 9 palettes are enabled to keep `config.toml` clean.
    pub fn set_palette_cycle_mask(&mut self, mask: u32) {
        let valid = PaletteId::normalize_mask(mask);
        if valid == PaletteId::ALL_MASK {
            self.enabled_palettes.clear();
        } else {
            self.enabled_palettes = PaletteId::ALL
                .into_iter()
                .filter(|p| (valid & p.bit()) != 0)
                .collect();
        }
    }

    /// Toggles one color scheme in the cycle list, keeping at least one scheme enabled.
    pub fn set_palette_enabled(&mut self, id: PaletteId, enabled: bool) {
        let mut mask = self.palette_cycle_mask();
        if enabled {
            mask |= id.bit();
        } else {
            let candidate = mask & !id.bit();
            if candidate != 0 {
                mask = candidate;
            }
        }
        self.set_palette_cycle_mask(mask);
    }
}

pub fn default_config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("taktlicht").join("config.toml"))
}

pub fn load_config(path: &Path) -> AppConfig {
    let Ok(text) = std::fs::read_to_string(path) else {
        return AppConfig::default();
    };
    let mut cfg: AppConfig = toml::from_str(&text).unwrap_or_default();
    cfg.normalize();
    cfg
}

pub fn save_config(path: &Path, cfg: &AppConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create config dir failed: {e}"))?;
    }
    let mut clean = cfg.clone();
    clean.normalize();
    let body =
        toml::to_string_pretty(&clean).map_err(|e| format!("serialize config failed: {e}"))?;
    std::fs::write(path, body).map_err(|e| format!("write config failed: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_round_trips_through_toml() {
        let mut cfg = AppConfig {
            visualizer: VisualizerId::V47AnalogBraunBeatClock,
            palette: PaletteId::Synthwave,
            display: DisplayMode::CrtPhosphor,
            vu_bands: 32,
            auto_cycle_mode: AutoCycleMode::Timer,
            auto_cycle_minutes: 5,
            auto_cycle_secs: None,
            enabled_visualizers: vec![
                VisualizerId::V00VerticalSquircleVu,
                VisualizerId::V47AnalogBraunBeatClock,
            ],
            cycle_palettes_with_visualizer: true,
            enabled_palettes: vec![PaletteId::StudioGreen, PaletteId::Synthwave],
            show_now_playing: false,
        };
        cfg.normalize();
        let toml_str = toml::to_string_pretty(&cfg).unwrap();
        assert!(!toml_str.contains("auto_cycle_secs"));
        let mut parsed: AppConfig = toml::from_str(&toml_str).unwrap();
        parsed.normalize();
        assert_eq!(parsed, cfg);
        assert_eq!(parsed.auto_cycle_duration(), Some(Duration::from_secs(300)));
        assert_eq!(parsed.enabled_count(), 2);
        assert!(parsed.is_visualizer_enabled(VisualizerId::V47AnalogBraunBeatClock));
        assert!(!parsed.is_visualizer_enabled(VisualizerId::V01FloatingPeakDots));
    }

    #[test]
    fn legacy_auto_cycle_secs_migrates_to_minutes() {
        let mut parsed: AppConfig = toml::from_str("auto_cycle_secs = 90\n").unwrap();
        parsed.normalize();
        assert_eq!(parsed.auto_cycle_mode, AutoCycleMode::Timer);
        assert_eq!(parsed.auto_cycle_minutes, 2);
        assert_eq!(parsed.auto_cycle_secs, None);
    }

    #[test]
    fn track_change_mode_round_trips_and_disables_timer() {
        let mut cfg = AppConfig {
            auto_cycle_mode: AutoCycleMode::TrackChange,
            auto_cycle_minutes: 5,
            ..Default::default()
        };
        cfg.normalize();
        let toml_str = toml::to_string_pretty(&cfg).unwrap();
        assert!(toml_str.contains("auto_cycle_mode = \"track-change\""));
        let mut parsed: AppConfig = toml::from_str(&toml_str).unwrap();
        parsed.normalize();
        assert_eq!(parsed.auto_cycle_mode, AutoCycleMode::TrackChange);
        assert!(parsed.auto_cycle_on_track_change());
        assert_eq!(parsed.auto_cycle_duration(), None);
    }

    #[test]
    fn toggle_visualizer_never_empties_cycle_mask() {
        let mut cfg = AppConfig::default();
        cfg.set_cycle_mask(VisualizerId::V30AmbientClockHalo.bit());
        assert_eq!(cfg.enabled_count(), 1);
        // Attempt to disable the sole remaining visualizer must be ignored
        cfg.set_visualizer_enabled(VisualizerId::V30AmbientClockHalo, false);
        assert_eq!(cfg.enabled_count(), 1);
        assert!(cfg.is_visualizer_enabled(VisualizerId::V30AmbientClockHalo));
    }

    #[test]
    fn toggle_palette_never_empties_palette_cycle_mask() {
        let mut cfg = AppConfig::default();
        cfg.set_palette_cycle_mask(PaletteId::Synthwave.bit());
        assert_eq!(cfg.enabled_palette_count(), 1);
        cfg.set_palette_enabled(PaletteId::Synthwave, false);
        assert_eq!(cfg.enabled_palette_count(), 1);
        assert!(cfg.is_palette_enabled(PaletteId::Synthwave));
    }
}
