use crate::core::binaries;
use crate::ui::options::{DownloadMode, DownloadOptions};
use anyhow::{Context, Result};
use serde::Deserialize;
use std::collections::VecDeque;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;

/// Per-job cancel/pause token.
///
/// A small RAII wrapper around `Arc<AtomicBool>` pair so callers can give
/// each job its own cancellation/pause handle and check / set them without
/// leaking references to a global flag.
#[derive(Clone, Default, Debug)]
pub struct JobCancellation {
    flag: Arc<AtomicBool>,
    pause: Arc<AtomicBool>,
}

impl JobCancellation {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.flag.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::Relaxed)
    }

    pub fn pause(&self) {
        self.pause.store(true, Ordering::Relaxed);
    }

    pub fn resume(&self) {
        self.pause.store(false, Ordering::Relaxed);
    }

    pub fn is_paused(&self) -> bool {
        self.pause.load(Ordering::Relaxed)
    }

    pub fn reset(&self) {
        self.flag.store(false, Ordering::Relaxed);
        self.pause.store(false, Ordering::Relaxed);
    }
}

/// How often the cancel flag is re-checked while waiting for yt-dlp output.
const POLL_INTERVAL: Duration = Duration::from_millis(100);
const STDERR_TAIL_LINES: usize = 20;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Default)]
pub struct ProgressUpdate {
    pub percent: f32,
    pub speed: String,
    pub eta: String,
    pub size_str: String,
    pub status: String,
    pub actual_height: Option<u32>,
    pub format_id: Option<String>,
    pub filepath: Option<String>,
}

#[derive(Deserialize, Debug)]
struct YtDlpProgressJson {
    downloaded_bytes: Option<u64>,
    total_bytes: Option<u64>,
    total_bytes_estimate: Option<u64>,
    speed: Option<f64>,
    eta: Option<f64>,
    status: Option<String>,
    info_dict: Option<YtDlpInfoJson>,
}

#[derive(Deserialize, Debug)]
struct YtDlpInfoJson {
    height: Option<u32>,
    format_id: Option<String>,
    filename: Option<String>,
}

const KB: f64 = 1024.0;
const MB: f64 = KB * 1024.0;
const GB: f64 = MB * 1024.0;
const TB: f64 = GB * 1024.0;

fn format_bytes(bytes: u64) -> String {
    if bytes == 0 {
        return "Unknown size".to_string();
    }
    let b = bytes as f64;
    if b >= TB {
        format!("{:.2} TB", b / TB)
    } else if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.2} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

fn format_bytes_per_second(speed: f64) -> String {
    if speed <= 0.0 {
        return "0 B/s".to_string();
    }
    if speed >= TB {
        format!("{:.2} TB/s", speed / TB)
    } else if speed >= GB {
        format!("{:.2} GB/s", speed / GB)
    } else if speed >= MB {
        format!("{:.2} MB/s", speed / MB)
    } else if speed >= KB {
        format!("{:.2} KB/s", speed / KB)
    } else {
        format!("{speed:.0} B/s")
    }
}

fn format_eta(eta: f64) -> String {
    if eta <= 0.0 {
        return "Unknown".to_string();
    }
    let s = eta as u64;
    let (h, m, sec) = (s / 3600, (s % 3600) / 60, s % 60);
    if h > 0 {
        format!("{h:02}:{m:02}:{sec:02}")
    } else {
        format!("{m:02}:{sec:02}")
    }
}

/// Build the yt-dlp output template, ensuring it always ends with `.%(ext)s`.
///
/// Rejects path traversal in both `output_dir` and `filename_template`
/// so yt-dlp cannot be tricked into writing files outside the intended
/// directory (e.g. via `../../etc` or absolute paths in the template).
#[cfg(test)]
fn output_template(options: &DownloadOptions) -> String {
    output_template_with_suffix(options, "")
}

/// Build the yt-dlp output template with an optional suffix inserted
/// before the extension. Used to auto-increment filenames when a file
/// with the same name already exists (e.g. " (1)", " (2)").
fn output_template_with_suffix(options: &DownloadOptions, suffix: &str) -> String {
    let template = if options.filename_template.is_empty() {
        "%(title)s.%(ext)s".to_string()
    } else {
        options.filename_template.clone()
    };
    let template = if template.contains("%(ext)s") {
        template.replace(".%(ext)s", &format!("{suffix}.%(ext)s"))
    } else {
        format!("{}{suffix}.%(ext)s", template.trim_end_matches('.'))
    };

    // Reject traversal in the template's literal portion (the part
    // that isn't a yt-dlp format specifier). Strip specifiers first,
    // then check what remains for path traversal components.
    let literal = strip_format_specifiers(&template);
    if contains_traversal(&literal) {
        tracing::warn!(
            template = %template,
            "rejecting filename_template with path traversal"
        );
        return format!(
            "{}/sanitized.%(ext)s",
            sanitize_output_dir(&options.output_dir)
        );
    }

    let dir = sanitize_output_dir(&options.output_dir);
    format!("{dir}/{template}")
}

/// Strip yt-dlp `%(name)s` / `%(name)0Nd` style specifiers so the
/// remaining literal text can be checked for traversal.
fn strip_format_specifiers(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '%' && chars.peek() == Some(&'(') {
            // Skip until closing ')' + format char
            chars.next(); // consume '('
            while let Some(&nc) = chars.peek() {
                chars.next();
                if nc == ')' {
                    // Skip format specifier chars (e.g. 's', 'd', '05d')
                    while let Some(&fc) = chars.peek() {
                        if fc.is_ascii_alphanumeric() {
                            chars.next();
                        } else {
                            break;
                        }
                    }
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Check whether a path string contains directory traversal components.
fn contains_traversal(s: &str) -> bool {
    let normalized = s.replace('\\', "/");
    normalized.split('/').any(|component| component == "..")
}

/// Sanitize the output directory: remove traversal components and
/// ensure it resolves to a safe path.
fn sanitize_output_dir(dir: &str) -> String {
    if dir.is_empty() {
        return ".".to_string();
    }
    // Reject traversal in the directory itself.
    if contains_traversal(dir) {
        tracing::warn!(dir = %dir, "output_dir contains traversal, falling back to current dir");
        return ".".to_string();
    }
    dir.to_string()
}

/// Validate a yt-dlp `--limit-rate` value. Accepts digits optionally
/// followed by a K/M/G suffix (e.g. "100K", "1.5M", "500"). Rejects
/// anything that could be interpreted as extra arguments.
fn is_valid_limit_rate(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    let bytes = s.as_bytes();
    let suffix_start = if bytes.last() == Some(&b'K')
        || bytes.last() == Some(&b'M')
        || bytes.last() == Some(&b'G')
    {
        s.len() - 1
    } else {
        s.len()
    };
    let num_part = &s[..suffix_start];
    if num_part.is_empty() {
        return false;
    }
    // Allow digits with at most one decimal point.
    let mut has_dot = false;
    num_part.chars().all(|c| {
        if c == '.' {
            if has_dot {
                return false;
            }
            has_dot = true;
            true
        } else {
            c.is_ascii_digit()
        }
    })
}

/// Validate a proxy URL. Only http, https, and socks5 schemes are
/// accepted, and the URL must parse successfully.
fn is_valid_proxy(s: &str) -> bool {
    let Ok(url) = url::Url::parse(s) else {
        return false;
    };
    matches!(url.scheme(), "http" | "https" | "socks5" | "socks5h")
}

pub fn playlist_items_arg(items: &[usize]) -> Option<String> {
    if items.is_empty() {
        return None;
    }
    let mut sorted = items.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    Some(
        sorted
            .into_iter()
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join(","),
    )
}

/// Embedding a thumbnail requires ffmpeg *and* a non-audio-only output —
/// otherwise yt-dlp will fail with an opaque exit code.
#[cfg(test)]
pub fn should_embed_thumbnail(options: &DownloadOptions, ffmpeg: Option<&std::path::Path>) -> bool {
    if !options.embed_thumbnail {
        return false;
    }
    if options.mode == DownloadMode::AudioOnly && ffmpeg.is_none() {
        return false;
    }
    true
}

/// Build the complete argument list for a yt-dlp invocation, independent
/// of filesystem state. The returned `Vec<String>` contains every
/// argument that will be passed to yt-dlp, **excluding** the binary
/// path itself and `--ffmpeg-location` (which depends on a runtime
/// filesystem lookup).
///
/// `has_ffmpeg` controls whether `--embed-thumbnail` is permitted in
/// audio-only mode (yt-dlp requires ffmpeg for that combination).
pub fn build_command_args(
    url: &str,
    options: &DownloadOptions,
    has_ffmpeg: bool,
    filename_suffix: &str,
) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();

    // Core flags that are always present.
    let cfg = crate::config::AppConfig::load();
    let concurrent = cfg.concurrent_fragments.clamp(1, 32).to_string();
    let buffer = format!("{}M", cfg.buffer_size_mb.clamp(1, 128));
    args.extend([
        "--newline".into(),
        "--progress-template".into(),
        "%(progress)j".into(),
        "-N".into(),
        concurrent,
        "--buffer-size".into(),
        buffer,
        "--no-abort-on-error".into(),
        "--continue".into(),
        "--no-warnings".into(),
        "--restrict-filenames".into(),
    ]);

    // Output template.
    args.push("-o".into());
    args.push(output_template_with_suffix(options, filename_suffix));

    // Embed metadata — requires ffmpeg.
    if options.embed_metadata && has_ffmpeg {
        args.push("--embed-metadata".into());
    }

    // Embed thumbnail — requires ffmpeg in audio-only mode.
    let embed_thumb =
        (has_ffmpeg || options.mode != DownloadMode::AudioOnly) && options.embed_thumbnail;
    if embed_thumb {
        args.push("--embed-thumbnail".into());
    }

    // Subtitles — --embed-subs requires ffmpeg, --write-subs does not.
    if options.download_subtitles {
        let langs = options.subtitle_languages.trim();
        args.push("--write-subs".into());
        if has_ffmpeg {
            args.push("--embed-subs".into());
        }
        args.extend([
            "--sub-langs".into(),
            (if langs.is_empty() { "all" } else { langs }).into(),
        ]);
    }

    // Rate limit.
    if let Some(rate) = options
        .limit_rate
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if is_valid_limit_rate(rate) {
            args.extend(["--limit-rate".into(), rate.into()]);
        } else {
            tracing::warn!(rate = %rate, "rejecting invalid limit_rate");
        }
    }

    // Proxy.
    if let Some(proxy) = options
        .proxy
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if is_valid_proxy(proxy) {
            args.extend(["--proxy".into(), proxy.into()]);
        } else {
            tracing::warn!(proxy = %proxy, "rejecting invalid proxy URL");
        }
    }

    // Download sections.
    if let Some(sec) = options
        .download_sections
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        match crate::util::validate_download_sections(sec) {
            Some(parts) => {
                for part in parts {
                    args.extend(["--download-sections".into(), part]);
                }
            }
            None => {
                tracing::error!(sections = %sec, "rejecting invalid download_sections");
            }
        }
    }

    // Playlist items.
    if let Some(items) = playlist_items_arg(&options.playlist_items) {
        args.extend(["--playlist-items".into(), items]);
    }

    // Format / quality selection.
    args.extend(format_selection_args(options, has_ffmpeg));

    // URL is always the last argument.
    args.push(url.into());

    args
}

/// Build the yt-dlp command with all selected options applied.
/// Accepts an optional filename suffix for auto-incrementing
/// duplicate filenames (e.g. " (1)", " (2)").
///
/// Returns `None` if the yt-dlp binary is not found.
fn build_command_with_suffix(
    url: &str,
    options: &DownloadOptions,
    filename_suffix: &str,
) -> Option<Command> {
    let yt_dlp_path = binaries::yt_dlp()?;
    let ffmpeg = binaries::ffmpeg();
    let has_ffmpeg = ffmpeg.is_some();

    // Check for ffprobe (needed for merge)
    if has_ffmpeg {
        let ffprobe = ffmpeg
            .as_ref()
            .unwrap()
            .parent()
            .unwrap_or(ffmpeg.as_ref().unwrap())
            .join("ffprobe.exe");
        if !ffprobe.exists() {
            tracing::warn!(
                "ffprobe.exe not found at {} — video+audio merge may fail! \
                 Please place ffprobe.exe next to ffmpeg.exe",
                ffprobe.display()
            );
        }
    }

    let mut cmd = Command::new(&yt_dlp_path);

    if let Some(ffmpeg_path) = &ffmpeg {
        let ffmpeg_dir = ffmpeg_path.parent().unwrap_or(ffmpeg_path);
        cmd.arg("--ffmpeg-location").arg(ffmpeg_dir);
        tracing::info!(ffmpeg_dir = %ffmpeg_dir.display(), "ffmpeg location set");
    } else {
        tracing::warn!("ffmpeg not found — downloads will use single-file format (lower quality, no merge)");
    }

    let args = build_command_args(url, options, has_ffmpeg, filename_suffix);
    tracing::info!(
        yt_dlp = %yt_dlp_path.display(),
        args = ?args,
        "yt-dlp command"
    );
    cmd.args(&args);

    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    Some(cmd)
}

/// A video format selector that respects the requested max height.
///
/// `quality` must be either `"best"` or a numeric height value (e.g.
/// `"1080"`). Non-numeric values are rejected with a warning and fall
/// back to `"best"` to prevent format-selector injection into yt-dlp.
fn video_selector(quality: &str) -> String {
    if quality == "best" {
        "bv*".to_string()
    } else if quality.chars().all(|c| c.is_ascii_digit()) && !quality.is_empty() {
        format!("bv*[height<={quality}]")
    } else {
        tracing::warn!(quality = %quality, "non-numeric video_quality, falling back to best");
        "bv*".to_string()
    }
}

/// Return the format/quality arguments for yt-dlp based on the selected
/// download mode. Pure function with no filesystem side-effects.
///
/// `has_ffmpeg` controls whether merge/extraction flags are used.
/// Without ffmpeg, yt-dlp cannot merge separate video+audio streams,
/// so we fall back to a single-file format selector (`b`).
pub fn format_selection_args(
    options: &DownloadOptions,
    has_ffmpeg: bool,
) -> Vec<String> {
    let mut args = Vec::new();
    match options.mode {
        DownloadMode::VideoAndAudio => {
            if has_ffmpeg {
                // Broad format selector chain:
                // 1. Best mp4 video + m4a audio (clean merge)
                // 2. Best mp4 video + any audio
                // 3. Best any video + any audio
                // 4. Best combined file
                let height = if options.video_quality == "best" {
                    String::new()
                } else if options.video_quality.chars().all(|c| c.is_ascii_digit())
                    && !options.video_quality.is_empty()
                {
                    format!("[height<={}]", options.video_quality)
                } else {
                    String::new()
                };
                args.extend([
                    "-f".into(),
                    format!("bv*[ext=mp4]{height}+ba[ext=m4a]/bv*[ext=mp4]{height}+ba/bv*{height}+ba/b"),
                    "--merge-output-format".into(),
                    options.format.clone(),
                ]);
            } else {
                // Without ffmpeg — try to get the highest quality combined
                // stream. YouTube's combined streams go up to 720p for some
                // videos. `b` alone often resolves to 360p.
                let selector = if options.video_quality == "best" {
                    "b[height>=720]/b[height>=480]/b".to_string()
                } else if options.video_quality.chars().all(|c| c.is_ascii_digit())
                    && !options.video_quality.is_empty()
                {
                    format!("b[height<={}]", options.video_quality)
                } else {
                    "b[height>=720]/b[height>=480]/b".to_string()
                };
                args.extend(["-f".into(), selector]);
            }
        }
        DownloadMode::AudioOnly => {
            if has_ffmpeg {
                args.extend([
                    "-x".into(),
                    "--audio-format".into(),
                    options.format.clone(),
                ]);
                if options.audio_quality != "best" {
                    args.extend(["--audio-quality".into(), options.audio_quality.clone()]);
                }
            } else {
                // Without ffmpeg — just download the best audio stream
                args.extend(["-f".into(), "ba".into()]);
            }
        }
        DownloadMode::VideoOnly => {
            args.extend(["-f".into(), video_selector(&options.video_quality)]);
            if has_ffmpeg && options.format != "mp4" {
                args.extend(["--recode-video".into(), options.format.clone()]);
            }
        }
    }
    args
}

/// Parse one line of yt-dlp output into a progress update, if it is one.
fn parse_progress_line(raw_line: &str) -> Option<ProgressUpdate> {
    let line = raw_line.trim();
    if line.starts_with('{') && line.ends_with('}') {
        let p: YtDlpProgressJson = serde_json::from_str(line).ok()?;
        let total = p.total_bytes.or(p.total_bytes_estimate).unwrap_or(0);
        let downloaded = p.downloaded_bytes.unwrap_or(0);
        let percent = if total > 0 {
            (downloaded as f32 / total as f32) * 100.0
        } else {
            0.0
        };
        let size_str = if total > 0 {
            format!("{} / {}", format_bytes(downloaded), format_bytes(total))
        } else {
            format_bytes(downloaded)
        };
        Some(ProgressUpdate {
            percent,
            speed: format_bytes_per_second(p.speed.unwrap_or(0.0)),
            eta: format_eta(p.eta.unwrap_or(0.0)),
            size_str,
            status: p.status.unwrap_or_else(|| "downloading".to_string()),
            actual_height: p.info_dict.as_ref().and_then(|i| i.height),
            format_id: p.info_dict.as_ref().and_then(|i| i.format_id.clone()),
            filepath: p.info_dict.as_ref().and_then(|i| i.filename.clone()),
        })
    } else if let Some(rest) = line.strip_prefix('[') {
        // Stage line like "[download] ..." -> show the stage name.
        let stage = rest.split(']').next().unwrap_or("downloading").to_string();
        Some(ProgressUpdate {
            status: stage,
            ..Default::default()
        })
    } else {
        None
    }
}

fn push_tail_line(tail: &Arc<Mutex<VecDeque<String>>>, line: String) {
    let mut tail = tail.lock().expect("stderr tail lock poisoned");
    if tail.len() == STDERR_TAIL_LINES {
        tail.pop_front();
    }
    tail.push_back(line);
}

fn tail_lines(tail: &Arc<Mutex<VecDeque<String>>>) -> Vec<String> {
    tail.lock()
        .expect("stderr tail lock poisoned")
        .iter()
        .cloned()
        .collect()
}

fn format_tail(tail: &[String]) -> String {
    if tail.is_empty() {
        String::new()
    } else {
        format!("\n\nLast yt-dlp diagnostics:\n{}", tail.join("\n"))
    }
}

/// Synchronous duplicate detection using a pre-known video title.
/// No yt-dlp call needed — uses the title from already-fetched metadata.
fn find_unique_suffix_from_title(title: &str, options: &DownloadOptions) -> String {
    if title.is_empty() {
        return String::new();
    }

    let dir = if options.output_dir.is_empty() {
        ".".to_string()
    } else {
        options.output_dir.clone()
    };

    let dir_path = std::path::Path::new(&dir);
    if !dir_path.exists() {
        tracing::info!(dir = %dir, "output dir does not exist, no conflict");
        return String::new();
    }

    // Check if any file in the output directory starts with this title
    let has_conflict = std::fs::read_dir(dir_path)
        .ok()
        .map(|entries| {
            entries.filter_map(|e| e.ok()).any(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with(title)
            })
        })
        .unwrap_or(false);

    if !has_conflict {
        tracing::info!(title = %title, "no filename conflict");
        return String::new();
    }

    tracing::info!(title = %title, "filename conflict detected");

    // Find next available suffix: (1), (2), etc.
    for i in 1..=999 {
        let suffix = format!(" ({i})");
        let candidate_name = format!("{title}{suffix}");
        let has_suffix_conflict = std::fs::read_dir(dir_path)
            .ok()
            .map(|entries| {
                entries.filter_map(|e| e.ok()).any(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .starts_with(&candidate_name)
                })
            })
            .unwrap_or(false);

        if !has_suffix_conflict {
            tracing::info!(suffix = %suffix, "using auto-increment suffix");
            return suffix;
        }
    }

    String::new()
}

/// Pre-flight check: get the video title and check if files with that
/// title already exist in the output directory. Returns a suffix like
/// " (1)" or "" if no conflict.
async fn find_unique_suffix(url: &str, options: &DownloadOptions) -> String {
    let Some(yt_dlp_path) = binaries::yt_dlp() else {
        return String::new();
    };

    // Get the video title via yt-dlp (fast, no format extraction needed)
    let mut cmd = tokio::process::Command::new(&yt_dlp_path);
    cmd.args([
        "--print", "title",
        "--no-warnings",
        "--flat-playlist",
        "--skip-download",
        url,
    ])
    .stdout(Stdio::piped())
    .stderr(Stdio::null())
    .kill_on_drop(true);

    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000);
    }

    let output = match tokio::time::timeout(
        std::time::Duration::from_secs(15),
        cmd.output(),
    )
    .await
    {
        Ok(Ok(output)) => output,
        _ => {
            tracing::warn!("pre-flight title check timed out");
            return String::new();
        }
    };

    if !output.status.success() {
        tracing::warn!("pre-flight title check failed");
        return String::new();
    }

    let title = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if title.is_empty() {
        return String::new();
    }

    let dir = if options.output_dir.is_empty() {
        ".".to_string()
    } else {
        options.output_dir.clone()
    };

    let dir_path = std::path::Path::new(&dir);
    if !dir_path.exists() {
        return String::new(); // output dir doesn't exist yet — no conflict
    }

    // Check if any file in the output directory starts with this title
    // (regardless of extension, since we don't know the exact extension yet)
    let has_conflict = std::fs::read_dir(dir_path)
        .ok()
        .map(|entries| {
            entries.filter_map(|e| e.ok()).any(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with(&title)
            })
        })
        .unwrap_or(false);

    if !has_conflict {
        tracing::info!(title = %title, "no filename conflict");
        return String::new();
    }

    tracing::info!(title = %title, "filename conflict detected");

    // Find next available suffix: (1), (2), etc.
    for i in 1..=999 {
        let suffix = format!(" ({i})");
        let candidate_name = format!("{title}{suffix}");
        let has_suffix_conflict = std::fs::read_dir(dir_path)
            .ok()
            .map(|entries| {
                entries.filter_map(|e| e.ok()).any(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .starts_with(&candidate_name)
                })
            })
            .unwrap_or(false);

        if !has_suffix_conflict {
            return suffix;
        }
    }

    String::new() // fallback
}

pub async fn start_download(
    url: String,
    options: DownloadOptions,
    tx: mpsc::Sender<ProgressUpdate>,
    cancel: &JobCancellation,
) -> Result<()> {
    start_download_with_title(url, options, tx, cancel, None).await
}

/// Start a download with an optional pre-known video title for
/// duplicate filename detection. When the title is provided, we
/// skip the yt-dlp pre-flight call and check the output directory
/// directly.
pub async fn start_download_with_title(
    url: String,
    options: DownloadOptions,
    tx: mpsc::Sender<ProgressUpdate>,
    cancel: &JobCancellation,
    video_title: Option<String>,
) -> Result<()> {
    // Pre-flight: check if output file already exists and auto-increment
    let suffix = if let Some(ref title) = video_title {
        find_unique_suffix_from_title(title, &options)
    } else {
        find_unique_suffix(&url, &options).await
    };
    if !suffix.is_empty() {
        tracing::info!(suffix = %suffix, "output file exists, using auto-increment suffix");
    }

    let mut child = build_command_with_suffix(&url, &options, &suffix)
        .context("yt-dlp not found — please update binaries in Settings")?
        .spawn()
        .context("failed to launch yt-dlp")?;
    let stdout = child.stdout.take().context("no stdout from yt-dlp")?;
    let stderr = child.stderr.take();
    let mut reader = BufReader::new(stdout).lines();
    let stderr_tail = Arc::new(Mutex::new(VecDeque::with_capacity(STDERR_TAIL_LINES)));
    let stderr_task = stderr.map(|stderr| {
        let tail = stderr_tail.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                push_tail_line(&tail, line);
            }
        })
    });

    loop {
        if cancel.is_cancelled() {
            kill_child(&mut child).await;
            if let Some(task) = &stderr_task {
                task.abort();
            }
            anyhow::bail!("Download cancelled.");
        }

        if cancel.is_paused() {
            kill_child(&mut child).await;
            if let Some(task) = &stderr_task {
                task.abort();
            }
            anyhow::bail!("Download paused.");
        }

        // Time-boxed read so the cancel flag is checked even during silence.
        let line = match tokio::time::timeout(POLL_INTERVAL, reader.next_line()).await {
            Ok(Ok(Some(line))) => line,
            Ok(Ok(None)) => break,
            Ok(Err(e)) => {
                tracing::warn!(?e, "transient stdout read error, continuing");
                continue;
            }
            Err(_) => continue, // timeout -> re-check cancel
        };

        if let Some(update) = parse_progress_line(line.trim()) {
            let _ = tx.send(update).await;
        }
    }

    if cancel.is_cancelled() {
        kill_child(&mut child).await;
        if let Some(task) = &stderr_task {
            task.abort();
        }
        anyhow::bail!("Download cancelled.");
    }

    if cancel.is_paused() {
        kill_child(&mut child).await;
        if let Some(task) = &stderr_task {
            task.abort();
        }
        anyhow::bail!("Download paused.");
    }

    let status = child.wait().await?;
    if let Some(task) = stderr_task {
        let _ = task.await;
    }
    let stderr_tail = tail_lines(&stderr_tail);
    anyhow::ensure!(
        status.success(),
        "Download failed with status: {status}{}",
        format_tail(&stderr_tail)
    );
    Ok(())
}

/// Terminate the yt-dlp child process and reap it.
async fn kill_child(child: &mut tokio::process::Child) {
    let _ = child.start_kill();
    let _ = child.wait().await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::options::DownloadOptions;

    #[test]
    fn formats_bytes() {
        assert_eq!(format_bytes(0), "Unknown size");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1536), "1.50 KB");
        assert_eq!(format_bytes(5 * 1024 * 1024), "5.00 MB");
    }

    #[test]
    fn formats_bytes_gb_and_beyond() {
        // ≥ 1 GB should be reported in GB, not MB.
        let g = format_bytes((1.5 * GB) as u64);
        assert!(g.ends_with(" GB"), "got {g}");
        // ≥ 1 TB should be reported in TB.
        let t = format_bytes((2.0 * TB) as u64);
        assert!(t.ends_with(" TB"), "got {t}");
    }

    #[test]
    fn formats_speed_and_eta() {
        assert_eq!(format_bytes_per_second(0.0), "0 B/s");
        assert_eq!(format_bytes_per_second(2.0 * 1024.0 * 1024.0), "2.00 MB/s");
        assert_eq!(format_eta(0.0), "Unknown");
        assert_eq!(format_eta(65.0), "01:05");
        assert_eq!(format_eta(3661.0), "01:01:01");
    }

    #[test]
    fn video_selector_respects_quality() {
        assert_eq!(video_selector("best"), "bv*");
        assert_eq!(video_selector("1080"), "bv*[height<=1080]");
        // Non-numeric quality must fall back to "best" to prevent injection.
        assert_eq!(video_selector("1080;--abort"), "bv*");
        assert_eq!(video_selector(""), "bv*");
        assert_eq!(video_selector("abc"), "bv*");
    }

    #[test]
    fn output_template_always_has_ext() {
        let mut o = DownloadOptions {
            output_dir: "C:/out".into(),
            filename_template: "%(title)s".into(),
            ..Default::default()
        };
        assert_eq!(output_template(&o), "C:/out/%(title)s.%(ext)s");

        o.filename_template = String::new();
        assert_eq!(output_template(&o), "C:/out/%(title)s.%(ext)s");

        o.filename_template = "%(title)s.%(ext)s".into();
        assert_eq!(output_template(&o), "C:/out/%(title)s.%(ext)s");
    }

    #[test]
    fn parses_json_progress() {
        let line = r#"{"downloaded_bytes":50,"total_bytes":100,"speed":1048576.0,"eta":30,"status":"downloading"}"#;
        let p = parse_progress_line(line).expect("progress");
        assert_eq!(p.percent, 50.0);
        assert_eq!(p.speed, "1.00 MB/s");
        assert_eq!(p.eta, "00:30");
        assert_eq!(p.size_str, "50 B / 100 B");
        assert!(p.filepath.is_none());
    }

    #[test]
    fn parses_filepath_from_progress_json() {
        let line = r#"{"downloaded_bytes":100,"total_bytes":100,"speed":0.0,"eta":0,"status":"finished","info_dict":{"filename":"C:/Videos/test.mp4"}}"#;
        let p = parse_progress_line(line).expect("progress");
        assert_eq!(p.filepath.as_deref(), Some("C:/Videos/test.mp4"));
    }

    #[test]
    fn parses_progress_without_info_dict() {
        let line = r#"{"downloaded_bytes":50,"total_bytes":100,"speed":500.0,"eta":10,"status":"downloading"}"#;
        let p = parse_progress_line(line).expect("progress");
        assert!(p.filepath.is_none());
        assert!(p.actual_height.is_none());
        assert!(p.format_id.is_none());
    }

    #[test]
    fn parses_filepath_with_format_info() {
        let line = r#"{"downloaded_bytes":100,"total_bytes":100,"speed":0.0,"eta":0,"status":"finished","info_dict":{"filename":"/tmp/out.mkv","height":1080,"format_id":"137"}}"#;
        let p = parse_progress_line(line).expect("progress");
        assert_eq!(p.filepath.as_deref(), Some("/tmp/out.mkv"));
        assert_eq!(p.actual_height, Some(1080));
        assert_eq!(p.format_id.as_deref(), Some("137"));
    }

    #[test]
    fn parses_whitespace_prefixed_json() {
        // yt-dlp may flush a leading space during a fast progress tick.
        let p = parse_progress_line(r#" {"downloaded_bytes":1,"total_bytes":10}"#);
        assert!(p.is_some(), "leading whitespace should be trimmed");
    }

    #[test]
    fn parses_stage_line() {
        let p = parse_progress_line("[ExtractAudio] Converting").expect("stage");
        assert_eq!(p.status, "ExtractAudio");
        assert_eq!(p.percent, 0.0);
    }

    #[test]
    fn ignores_plain_lines() {
        assert!(parse_progress_line("just some text").is_none());
    }

    #[test]
    fn formats_playlist_items() {
        assert_eq!(playlist_items_arg(&[]), None);
        assert_eq!(playlist_items_arg(&[3, 1, 3, 2]).as_deref(), Some("1,2,3"));
    }

    #[test]
    fn embed_thumbnail_disabled_for_audio_without_ffmpeg() {
        let opts = DownloadOptions {
            mode: DownloadMode::AudioOnly,
            format: "mp3".into(),
            embed_thumbnail: true,
            ..Default::default()
        };
        // No ffmpeg -> guard must disable embedding.
        assert!(!should_embed_thumbnail(&opts, None));
        // With ffmpeg present, embedding is fine.
        assert!(should_embed_thumbnail(
            &opts,
            Some(std::path::Path::new("/usr/bin/ffmpeg"))
        ));
    }

    #[test]
    fn embed_thumbnail_honours_user_toggle_for_video() {
        let mut opts = DownloadOptions {
            mode: DownloadMode::VideoAndAudio,
            embed_thumbnail: true,
            ..Default::default()
        };
        assert!(should_embed_thumbnail(&opts, None));
        opts.embed_thumbnail = false;
        assert!(!should_embed_thumbnail(&opts, None));
    }

    #[test]
    fn job_cancellation_is_per_job() {
        // Each job has its own token; cancelling one must not affect
        // the other.
        let a = JobCancellation::new();
        let b = JobCancellation::new();
        assert!(!a.is_cancelled());
        assert!(!b.is_cancelled());

        a.cancel();
        assert!(a.is_cancelled());
        assert!(!b.is_cancelled(), "per-job: b must stay untouched");

        b.cancel();
        assert!(a.is_cancelled());
        assert!(b.is_cancelled());

        a.reset();
        assert!(!a.is_cancelled());
        assert!(b.is_cancelled());
    }

    #[test]
    fn contains_traversal_detects_dotdot() {
        assert!(contains_traversal("../../etc"));
        assert!(contains_traversal("..\\..\\etc"));
        assert!(contains_traversal("foo/../../bar"));
        assert!(!contains_traversal("C:/Videos"));
        assert!(!contains_traversal("/home/user/Videos"));
        assert!(!contains_traversal("relative/path"));
    }

    #[test]
    fn sanitize_output_dir_rejects_traversal() {
        assert_eq!(sanitize_output_dir("../../etc"), ".");
        assert_eq!(sanitize_output_dir(".."), ".");
        assert_eq!(sanitize_output_dir(""), ".");
        assert_eq!(sanitize_output_dir("C:/Videos"), "C:/Videos");
        assert_eq!(sanitize_output_dir("/home/user"), "/home/user");
    }

    #[test]
    fn strip_format_specifiers_removes_ytdlp_tokens() {
        assert_eq!(strip_format_specifiers("%(title)s.%(ext)s"), ".");
        assert_eq!(
            strip_format_specifiers("hello_%(id)s_world"),
            "hello__world"
        );
        assert_eq!(strip_format_specifiers("plain"), "plain");
    }

    #[test]
    fn output_template_rejects_traversal_in_template() {
        let o = DownloadOptions {
            output_dir: "C:/out".into(),
            filename_template: "../../etc/passwd".into(),
            ..Default::default()
        };
        let result = output_template(&o);
        assert!(
            !result.contains("../../"),
            "traversal must be stripped: {result}"
        );
        assert!(
            result.starts_with("C:/out/"),
            "output_dir preserved: {result}"
        );
    }

    #[test]
    fn output_template_rejects_traversal_in_dir() {
        let o = DownloadOptions {
            output_dir: "../../etc".into(),
            filename_template: "%(title)s".into(),
            ..Default::default()
        };
        let result = output_template(&o);
        assert!(
            !result.contains("../../"),
            "traversal must be stripped: {result}"
        );
    }

    #[test]
    fn limit_rate_validation() {
        assert!(is_valid_limit_rate("100K"));
        assert!(is_valid_limit_rate("1.5M"));
        assert!(is_valid_limit_rate("500"));
        assert!(is_valid_limit_rate("10G"));
        assert!(!is_valid_limit_rate(""));
        assert!(!is_valid_limit_rate("K"));
        assert!(!is_valid_limit_rate("--flag"));
        assert!(!is_valid_limit_rate("100K --extra"));
        assert!(!is_valid_limit_rate("1.2.3M"));
    }

    #[test]
    fn proxy_validation() {
        assert!(is_valid_proxy("http://proxy.example.com:8080"));
        assert!(is_valid_proxy("https://proxy.example.com"));
        assert!(is_valid_proxy("socks5://localhost:1080"));
        assert!(is_valid_proxy("socks5h://proxy:1080"));
        assert!(!is_valid_proxy(""));
        assert!(!is_valid_proxy("not a url"));
        assert!(!is_valid_proxy("ftp://proxy.example.com"));
        assert!(!is_valid_proxy("--flag"));
    }

    // ------------------------------------------------------------------
    // Tests for build_command_args and format_selection_args
    // ------------------------------------------------------------------

    /// Helper: check that `args` contains `flag` somewhere.
    fn has_flag(args: &[String], flag: &str) -> bool {
        args.iter().any(|a| a == flag)
    }

    /// Helper: return the value immediately following `flag` in `args`.
    fn flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .map(|s| s.as_str())
    }

    fn default_video_options() -> DownloadOptions {
        DownloadOptions {
            output_dir: "/tmp/test".into(),
            embed_metadata: false,
            embed_thumbnail: false,
            ..Default::default()
        }
    }

    // 1. Default VideoAndAudio with best quality.
    #[test]
    fn build_args_video_and_audio_best_quality() {
        let opts = default_video_options();
        let args = build_command_args("https://youtube.com/watch?v=abc", &opts, true, "");

        assert!(has_flag(&args, "-f"));
        assert_eq!(
            flag_value(&args, "-f"),
            Some("bv*[ext=mp4]+ba[ext=m4a]/bv*[ext=mp4]+ba/bv*+ba/b")
        );
        assert_eq!(flag_value(&args, "--merge-output-format"), Some("mp4"));
    }

    // 2. AudioOnly mode.
    #[test]
    fn build_args_audio_only() {
        let opts = DownloadOptions {
            mode: DownloadMode::AudioOnly,
            format: "mp3".into(),
            output_dir: "/tmp/test".into(),
            embed_metadata: false,
            embed_thumbnail: false,
            ..Default::default()
        };
        let args = build_command_args("https://youtube.com/watch?v=abc", &opts, true, "");

        assert!(has_flag(&args, "-x"), "audio-only must include -x");
        assert_eq!(flag_value(&args, "--audio-format"), Some("mp3"));
        // Must NOT include a video format selector.
        assert!(
            !args.iter().any(|a| a.starts_with("bv*")),
            "audio-only must not include video selector"
        );
        // No --merge-output-format in audio mode.
        assert!(!has_flag(&args, "--merge-output-format"));
    }

    // 3. VideoOnly mode.
    #[test]
    fn build_args_video_only() {
        let opts = DownloadOptions {
            mode: DownloadMode::VideoOnly,
            format: "mp4".into(),
            output_dir: "/tmp/test".into(),
            embed_metadata: false,
            embed_thumbnail: false,
            ..Default::default()
        };
        let args = build_command_args("https://youtube.com/watch?v=abc", &opts, true, "");

        assert!(has_flag(&args, "-f"));
        assert_eq!(flag_value(&args, "-f"), Some("bv*"));
        // No --merge-output-format in video-only mode.
        assert!(!has_flag(&args, "--merge-output-format"));
        // mp4 format should NOT trigger --recode-video (mp4 is the default).
        assert!(!has_flag(&args, "--recode-video"));
    }

    // 3b. VideoOnly with non-mp4 format triggers --recode-video.
    #[test]
    fn build_args_video_only_non_mp4_recode() {
        let opts = DownloadOptions {
            mode: DownloadMode::VideoOnly,
            format: "webm".into(),
            output_dir: "/tmp/test".into(),
            embed_metadata: false,
            embed_thumbnail: false,
            ..Default::default()
        };
        let args = build_command_args("https://youtube.com/watch?v=abc", &opts, true, "");

        assert!(has_flag(&args, "--recode-video"));
        assert_eq!(flag_value(&args, "--recode-video"), Some("webm"));
    }

    // 4. VideoAndAudio with 1080p quality.
    #[test]
    fn build_args_video_and_audio_1080p() {
        let opts = DownloadOptions {
            mode: DownloadMode::VideoAndAudio,
            format: "mp4".into(),
            video_quality: "1080".into(),
            output_dir: "/tmp/test".into(),
            embed_metadata: false,
            embed_thumbnail: false,
            ..Default::default()
        };
        let args = build_command_args("https://youtube.com/watch?v=abc", &opts, true, "");

        assert_eq!(
            flag_value(&args, "-f"),
            Some("bv*[ext=mp4][height<=1080]+ba[ext=m4a]/bv*[ext=mp4][height<=1080]+ba/bv*[height<=1080]+ba/b"),
            "1080p quality must use height filter"
        );
        assert_eq!(flag_value(&args, "--merge-output-format"), Some("mp4"));
    }

    // 5. Subtitles enabled.
    #[test]
    fn build_args_subtitles_enabled() {
        let opts = DownloadOptions {
            download_subtitles: true,
            subtitle_languages: "en,fr".into(),
            output_dir: "/tmp/test".into(),
            embed_metadata: false,
            embed_thumbnail: false,
            ..Default::default()
        };
        let args = build_command_args("https://youtube.com/watch?v=abc", &opts, true, "");

        assert!(has_flag(&args, "--write-subs"));
        assert!(has_flag(&args, "--embed-subs"));
        assert_eq!(flag_value(&args, "--sub-langs"), Some("en,fr"));
    }

    // 5b. Subtitles with empty languages default to "all".
    #[test]
    fn build_args_subtitles_empty_langs_default_to_all() {
        let opts = DownloadOptions {
            download_subtitles: true,
            subtitle_languages: "".into(),
            output_dir: "/tmp/test".into(),
            embed_metadata: false,
            embed_thumbnail: false,
            ..Default::default()
        };
        let args = build_command_args("https://youtube.com/watch?v=abc", &opts, true, "");

        assert_eq!(flag_value(&args, "--sub-langs"), Some("all"));
    }

    // 6. embed_metadata flag.
    #[test]
    fn build_args_embed_metadata() {
        let opts = DownloadOptions {
            embed_metadata: true,
            output_dir: "/tmp/test".into(),
            embed_thumbnail: false,
            ..Default::default()
        };
        let args = build_command_args("https://youtube.com/watch?v=abc", &opts, true, "");
        assert!(has_flag(&args, "--embed-metadata"));

        // Disabled:
        let opts2 = DownloadOptions {
            embed_metadata: false,
            output_dir: "/tmp/test".into(),
            embed_thumbnail: false,
            ..Default::default()
        };
        let args2 = build_command_args("https://youtube.com/watch?v=abc", &opts2, true, "");
        assert!(!has_flag(&args2, "--embed-metadata"));
    }

    // 7. limit_rate.
    #[test]
    fn build_args_limit_rate() {
        let opts = DownloadOptions {
            limit_rate: Some("1.5M".into()),
            output_dir: "/tmp/test".into(),
            embed_metadata: false,
            embed_thumbnail: false,
            ..Default::default()
        };
        let args = build_command_args("https://youtube.com/watch?v=abc", &opts, true, "");

        assert!(has_flag(&args, "--limit-rate"));
        assert_eq!(flag_value(&args, "--limit-rate"), Some("1.5M"));
    }

    // 7b. Invalid limit_rate is rejected (no --limit-rate in args).
    #[test]
    fn build_args_invalid_limit_rate_rejected() {
        let opts = DownloadOptions {
            limit_rate: Some("--evil-flag".into()),
            output_dir: "/tmp/test".into(),
            embed_metadata: false,
            embed_thumbnail: false,
            ..Default::default()
        };
        let args = build_command_args("https://youtube.com/watch?v=abc", &opts, true, "");
        assert!(!has_flag(&args, "--limit-rate"));
    }

    // 8. proxy.
    #[test]
    fn build_args_proxy() {
        let opts = DownloadOptions {
            proxy: Some("http://proxy.example.com:8080".into()),
            output_dir: "/tmp/test".into(),
            embed_metadata: false,
            embed_thumbnail: false,
            ..Default::default()
        };
        let args = build_command_args("https://youtube.com/watch?v=abc", &opts, true, "");

        assert!(has_flag(&args, "--proxy"));
        assert_eq!(
            flag_value(&args, "--proxy"),
            Some("http://proxy.example.com:8080")
        );
    }

    // 8b. Invalid proxy is rejected.
    #[test]
    fn build_args_invalid_proxy_rejected() {
        let opts = DownloadOptions {
            proxy: Some("ftp://not-allowed".into()),
            output_dir: "/tmp/test".into(),
            embed_metadata: false,
            embed_thumbnail: false,
            ..Default::default()
        };
        let args = build_command_args("https://youtube.com/watch?v=abc", &opts, true, "");
        assert!(!has_flag(&args, "--proxy"));
    }

    // 9. Always-present core flags.
    #[test]
    fn build_args_always_includes_core_flags() {
        let opts = default_video_options();
        let args = build_command_args("https://youtube.com/watch?v=abc", &opts, false, "");

        assert!(has_flag(&args, "--newline"));
        assert!(has_flag(&args, "--progress-template"));
        assert_eq!(
            flag_value(&args, "--progress-template"),
            Some("%(progress)j")
        );
        assert!(has_flag(&args, "--no-abort-on-error"));
        assert!(has_flag(&args, "--continue"));
        assert!(has_flag(&args, "--no-warnings"));
        assert_eq!(flag_value(&args, "-N"), Some("8"));
        assert_eq!(flag_value(&args, "--buffer-size"), Some("16M"));
    }

    // URL is always the last argument.
    #[test]
    fn build_args_url_is_last() {
        let opts = default_video_options();
        let url = "https://youtube.com/watch?v=test123";
        let args = build_command_args(url, &opts, true, "");
        assert_eq!(args.last().map(|s| s.as_str()), Some(url));
    }

    // Output template is included.
    #[test]
    fn build_args_includes_output_template() {
        let opts = DownloadOptions {
            output_dir: "/home/user/Videos".into(),
            filename_template: "%(title)s.%(ext)s".into(),
            embed_metadata: false,
            embed_thumbnail: false,
            ..Default::default()
        };
        let args = build_command_args("https://youtube.com/watch?v=abc", &opts, true, "");
        assert!(has_flag(&args, "-o"));
        assert_eq!(
            flag_value(&args, "-o"),
            Some("/home/user/Videos/%(title)s.%(ext)s")
        );
    }

    // Embed thumbnail in video mode does not require ffmpeg.
    #[test]
    fn build_args_embed_thumbnail_video_no_ffmpeg() {
        let opts = DownloadOptions {
            mode: DownloadMode::VideoAndAudio,
            embed_thumbnail: true,
            output_dir: "/tmp/test".into(),
            embed_metadata: false,
            ..Default::default()
        };
        let args = build_command_args("https://youtube.com/watch?v=abc", &opts, false, "");
        assert!(
            has_flag(&args, "--embed-thumbnail"),
            "video mode should embed thumbnail even without ffmpeg"
        );
    }

    // Embed thumbnail in audio-only mode requires ffmpeg.
    #[test]
    fn build_args_embed_thumbnail_audio_requires_ffmpeg() {
        let opts = DownloadOptions {
            mode: DownloadMode::AudioOnly,
            format: "mp3".into(),
            embed_thumbnail: true,
            output_dir: "/tmp/test".into(),
            embed_metadata: false,
            ..Default::default()
        };

        // Without ffmpeg: must NOT include --embed-thumbnail.
        let args_no_ffmpeg = build_command_args("https://youtube.com/watch?v=abc", &opts, false, "");
        assert!(
            !has_flag(&args_no_ffmpeg, "--embed-thumbnail"),
            "audio-only without ffmpeg must not embed thumbnail"
        );

        // With ffmpeg: must include --embed-thumbnail.
        let args_with_ffmpeg = build_command_args("https://youtube.com/watch?v=abc", &opts, true, "");
        assert!(
            has_flag(&args_with_ffmpeg, "--embed-thumbnail"),
            "audio-only with ffmpeg should embed thumbnail"
        );
    }

    // Playlist items are included when non-empty.
    #[test]
    fn build_args_playlist_items() {
        let opts = DownloadOptions {
            playlist_items: vec![1, 3, 5],
            output_dir: "/tmp/test".into(),
            embed_metadata: false,
            embed_thumbnail: false,
            ..Default::default()
        };
        let args = build_command_args("https://youtube.com/playlist?list=PLtest", &opts, true, "");
        assert!(has_flag(&args, "--playlist-items"));
        assert_eq!(flag_value(&args, "--playlist-items"), Some("1,3,5"));
    }

    // Download sections with valid input.
    #[test]
    fn build_args_download_sections() {
        let opts = DownloadOptions {
            download_sections: Some("00:01:00-00:02:00".into()),
            output_dir: "/tmp/test".into(),
            embed_metadata: false,
            embed_thumbnail: false,
            ..Default::default()
        };
        let args = build_command_args("https://youtube.com/watch?v=abc", &opts, true, "");
        assert!(has_flag(&args, "--download-sections"));
    }

    // AudioOnly with non-best audio quality.
    #[test]
    fn build_args_audio_only_custom_quality() {
        let opts = DownloadOptions {
            mode: DownloadMode::AudioOnly,
            format: "mp3".into(),
            audio_quality: "192K".into(),
            output_dir: "/tmp/test".into(),
            embed_metadata: false,
            embed_thumbnail: false,
            ..Default::default()
        };
        let args = build_command_args("https://youtube.com/watch?v=abc", &opts, true, "");
        assert!(has_flag(&args, "--audio-quality"));
        assert_eq!(flag_value(&args, "--audio-quality"), Some("192K"));
    }

    // AudioOnly with best audio quality omits --audio-quality.
    #[test]
    fn build_args_audio_only_best_quality_omits_flag() {
        let opts = DownloadOptions {
            mode: DownloadMode::AudioOnly,
            format: "mp3".into(),
            audio_quality: "best".into(),
            output_dir: "/tmp/test".into(),
            embed_metadata: false,
            embed_thumbnail: false,
            ..Default::default()
        };
        let args = build_command_args("https://youtube.com/watch?v=abc", &opts, true, "");
        assert!(
            !has_flag(&args, "--audio-quality"),
            "best audio quality should omit --audio-quality"
        );
    }

    // format_selection_args unit tests.
    #[test]
    fn format_selection_video_and_audio() {
        let opts = DownloadOptions {
            mode: DownloadMode::VideoAndAudio,
            format: "mkv".into(),
            video_quality: "720".into(),
            ..Default::default()
        };
        let args = format_selection_args(&opts, true);
        assert!(has_flag(&args, "-f"));
        assert_eq!(
            flag_value(&args, "-f"),
            Some("bv*[ext=mp4][height<=720]+ba[ext=m4a]/bv*[ext=mp4][height<=720]+ba/bv*[height<=720]+ba/b")
        );
        assert_eq!(flag_value(&args, "--merge-output-format"), Some("mkv"));
    }

    #[test]
    fn format_selection_audio_only() {
        let opts = DownloadOptions {
            mode: DownloadMode::AudioOnly,
            format: "wav".into(),
            audio_quality: "best".into(),
            ..Default::default()
        };
        let args = format_selection_args(&opts, true);
        assert!(has_flag(&args, "-x"));
        assert_eq!(flag_value(&args, "--audio-format"), Some("wav"));
        assert!(!has_flag(&args, "--audio-quality"));
    }

    #[test]
    fn format_selection_video_only() {
        let opts = DownloadOptions {
            mode: DownloadMode::VideoOnly,
            format: "mp4".into(),
            video_quality: "best".into(),
            ..Default::default()
        };
        let args = format_selection_args(&opts, true);
        assert_eq!(flag_value(&args, "-f"), Some("bv*"));
        assert!(!has_flag(&args, "--recode-video"));
    }

    // No args leak when limit_rate / proxy / sections are empty strings.
    #[test]
    fn build_args_empty_optional_strings_ignored() {
        let opts = DownloadOptions {
            limit_rate: Some("".into()),
            proxy: Some("  ".into()),
            download_sections: Some("".into()),
            output_dir: "/tmp/test".into(),
            embed_metadata: false,
            embed_thumbnail: false,
            ..Default::default()
        };
        let args = build_command_args("https://youtube.com/watch?v=abc", &opts, true, "");
        assert!(!has_flag(&args, "--limit-rate"));
        assert!(!has_flag(&args, "--proxy"));
        assert!(!has_flag(&args, "--download-sections"));
    }

    // None optional fields produce no flags.
    #[test]
    fn build_args_none_optionals_ignored() {
        let opts = DownloadOptions {
            limit_rate: None,
            proxy: None,
            download_sections: None,
            playlist_items: vec![],
            output_dir: "/tmp/test".into(),
            embed_metadata: false,
            embed_thumbnail: false,
            ..Default::default()
        };
        let args = build_command_args("https://youtube.com/watch?v=abc", &opts, true, "");
        assert!(!has_flag(&args, "--limit-rate"));
        assert!(!has_flag(&args, "--proxy"));
        assert!(!has_flag(&args, "--download-sections"));
        assert!(!has_flag(&args, "--playlist-items"));
    }

    // Full integration-ish test: all options enabled at once.
    #[test]
    fn build_args_all_options_combined() {
        let opts = DownloadOptions {
            mode: DownloadMode::VideoAndAudio,
            format: "mkv".into(),
            video_quality: "1080".into(),
            audio_quality: "best".into(),
            codec: "best".into(),
            output_dir: "/tmp/out".into(),
            embed_metadata: true,
            embed_thumbnail: true,
            download_subtitles: true,
            subtitle_languages: "en".into(),
            limit_rate: Some("5M".into()),
            proxy: Some("socks5://localhost:1080".into()),
            filename_template: "%(title)s.%(ext)s".into(),
            download_sections: None,
            playlist_items: vec![1, 2],
        };
        let args = build_command_args("https://youtube.com/watch?v=all", &opts, true, "");

        // Core flags
        assert!(has_flag(&args, "--newline"));
        assert!(has_flag(&args, "--continue"));
        // Options
        assert!(has_flag(&args, "--embed-metadata"));
        assert!(has_flag(&args, "--embed-thumbnail"));
        assert!(has_flag(&args, "--write-subs"));
        assert!(has_flag(&args, "--embed-subs"));
        assert_eq!(flag_value(&args, "--sub-langs"), Some("en"));
        assert_eq!(flag_value(&args, "--limit-rate"), Some("5M"));
        assert_eq!(
            flag_value(&args, "--proxy"),
            Some("socks5://localhost:1080")
        );
        assert_eq!(flag_value(&args, "--playlist-items"), Some("1,2"));
        // Format
        assert_eq!(
            flag_value(&args, "-f"),
            Some("bv*[ext=mp4][height<=1080]+ba[ext=m4a]/bv*[ext=mp4][height<=1080]+ba/bv*[height<=1080]+ba/b")
        );
        assert_eq!(flag_value(&args, "--merge-output-format"), Some("mkv"));
        // URL last
        assert_eq!(
            args.last().map(|s| s.as_str()),
            Some("https://youtube.com/watch?v=all")
        );
    }
}
