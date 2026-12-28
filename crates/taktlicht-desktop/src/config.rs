//! TOML user preferences persisted at `~/.config/taktlicht/config.toml`.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use taktlicht_dsp::GrooveKind;
use taktlicht_render::{DisplayMode, PaletteId, VisualizerId};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AppConfig {
    pub visualizer: VisualizerId,
    pub palette: PaletteId,
    pub display: DisplayMode,
    pub groove: GrooveKind,
    pub vu_bands: usize,
    pub auto_cycle_secs: u64,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            visualizer: VisualizerId::V00VerticalSquircleVu,
            palette: PaletteId::StudioGreen,
            display: DisplayMode::OledPure,
            groove: GrooveKind::House,
            vu_bands: 24,
            auto_cycle_secs: 0,
        }
    }
}

pub fn default_config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("taktlicht").join("config.toml"))
}

pub fn load_config(path: &Path) -> AppConfig {
    let Ok(text) = std::fs::read_to_string(path) else {
        return AppConfig::default();
    };
    toml::from_str(&text).unwrap_or_default()
}

pub fn save_config(path: &Path, cfg: &AppConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create config dir failed: {e}"))?;
    }
    let body = toml::to_string_pretty(cfg).map_err(|e| format!("serialize config failed: {e}"))?;
    std::fs::write(path, body).map_err(|e| format!("write config failed: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_round_trips_through_toml() {
        let cfg = AppConfig {
            visualizer: VisualizerId::V47AnalogBraunBeatClock,
            palette: PaletteId::Synthwave,
            display: DisplayMode::CrtPhosphor,
            groove: GrooveKind::Synthwave,
            vu_bands: 32,
            auto_cycle_secs: 45,
        };
        let toml_str = toml::to_string_pretty(&cfg).unwrap();
        let parsed: AppConfig = toml::from_str(&toml_str).unwrap();
        assert_eq!(parsed, cfg);
    }
}
