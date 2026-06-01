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
    pub subtitle_languages: String,
    pub limit_rate: Option<String>,
    pub proxy: Option<String>,
    pub filename_template: String,
    pub download_sections: Option<String>,
    pub playlist_items: Vec<usize>,
}

impl Default for DownloadOptions {
    fn default() -> Self {
        Self {
            mode: DownloadMode::VideoAndAudio,
            format: "mp4".to_string(),
            video_quality: "best".to_string(),
            audio_quality: "best".to_string(),
            codec: "best".to_string(),
            output_dir: std::env::current_dir()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string(),
            embed_metadata: true,
            embed_thumbnail: true,
            download_subtitles: false,
            subtitle_languages: "all".to_string(),
            limit_rate: None,
            proxy: None,
            filename_template: "%(title)s.%(ext)s".to_string(),
            download_sections: None,
            playlist_items: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_options_are_sensible() {
        let opts = DownloadOptions::default();
        assert_eq!(opts.mode, DownloadMode::VideoAndAudio);
        assert_eq!(opts.format, "mp4");
        assert_eq!(opts.video_quality, "best");
        assert_eq!(opts.audio_quality, "best");
        assert_eq!(opts.filename_template, "%(title)s.%(ext)s");
        assert!(opts.embed_metadata);
        assert!(opts.embed_thumbnail);
        assert!(!opts.download_subtitles);
        assert_eq!(opts.subtitle_languages, "all");
        assert!(opts.limit_rate.is_none());
        assert!(opts.proxy.is_none());
        assert!(opts.download_sections.is_none());
        assert!(opts.playlist_items.is_empty());
    }
}
