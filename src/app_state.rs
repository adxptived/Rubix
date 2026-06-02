use crate::core::download::ProgressUpdate;
use crate::core::metadata::VideoMetadata;
use crate::queue::BinaryHealth;

/// Rich progress snapshot shown during a download.
#[derive(Clone, Default)]
pub struct DownloadState {
    pub percent: f32,
    pub status: String,
    pub speed: String,
    pub eta: String,
    pub size: String,
}

#[derive(Default, PartialEq, Clone)]
pub enum AppStatus {
    #[default]
    Idle,
    Fetching,
    Ready,
    Downloading,
    Done,
    Error(String),
}

pub enum AppMessage {
    MetadataFetched(u64, VideoMetadata),
    FetchError(u64, String),
    ThumbnailFetched(u64, Vec<u8>),
    ThumbnailError(u64, String),
    DownloadProgress(u64, ProgressUpdate),
    DownloadComplete(u64),
    DownloadError(u64, String),
    PauseJob(u64),
    ResumeJob(u64),
    RetryJob(u64),
    AppUpdateChecked(Result<Option<String>, String>),
    YtDlpUpdated(Result<(), String>),
    BinaryHealthChecked(BinaryHealth),
}

/// State machine for the in-app updater UI (shown in Settings).
#[derive(Clone, Default, PartialEq)]
pub enum UpdateState {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(String),
    Working,
    Error(String),
}
