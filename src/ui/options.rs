use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DownloadMode {
    VideoAndAudio,
    AudioOnly,
    VideoOnly,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadOptions {
    pub mode: DownloadMode,
    pub format: String,
    pub video_quality: String,
    pub audio_quality: String,
    pub codec: String,
    pub output_dir: String,
    pub embed_metadata: bool,
    pub embed_thumbnail: bool,
    pub download_subtitles: bool,
    pub limit_rate: Option<String>,
    pub proxy: Option<String>,
    pub filename_template: String,
    pub download_sections: Option<String>,
}

impl Default for DownloadOptions {
    fn default() -> Self {
        Self {
            mode: DownloadMode::VideoAndAudio,
            format: "mp4".to_string(),
            video_quality: "best".to_string(),
            audio_quality: "best".to_string(),
            codec: "best".to_string(),
            output_dir: std::env::current_dir().unwrap_or_default().to_string_lossy().to_string(),
            embed_metadata: true,
            embed_thumbnail: true,
            download_subtitles: false,
            limit_rate: None,
            proxy: None,
            filename_template: "%(title)s.%(ext)s".to_string(),
            download_sections: None,
        }
    }
}
