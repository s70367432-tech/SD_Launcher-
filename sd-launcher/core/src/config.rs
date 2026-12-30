//! Persistent application configuration.

use crate::error::{Error, Result};
use crate::paths::Layout;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Theme identifiers supported by the launcher UI.
pub const THEMES: &[&str] = &["midnight", "abyss", "graphite"];

/// Languages shipped with the launcher.
pub const LANGUAGES: &[&str] = &["en-US", "en-GB", "de-DE", "fr-FR", "es-ES", "pt-BR", "ru-RU", "ja-JP", "zh-CN"];

fn default_root() -> String {
    crate::paths::default_root()
        .to_string_lossy()
        .into_owned()
}

fn default_ram() -> u32 {
    2048
}

/// Global, user-editable settings.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct AppConfig {
    /// Root directory of all launcher data.
    pub root_dir: String,
    /// UI language (BCP-47).
    pub language: String,
    /// Color theme id (see [`THEMES`]).
    pub theme: String,
    /// Optional override for the `.minecraft` game directory.
    pub custom_minecraft_dir: Option<String>,
    /// Number of concurrent downloads.
    pub download_concurrency: usize,
    /// Default RAM (MiB) used when creating a new installation.
    pub default_ram_mb: u32,
    /// Maximum console lines kept in memory.
    pub max_log_lines: usize,
    /// Whether the PC optimizer runs automatically on first launch.
    pub auto_optimize: bool,
    /// Whether to check for launcher updates on startup.
    pub check_updates: bool,
    /// User has opted out of any analytics/telemetry (we collect none by default).
    pub telemetry_disabled: bool,
    /// UI font scale multiplier.
    pub font_scale: f32,
    /// Whether the console panel is visible by default.
    pub console_visible: bool,
    /// Preferred Java major version when auto-selecting.
    pub preferred_java_major: u32,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            root_dir: default_root(),
            language: "en-US".into(),
            theme: "midnight".into(),
            custom_minecraft_dir: None,
            download_concurrency: 4,
            default_ram_mb: default_ram(),
            max_log_lines: 5000,
            auto_optimize: true,
            check_updates: true,
            telemetry_disabled: true,
            font_scale: 1.0,
            console_visible: false,
            preferred_java_major: 17,
        }
    }
}

impl AppConfig {
    /// Path to the config file inside the layout.
    pub fn config_path(layout: &Layout) -> PathBuf {
        layout.config.join("config.json")
    }

    /// Load config from disk, falling back to defaults if missing/corrupt.
    pub fn load(layout: &Layout) -> Self {
        let path = Self::config_path(layout);
        match std::fs::read_to_string(&path) {
            Ok(s) => serde_json::from_str(&s).unwrap_or_else(|_| Self::default()),
            Err(_) => Self::default(),
        }
    }

    /// Persist config to disk.
    pub fn save(&self, layout: &Layout) -> Result<()> {
        std::fs::create_dir_all(&layout.config)?;
        let path = Self::config_path(layout);
        let json = serde_json::to_string_pretty(self)?;
        std::fs::write(&path, json)?;
        Ok(())
    }

    /// Resolve the effective root directory as a `PathBuf`.
    pub fn root_path(&self) -> PathBuf {
        self.root_dir.clone().into()
    }

    /// Validate user-provided settings.
    pub fn validate(&self) -> Result<()> {
        if self.default_ram_mb < 512 {
            return Err(Error::validation("Default RAM must be at least 512 MiB"));
        }
        if self.download_concurrency == 0 || self.download_concurrency > 16 {
            return Err(Error::validation("Download concurrency must be between 1 and 16"));
        }
        if !(0.5..=2.5).contains(&self.font_scale) {
            return Err(Error::validation("Font scale must be between 0.5 and 2.5"));
        }
        Ok(())
    }
}

/// Small alias so we don't import `std::path::PathBuf` everywhere in this file.
pub type PathBuf2 = std::path::PathBuf;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid() {
        let c = AppConfig::default();
        assert!(c.validate().is_ok());
        assert_eq!(c.default_ram_mb, 2048);
    }

    #[test]
    fn roundtrip_serialization() {
        let c = AppConfig::default();
        let json = serde_json::to_string(&c).unwrap();
        let back: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(c.root_dir, back.root_dir);
        assert_eq!(c.theme, back.theme);
    }
}
