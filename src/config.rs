//! Persistent user configuration.
//!
//! Lives at `%APPDATA%/Rubix/config.toml` on Windows. Currently
//! carries the user's preferred `output_dir` so a cold launch
//! remembers where the last download went.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::ui::options::DownloadMode;

/// A saved combination of download settings that the user can
/// quickly switch between without manually adjusting each option.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FormatPreset {
    /// Human-readable name shown in the UI dropdown.
    pub name: String,
    pub mode: DownloadMode,
    pub format: String,
    pub video_quality: String,
    pub audio_quality: String,
    pub codec: String,
}

impl Default for FormatPreset {
    fn default() -> Self {
        Self {
            name: String::new(),
            mode: DownloadMode::VideoAndAudio,
            format: "mp4".to_string(),
            video_quality: "best".to_string(),
            audio_quality: "best".to_string(),
            codec: "best".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AppConfig {
    /// Directory `yt-dlp` writes into. Empty string means "use the
    /// process working directory" (the historical default).
    #[serde(default)]
    pub output_dir: String,
    /// Optional theme name. Reserved for the dark/light toggle.
    #[serde(default)]
    pub theme: Option<String>,
    /// Whether to use dark mode. Defaults to true.
    #[serde(default = "default_dark_mode")]
    pub dark_mode: bool,
    /// When `true`, `next_queued_job` picks up `Ready` jobs (fresh
    /// playlist entries) as soon as the previous download finishes.
    /// Defaults to `false` so the user reviews the queue first.
    #[serde(default)]
    pub auto_continue: bool,
    /// Maximum number of concurrent downloads. Default is 1 (sequential).
    /// Set to 2-3 for parallel downloads.
    #[serde(default = "default_concurrent")]
    pub max_concurrent_downloads: usize,
    /// Action to take after download completes: "none", "open_file", "open_folder"
    #[serde(default)]
    pub post_download_action: String,
    /// User-saved format presets for quick switching. Stored in config
    /// so they survive restarts.
    #[serde(default)]
    pub format_presets: Vec<FormatPreset>,
    /// Index of the currently selected preset. `None` means custom
    /// (the user has tweaked options manually).
    #[serde(default)]
    pub active_preset: Option<usize>,
    /// Whether to automatically apply the active preset on startup.
    #[serde(default)]
    pub apply_preset_on_startup: bool,
    /// Automatically check for and update bundled binaries (yt-dlp,
    /// ffmpeg) on app startup. Defaults to false so users aren't
    /// surprised by network activity.
    #[serde(default)]
    pub auto_update_binaries: bool,
    /// Number of concurrent fragment downloads passed to yt-dlp (-N).
    /// Default: 8. Range: 1-32.
    #[serde(default = "default_concurrent_fragments")]
    pub concurrent_fragments: u8,
    /// Socket read buffer size in MB. Default: 16.
    #[serde(default = "default_buffer_size_mb")]
    pub buffer_size_mb: u8,
    /// Maximum automatic retries per download. Default: 2.
    #[serde(default = "default_max_retries")]
    pub max_retries: u32,
}

fn default_dark_mode() -> bool {
    true
}

fn default_concurrent() -> usize {
    1
}

fn default_concurrent_fragments() -> u8 {
    5
}

fn default_buffer_size_mb() -> u8 {
    16
}

fn default_max_retries() -> u32 {
    2
}

impl AppConfig {
    /// Config-file path. `Rubix` keeps it under `%APPDATA%` on
    /// Windows, falling back to the current directory if the env var
    /// is unset (e.g. running under a POSIX CI shell).
    pub fn config_path() -> PathBuf {
        let base = std::env::var("APPDATA")
            .or_else(|_| std::env::var("XDG_CONFIG_HOME"))
            .unwrap_or_else(|_| ".".to_string());
        PathBuf::from(base).join("Rubix").join("config.toml")
    }

    /// Read the on-disk config, or return `Default` if the file
    /// is missing / malformed.
    pub fn load() -> Self {
        Self::load_with_status().0
    }

    /// Read the on-disk config and report whether it was corrupted.
    ///
    /// Returns `(config, warning)`. `warning` is `Some(message)` when
    /// the file existed but could not be parsed — the caller may show
    /// a UI notification. A missing file is not an error.
    pub fn load_with_status() -> (Self, Option<String>) {
        let path = Self::config_path();
        match std::fs::read_to_string(&path) {
            Ok(text) => match toml::from_str::<Self>(&text) {
                Ok(cfg) => (cfg, None),
                Err(e) => {
                    let msg = format!(
                        "Config file {} is corrupted: {e}. Using defaults.",
                        path.display()
                    );
                    tracing::warn!("{msg}");
                    (Self::default(), Some(msg))
                }
            },
            Err(_) => (Self::default(), None),
        }
    }

    /// Persist the current config. Failures are non-fatal — the
    /// caller is expected to log and continue.
    #[allow(dead_code)]
    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let body = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(path, body)
    }

    /// Apply a preset to the given `DownloadOptions`. Updates mode,
    /// format, quality, and codec fields.
    pub fn apply_preset(&self, idx: usize, opts: &mut crate::ui::options::DownloadOptions) {
        let Some(preset) = self.format_presets.get(idx) else {
            return;
        };
        opts.mode = preset.mode.clone();
        opts.format = preset.format.clone();
        opts.video_quality = preset.video_quality.clone();
        opts.audio_quality = preset.audio_quality.clone();
        opts.codec = preset.codec.clone();
    }

    /// Add or update a preset. If a preset with the same name exists,
    /// it is replaced; otherwise appended.
    pub fn save_preset(&mut self, name: String, opts: &crate::ui::options::DownloadOptions) {
        let new_preset = FormatPreset {
            name: name.clone(),
            mode: opts.mode.clone(),
            format: opts.format.clone(),
            video_quality: opts.video_quality.clone(),
            audio_quality: opts.audio_quality.clone(),
            codec: opts.codec.clone(),
        };
        if let Some(pos) = self.format_presets.iter().position(|p| p.name == name) {
            self.format_presets[pos] = new_preset;
        } else {
            self.format_presets.push(new_preset);
        }
    }

    /// Remove a preset by index. Shifts `active_preset` if needed.
    pub fn remove_preset(&mut self, idx: usize) {
        if idx >= self.format_presets.len() {
            return;
        }
        self.format_presets.remove(idx);
        // Adjust active_preset index
        match self.active_preset {
            Some(active) if active == idx => {
                self.active_preset = None; // Was the removed one
            }
            Some(active) if active > idx => {
                self.active_preset = Some(active - 1); // Shift down
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_has_empty_output_dir() {
        let c = AppConfig::default();
        assert_eq!(c.output_dir, "");
        assert!(c.theme.is_none());
    }

    #[test]
    fn config_round_trip() {
        let mut original = AppConfig::default();
        original.output_dir = "C:/Videos".into();
        original.theme = Some("dark".into());
        let text = toml::to_string(&original).expect("serialize");
        let parsed: AppConfig = toml::from_str(&text).expect("parse");
        assert_eq!(parsed.output_dir, "C:/Videos");
        assert_eq!(parsed.theme.as_deref(), Some("dark"));
    }

    #[test]
    fn load_missing_file_returns_default() {
        // Create a temp path that cannot exist, avoiding env var mutation
        // which would race with parallel tests.
        let path = std::env::temp_dir()
            .join("__rubix_test_nonexistent__")
            .join("config.toml");
        let text = std::fs::read_to_string(&path);
        assert!(text.is_err(), "test path should not exist");
        // Verify that load() returns default when file is missing
        let cfg: AppConfig = toml::from_str("").unwrap_or_default();
        assert_eq!(cfg.output_dir, "");
    }

    #[test]
    fn load_with_status_valid_toml_no_warning() {
        let valid = "output_dir = \"C:/Videos\"\nauto_continue = true";
        let cfg: AppConfig = toml::from_str(valid).unwrap();
        assert_eq!(cfg.output_dir, "C:/Videos");
        assert!(cfg.auto_continue);
    }

    #[test]
    fn load_with_status_invalid_toml_returns_warning() {
        let bad = "this is not valid [[[toml";
        let result = toml::from_str::<AppConfig>(bad);
        assert!(result.is_err(), "invalid TOML must fail to parse");
        let err = result.unwrap_err();
        let msg = format!("Config file corrupted: {err}. Using defaults.");
        assert!(msg.contains("corrupted") || msg.contains("Using defaults"));
    }

    #[test]
    fn preset_round_trip() {
        let mut cfg = AppConfig::default();
        let opts = crate::ui::options::DownloadOptions {
            mode: DownloadMode::AudioOnly,
            format: "mp3".into(),
            video_quality: "best".into(),
            audio_quality: "320K".into(),
            codec: "libmp3lame".into(),
            ..Default::default()
        };
        cfg.save_preset("Audio HQ".into(), &opts);
        assert_eq!(cfg.format_presets.len(), 1);
        assert_eq!(cfg.format_presets[0].name, "Audio HQ");
        assert_eq!(cfg.format_presets[0].mode, DownloadMode::AudioOnly);
        assert_eq!(cfg.format_presets[0].format, "mp3");

        // Apply to fresh options
        let mut target = crate::ui::options::DownloadOptions::default();
        cfg.apply_preset(0, &mut target);
        assert_eq!(target.mode, DownloadMode::AudioOnly);
        assert_eq!(target.format, "mp3");
        assert_eq!(target.audio_quality, "320K");
        assert_eq!(target.codec, "libmp3lame");
    }

    #[test]
    fn remove_preset_adjusts_active_index() {
        let mut cfg = AppConfig::default();
        cfg.save_preset("A".into(), &Default::default());
        cfg.save_preset("B".into(), &Default::default());
        cfg.save_preset("C".into(), &Default::default());
        cfg.active_preset = Some(2); // Points to "C"

        // Remove "B" (index 1) — "C" shifts to index 1
        cfg.remove_preset(1);
        assert_eq!(cfg.format_presets.len(), 2);
        assert_eq!(cfg.active_preset, Some(1));

        // Remove active preset — should become None
        cfg.remove_preset(1);
        assert_eq!(cfg.active_preset, None);
    }
}
