//! Persistent user configuration.
//!
//! Lives at `%APPDATA%/Rubix/config.toml` on Windows. Currently
//! carries the user's preferred `output_dir` so a cold launch
//! remembers where the last download went.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AppConfig {
    /// Directory `yt-dlp` writes into. Empty string means "use the
    /// process working directory" (the historical default).
    #[serde(default)]
    pub output_dir: String,
    /// Optional theme name. Reserved for the dark/light toggle.
    #[serde(default)]
    pub theme: Option<String>,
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
}

fn default_concurrent() -> usize {
    1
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
        let path = Self::config_path();
        match std::fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text).unwrap_or_default(),
            Err(_) => Self::default(),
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
        // Point at a path that cannot exist, then verify `load` does
        // not panic and returns the default.
        std::env::set_var("APPDATA", "/nonexistent/__rubix_test__");
        let cfg = AppConfig::load();
        assert_eq!(cfg.output_dir, "");
    }
}
