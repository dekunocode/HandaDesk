//! Persistent local application settings stored at `%APPDATA%\HandaDesk\settings.json`.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::app_meta::APP_DATA_DIR_NAME;
use crate::i18n::Language;
use crate::ui::theme::ThemeMode;

pub const MIN_WINDOW_WIDTH: f32 = 980.0;
pub const MIN_WINDOW_HEIGHT: f32 = 620.0;
pub const DEFAULT_WINDOW_WIDTH: f32 = 1280.0;
pub const DEFAULT_WINDOW_HEIGHT: f32 = 760.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ActiveTool {
    #[default]
    DividerLed,
    RcLcFilter,
    PcbTrace,
    OpAmp,
    ESeries,
    BomMatcher,
    InventoryDb,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StoredWindowBounds {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub theme: ThemeMode,
    pub language: Language,
    pub active_tool: ActiveTool,
    pub bom_board_qty: u32,
    pub auto_check_updates: bool,
    pub last_update_check_epoch: u64,
    pub window_bounds: Option<StoredWindowBounds>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dark,
            language: Language::Ja,
            active_tool: ActiveTool::DividerLed,
            bom_board_qty: 1,
            auto_check_updates: true,
            last_update_check_epoch: 0,
            window_bounds: None,
        }
    }
}

pub fn settings_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .filter(|v| !v.is_empty())
        .map(|p| PathBuf::from(p).join(APP_DATA_DIR_NAME))
}

pub fn settings_file_path() -> Option<PathBuf> {
    settings_dir().map(|d| d.join("settings.json"))
}

pub fn load_settings_from(path: &Path) -> AppSettings {
    let Ok(raw) = fs::read_to_string(path) else {
        return AppSettings::default();
    };
    let clean = raw.trim_start_matches('\u{feff}');
    serde_json::from_str::<AppSettings>(clean).unwrap_or_default()
}

pub fn save_settings_to(path: &Path, settings: &AppSettings) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create settings dir '{}': {e}", parent.display()))?;
    }
    let json = serde_json::to_string_pretty(settings)
        .map_err(|e| format!("Failed to serialize settings: {e}"))?;
    fs::write(path, json.as_bytes())
        .map_err(|e| format!("Failed to save settings '{}': {e}", path.display()))
}

pub fn load_settings() -> AppSettings {
    settings_file_path()
        .map(|p| load_settings_from(&p))
        .unwrap_or_default()
}

pub fn save_settings(settings: &AppSettings) {
    if let Some(path) = settings_file_path() {
        let _ = save_settings_to(&path, settings);
    }
}

/// Validates saved bounds against connected displays so windows never open off-screen.
pub fn resolve_window_bounds(
    saved: Option<StoredWindowBounds>,
    displays: &[(f32, f32, f32, f32)],
) -> Option<StoredWindowBounds> {
    let mut b = saved?;
    if !b.x.is_finite() || !b.y.is_finite() || !b.width.is_finite() || !b.height.is_finite() {
        return None;
    }
    b.width = b.width.clamp(MIN_WINDOW_WIDTH, 3840.0);
    b.height = b.height.clamp(MIN_WINDOW_HEIGHT, 2160.0);
    if displays.is_empty() {
        return Some(b);
    }
    let visible = displays.iter().any(|&(dx, dy, dw, dh)| {
        let ix = b.x.max(dx);
        let iy = b.y.max(dy);
        let ax = (b.x + b.width).min(dx + dw);
        let ay = (b.y + b.height).min(dy + dh);
        (ax - ix) >= 120.0 && (ay - iy) >= 80.0
    });
    visible.then_some(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_json_accepts_bom_and_partial_fields() {
        let dir = std::env::temp_dir().join(format!("handadesk_cfg_{}", std::process::id()));
        let path = dir.join("settings.json");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(&path, "\u{feff}{\"language\":\"en\"}").unwrap();
        let loaded = load_settings_from(&path);
        assert_eq!(loaded.language, Language::En);
        assert_eq!(loaded.theme, ThemeMode::Dark);
        assert_eq!(loaded.bom_board_qty, 1);
        let _ = fs::remove_dir_all(&dir);
    }
}
