use crate::core::download::{JobCancellation, ProgressUpdate};
use crate::core::metadata::VideoMetadata;
use crate::ui::options::DownloadOptions;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::PathBuf;

const DIAGNOSTIC_TAIL_LINES: usize = 20;
const MAX_HISTORY_ENTRIES: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum JobStatus {
    Queued,
    Fetching,
    Ready,
    Downloading,
    Paused,
    Done,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone)]
pub struct DownloadJob {
    pub id: u64,
    pub url: String,
    pub status: JobStatus,
    pub metadata: Option<VideoMetadata>,
    pub thumbnail_base64: Option<String>,
    pub thumbnail_bytes: Option<Vec<u8>>,
    pub selected_playlist_items: Vec<usize>,
    /// `false` until the user explicitly touches the selection. While
    /// `false`, an empty `selected_playlist_items` is treated as
    /// "select every entry" (initial UX). Once the user has toggled
    /// anything, the flag flips to `true` and an empty selection
    /// means "download nothing".
    pub selection_acknowledged: bool,
    pub options: DownloadOptions,
    pub progress: ProgressUpdate,
    pub error: Option<String>,
    pub diagnostics: VecDeque<String>,
    pub actual_height: Option<u32>,
    pub format_id: Option<String>,
    pub cancel: JobCancellation,
    pub output_path: Option<String>,
    #[allow(dead_code)]
    pub task_handle: Option<std::sync::Arc<tokio::task::JoinHandle<()>>>,
    /// Number of times this job has been retried after failure.
    pub retry_count: u32,
    /// Maximum number of automatic retries. Set per-job from config.
    pub max_retries: u32,
}

impl DownloadJob {
    pub fn new(id: u64, url: String, options: DownloadOptions) -> Self {
        Self {
            id,
            url,
            status: JobStatus::Queued,
            metadata: None,
            thumbnail_base64: None,
            thumbnail_bytes: None,
            selected_playlist_items: Vec::new(),
            selection_acknowledged: false,
            options,
            progress: ProgressUpdate::default(),
            error: None,
            diagnostics: VecDeque::with_capacity(DIAGNOSTIC_TAIL_LINES),
            actual_height: None,
            format_id: None,
            cancel: JobCancellation::new(),
            output_path: None,
            task_handle: None,
            retry_count: 0,
            max_retries: 2, // Default: retry up to 2 times
        }
    }

    pub fn playlist_count(&self) -> usize {
        self.metadata
            .as_ref()
            .and_then(|m| m.entries.as_ref())
            .map_or(0, Vec::len)
    }

    pub fn selected_or_all_playlist_items(&self) -> Vec<usize> {
        if self.playlist_count() == 0 {
            return Vec::new();
        }
        if self.selected_playlist_items.is_empty() && !self.selection_acknowledged {
            (1..=self.playlist_count()).collect()
        } else {
            // List is always sorted — toggle_playlist_item maintains order
            self.selected_playlist_items.clone()
        }
    }

    pub fn options_for_download(&self) -> DownloadOptions {
        let mut options = self.options.clone();
        options.playlist_items = self.selected_or_all_playlist_items();
        options
    }

    pub fn select_all_playlist_items(&mut self) {
        self.selected_playlist_items = (1..=self.playlist_count()).collect();
        self.selection_acknowledged = true;
    }

    pub fn clear_playlist_selection(&mut self) {
        self.selected_playlist_items.clear();
        self.selection_acknowledged = true;
    }

    pub fn toggle_playlist_item(&mut self, item: usize) {
        if item == 0 || item > self.playlist_count() {
            return;
        }
        self.selection_acknowledged = true;
        if let Some(pos) = self.selected_playlist_items.iter().position(|n| *n == item) {
            self.selected_playlist_items.remove(pos);
        } else {
            self.selected_playlist_items.push(item);
            self.selected_playlist_items.sort_unstable();
        }
    }

    pub fn set_progress(&mut self, progress: ProgressUpdate) {
        self.actual_height = progress.actual_height.or(self.actual_height);
        self.format_id = progress
            .format_id
            .clone()
            .or_else(|| self.format_id.clone());
        self.progress = progress;
    }

    /// Reset a failed job back to "Queued" so the user can retry it
    /// from the queue panel without re-pasting the URL.
    ///
    /// No-op for jobs that are already in flight or completed.
    pub fn reset_for_retry(&mut self) {
        if !matches!(
            self.status,
            JobStatus::Failed | JobStatus::Cancelled | JobStatus::Paused
        ) {
            return;
        }
        self.status = JobStatus::Queued;
        self.error = None;
        self.progress = ProgressUpdate::default();
        self.retry_count = 0; // Manual retry resets auto-retry counter
    }

    pub fn push_diagnostic(&mut self, line: impl Into<String>) {
        if self.diagnostics.len() == DIAGNOSTIC_TAIL_LINES {
            self.diagnostics.pop_front();
        }
        self.diagnostics.push_back(line.into());
    }

    pub fn diagnostics_text(&self) -> String {
        self.diagnostics
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[derive(Debug, Clone, Default)]
pub struct BinaryHealth {
    pub yt_dlp: ToolHealth,
    pub ffmpeg: ToolHealth,
}

#[derive(Debug, Clone)]
pub struct ToolHealth {
    pub name: &'static str,
    pub path: Option<PathBuf>,
    pub available: bool,
    pub note: String,
    #[allow(dead_code)]
    pub bitness: crate::core::binaries::BinaryBitness,
}

impl Default for ToolHealth {
    fn default() -> Self {
        Self {
            name: "",
            path: None,
            available: false,
            note: String::from("checking…"),
            bitness: crate::core::binaries::BinaryBitness::Unknown,
        }
    }
}

impl BinaryHealth {
    pub fn check() -> Self {
        let yt_dlp_path = crate::core::binaries::bin_dir().join("yt-dlp.exe");
        let ffmpeg_path = crate::core::binaries::bin_dir().join("ffmpeg.exe");

        let yt_path_opt = if yt_dlp_path.exists() {
            Some(yt_dlp_path)
        } else {
            which_on_path("yt-dlp")
        };

        let ff_path_opt = if ffmpeg_path.exists() {
            Some(ffmpeg_path)
        } else {
            which_on_path("ffmpeg")
        };

        let yt_bitness = yt_path_opt
            .as_ref()
            .and_then(|p| crate::core::binaries::detect_bitness(p).ok())
            .unwrap_or(crate::core::binaries::BinaryBitness::Unknown);

        let ff_bitness = ff_path_opt
            .as_ref()
            .and_then(|p| crate::core::binaries::detect_bitness(p).ok())
            .unwrap_or(crate::core::binaries::BinaryBitness::Unknown);

        Self {
            yt_dlp: ToolHealth {
                name: "yt-dlp",
                path: yt_path_opt.clone(),
                available: yt_path_opt.is_some(),
                note: "Required for metadata and downloads".to_string(),
                bitness: yt_bitness,
            },
            ffmpeg: ToolHealth {
                name: "ffmpeg",
                path: ff_path_opt.clone(),
                available: ff_path_opt.is_some(),
                note: "Required for merging, audio extraction, thumbnails, and subtitles"
                    .to_string(),
                bitness: ff_bitness,
            },
        }
    }
}

use crate::core::binaries::which_on_path;

/// Pick the next job to start downloading.
///
/// By default only `Queued` jobs are picked - `Ready` jobs (e.g. a
/// freshly fetched playlist entry that has not yet been explicitly
/// queued) are left alone so the user can review / edit them first.
/// When `auto_continue` is `true` the helper widens the search to
/// also include `Ready` jobs.
pub fn next_queued_job(jobs: &[DownloadJob], auto_continue: bool) -> Option<u64> {
    jobs.iter()
        .find(|job| {
            job.status == JobStatus::Queued || (auto_continue && job.status == JobStatus::Ready)
        })
        .map(|job| job.id)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: u64,
    pub url: String,
    pub status: JobStatus,
    pub title: Option<String>,
    pub output_path: Option<String>,
    pub error: Option<String>,
}

impl From<&DownloadJob> for HistoryEntry {
    fn from(job: &DownloadJob) -> Self {
        Self {
            id: job.id,
            url: job.url.clone(),
            status: job.status,
            title: job.metadata.as_ref().map(|m| m.title.clone()),
            output_path: job.output_path.clone(),
            error: job.error.clone(),
        }
    }
}

pub fn history_path() -> PathBuf {
    let appdata = std::env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(appdata).join("Rubix").join("history.json")
}

/// Path for the queue state file (unfinished downloads).
fn queue_state_path() -> PathBuf {
    let appdata = std::env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(appdata).join("Rubix").join("queue_state.json")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueueStateEntry {
    pub url: String,
    pub status: JobStatus,
    pub title: Option<String>,
    pub options: crate::ui::options::DownloadOptions,
}

/// Save unfinished downloads (Queued, Fetching, Ready, Paused) to disk.
pub fn save_queue_state(jobs: &[DownloadJob]) {
    let entries: Vec<QueueStateEntry> = jobs
        .iter()
        .filter(|job| {
            matches!(
                job.status,
                JobStatus::Queued | JobStatus::Fetching | JobStatus::Ready | JobStatus::Paused
            )
        })
        .map(|job| QueueStateEntry {
            url: job.url.clone(),
            status: job.status,
            title: job.metadata.as_ref().map(|m| m.title.clone()),
            options: job.options.clone(),
        })
        .collect();

    let path = queue_state_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    if let Ok(json) = serde_json::to_string_pretty(&entries) {
        let _ = std::fs::write(path, json);
    }
}

/// Load unfinished downloads from disk.
pub fn load_queue_state() -> Vec<QueueStateEntry> {
    let path = queue_state_path();
    if !path.exists() {
        return Vec::new();
    }
    match std::fs::read_to_string(&path) {
        Ok(content) => serde_json::from_str(&content).unwrap_or_else(|_| Vec::new()),
        Err(_) => Vec::new(),
    }
}

/// Clear the queue state file after all downloads are done.
pub fn clear_queue_state() {
    let path = queue_state_path();
    if path.exists() {
        let _ = std::fs::remove_file(path);
    }
}

pub fn load_history() -> Vec<HistoryEntry> {
    let path = history_path();
    if !path.exists() {
        return Vec::new();
    }
    match std::fs::read_to_string(&path) {
        Ok(content) => serde_json::from_str(&content).unwrap_or_else(|_| Vec::new()),
        Err(_) => Vec::new(),
    }
}

static LAST_HISTORY_SAVE: std::sync::Mutex<Option<std::time::Instant>> =
    std::sync::Mutex::new(None);

const HISTORY_SAVE_DEBOUNCE: std::time::Duration = std::time::Duration::from_secs(3);

pub fn save_history(jobs: &[DownloadJob]) {
    // Debounce: skip if last save was less than 3 seconds ago
    {
        let mut last = LAST_HISTORY_SAVE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(instant) = *last {
            if instant.elapsed() < HISTORY_SAVE_DEBOUNCE {
                return;
            }
        }
        *last = Some(std::time::Instant::now());
    }

    let entries: Vec<HistoryEntry> = jobs
        .iter()
        .filter(|job| {
            matches!(
                job.status,
                JobStatus::Done | JobStatus::Failed | JobStatus::Cancelled
            )
        })
        .map(HistoryEntry::from)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .take(MAX_HISTORY_ENTRIES)
        .rev()
        .collect();

    let path = history_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    if let Ok(json) = serde_json::to_string_pretty(&entries) {
        let _ = std::fs::write(path, json);
    }
}

impl HistoryEntry {
    pub fn to_job(&self) -> DownloadJob {
        DownloadJob {
            id: self.id,
            url: self.url.clone(),
            status: self.status,
            metadata: self
                .title
                .as_ref()
                .map(|t| crate::core::metadata::VideoMetadata {
                    title: t.clone(),
                    ..Default::default()
                }),
            output_path: self.output_path.clone(),
            error: self.error.clone(),
            thumbnail_base64: None,
            thumbnail_bytes: None,
            selected_playlist_items: Vec::new(),
            selection_acknowledged: false,
            options: DownloadOptions::default(),
            progress: ProgressUpdate::default(),
            diagnostics: VecDeque::new(),
            actual_height: None,
            format_id: None,
            cancel: JobCancellation::new(),
            task_handle: None,
            retry_count: 0,
            max_retries: 2,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::metadata::{PlaylistEntry, VideoMetadata};

    fn playlist_meta(count: usize) -> VideoMetadata {
        VideoMetadata {
            type_name: Some("playlist".to_string()),
            id: Some("playlist".to_string()),
            title: "Playlist".to_string(),
            uploader: None,
            channel: None,
            channel_url: None,
            duration: None,
            thumbnail: None,
            formats: None,
            entries: Some(
                (1..=count)
                    .map(|n| PlaylistEntry {
                        id: format!("video{n:06}"),
                        title: format!("Video {n}"),
                        url: None,
                        duration: None,
                        uploader: None,
                    })
                    .collect(),
            ),
        }
    }

    #[test]
    fn playlist_selection_defaults_to_all() {
        let mut job = DownloadJob::new(
            1,
            "https://youtube.com/playlist?list=x".into(),
            DownloadOptions::default(),
        );
        job.metadata = Some(playlist_meta(3));
        assert_eq!(job.selected_or_all_playlist_items(), vec![1, 2, 3]);
    }

    #[test]
    fn playlist_selection_toggles_individual_items() {
        let mut job = DownloadJob::new(
            1,
            "https://youtube.com/playlist?list=x".into(),
            DownloadOptions::default(),
        );
        job.metadata = Some(playlist_meta(3));
        // After touching the list, an empty state means "nothing".
        job.select_all_playlist_items();
        job.toggle_playlist_item(2);
        assert_eq!(job.selected_or_all_playlist_items(), vec![1, 3]);
        job.toggle_playlist_item(2);
        assert_eq!(job.selected_or_all_playlist_items(), vec![1, 2, 3]);
    }

    #[test]
    fn diagnostics_tail_keeps_last_twenty_lines() {
        let mut job = DownloadJob::new(
            1,
            "https://youtu.be/dQw4w9WgXcQ".into(),
            DownloadOptions::default(),
        );
        for n in 0..25 {
            job.push_diagnostic(format!("line {n}"));
        }
        let lines: Vec<_> = job.diagnostics.iter().cloned().collect();
        assert_eq!(lines.len(), 20);
        assert_eq!(lines.first().map(String::as_str), Some("line 5"));
        assert_eq!(lines.last().map(String::as_str), Some("line 24"));

        // Test diagnostics text formatting
        let text = job.diagnostics_text();
        assert!(text.starts_with("line 5\n"));
        assert!(text.ends_with("\nline 24"));
    }

    #[test]
    fn playlist_selection_operations() {
        let mut job = DownloadJob::new(
            1,
            "https://youtube.com/playlist?list=x".into(),
            DownloadOptions::default(),
        );
        job.metadata = Some(playlist_meta(5));

        // Initially empty means all selected
        assert_eq!(job.selected_or_all_playlist_items(), vec![1, 2, 3, 4, 5]);

        // Explicitly selecting all
        job.select_all_playlist_items();
        assert_eq!(job.selected_or_all_playlist_items(), vec![1, 2, 3, 4, 5]);

        // Clearing selection flips the acknowledged flag — the user
        // has now expressed an intent and an empty list means nothing.
        job.clear_playlist_selection();
        assert!(job.selected_or_all_playlist_items().is_empty());

        // Toggling one item re-populates.
        job.toggle_playlist_item(2);
        assert_eq!(job.selected_or_all_playlist_items(), vec![2]);

        // Options derived from job use selected items
        let opts = job.options_for_download();
        assert_eq!(opts.playlist_items, vec![2]);
    }

    #[test]
    fn playlist_can_deselect_all() {
        let mut job = DownloadJob::new(
            1,
            "https://youtube.com/playlist?list=x".into(),
            DownloadOptions::default(),
        );
        job.metadata = Some(playlist_meta(3));
        // Simulate the user clicking each row to uncheck it.
        // select_all first so toggling has a known starting point.
        job.select_all_playlist_items();
        for n in 1..=3 {
            job.toggle_playlist_item(n);
        }
        assert!(job.selected_or_all_playlist_items().is_empty());
    }

    #[test]
    fn playlist_clear_then_toggle_one() {
        let mut job = DownloadJob::new(
            1,
            "https://youtube.com/playlist?list=x".into(),
            DownloadOptions::default(),
        );
        job.metadata = Some(playlist_meta(3));
        job.clear_playlist_selection();
        job.toggle_playlist_item(1);
        // After clear+acknowledge, the next toggle should reflect only
        // the explicit selection.
        assert_eq!(job.selected_or_all_playlist_items(), vec![1]);
    }

    #[test]
    fn reset_for_retry_only_for_failed_or_cancelled() {
        let mut job = DownloadJob::new(
            1,
            "https://youtu.be/dQw4w9WgXcQ".into(),
            DownloadOptions::default(),
        );
        job.error = Some("old error".into());
        // Failed -> Queued, error wiped.
        job.status = JobStatus::Failed;
        job.reset_for_retry();
        assert_eq!(job.status, JobStatus::Queued);
        assert!(job.error.is_none());

        // Cancelled -> Queued.
        job.status = JobStatus::Cancelled;
        job.error = Some("cancelled".into());
        job.reset_for_retry();
        assert_eq!(job.status, JobStatus::Queued);
        assert!(job.error.is_none());

        // In flight or done -> no change.
        job.status = JobStatus::Downloading;
        job.error = Some("do not wipe".into());
        job.reset_for_retry();
        assert_eq!(job.status, JobStatus::Downloading);
        assert_eq!(job.error.as_deref(), Some("do not wipe"));
    }

    #[test]
    fn progress_preserves_height_and_format() {
        let mut job = DownloadJob::new(
            1,
            "https://youtu.be/dQw4w9WgXcQ".into(),
            DownloadOptions::default(),
        );

        let mut p1 = ProgressUpdate::default();
        p1.actual_height = Some(1080);
        p1.format_id = Some("137+251".to_string());
        p1.percent = 10.0;
        job.set_progress(p1);

        assert_eq!(job.actual_height, Some(1080));
        assert_eq!(job.format_id.as_deref(), Some("137+251"));
        assert_eq!(job.progress.percent, 10.0);

        let mut p2 = ProgressUpdate::default();
        p2.percent = 50.0;
        // p2 lacks actual_height and format_id; set_progress should preserve the old ones
        job.set_progress(p2);

        assert_eq!(job.actual_height, Some(1080));
        assert_eq!(job.format_id.as_deref(), Some("137+251"));
        assert_eq!(job.progress.percent, 50.0);

        let mut p3 = ProgressUpdate::default();
        p3.percent = 100.0;
        p3.actual_height = Some(2160); // upgrade
        p3.format_id = Some("315+251".to_string()); // upgrade
        job.set_progress(p3);

        assert_eq!(job.actual_height, Some(2160));
        assert_eq!(job.format_id.as_deref(), Some("315+251"));
        assert_eq!(job.progress.percent, 100.0);
    }
}
