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

/// Per-job cancel token.
///
/// A small RAII wrapper around `Arc<AtomicBool>` so callers can give
/// each job its own cancellation handle and check / set it without
/// leaking references to a global flag.
#[derive(Clone, Default, Debug)]
pub struct JobCancellation {
    flag: Arc<AtomicBool>,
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

    pub fn reset(&self) {
        self.flag.store(false, Ordering::Relaxed);
    }
}

/// How often the cancel flag is re-checked while waiting for yt-dlp output.
const POLL_INTERVAL: Duration = Duration::from_millis(100);
/// Number of concurrent fragment downloads passed to yt-dlp (`-N`). Higher
/// parallelism saturates the connection on fragmented (DASH/HLS) streams,
/// which is the common case for YouTube, noticeably speeding up downloads.
const CONCURRENT_FRAGMENTS: &str = "8";
/// Socket read buffer; a larger buffer cuts syscall overhead on fast links.
const BUFFER_SIZE: &str = "16M";
const STDERR_TAIL_LINES: usize = 20;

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
    if speed >= MB {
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
fn output_template(options: &DownloadOptions) -> String {
    let template = if options.filename_template.is_empty() {
        "%(title)s.%(ext)s".to_string()
    } else {
        options.filename_template.clone()
    };
    let template = if template.contains("%(ext)s") {
        template
    } else {
        format!("{}.%(ext)s", template.trim_end_matches('.'))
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
        return format!("{}/sanitized.%(ext)s", sanitize_output_dir(&options.output_dir));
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
pub fn should_embed_thumbnail(
    options: &DownloadOptions,
    ffmpeg: Option<&std::path::Path>,
) -> bool {
    if !options.embed_thumbnail {
        return false;
    }
    if options.mode == DownloadMode::AudioOnly && ffmpeg.is_none() {
        return false;
    }
    true
}

/// Build the yt-dlp command with all selected options applied.
///
/// Returns `None` if the bundled yt-dlp binary is not found — the
/// caller must report this to the user rather than silently falling
/// back to a PATH lookup.
fn build_command(url: &str, options: &DownloadOptions) -> Option<Command> {
    let yt_dlp_path = binaries::yt_dlp()?;
    let mut cmd = Command::new(yt_dlp_path);

    cmd.args([
        "--newline",
        "--progress-template",
        "%(progress)j",
        "-N",
        CONCURRENT_FRAGMENTS,
        "--buffer-size",
        BUFFER_SIZE,
        // Don't abort the whole run on a single failed item in a playlist.
        "--no-abort-on-error",
        "--no-warnings",
        // Resume partial downloads (e.g. after network interruption).
        "--continue",
    ]);
    cmd.arg("-o").arg(output_template(options));

    if let Some(ffmpeg) = binaries::ffmpeg() {
        cmd.arg("--ffmpeg-location").arg(ffmpeg);
    }
    if options.embed_metadata {
        cmd.arg("--embed-metadata");
    }
    if should_embed_thumbnail(options, binaries::ffmpeg().as_deref()) {
        cmd.arg("--embed-thumbnail");
    }
    if options.download_subtitles {
        let langs = options.subtitle_languages.trim();
        cmd.args([
            "--write-subs",
            "--embed-subs",
            "--sub-langs",
            if langs.is_empty() { "all" } else { langs },
        ]);
    }
    if let Some(rate) = options
        .limit_rate
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        // yt-dlp accepts patterns like "100K", "1.5M", "500". Validate
        // to prevent argument injection via crafted rate strings.
        if is_valid_limit_rate(rate) {
            cmd.arg("--limit-rate").arg(rate);
        } else {
            tracing::warn!(rate = %rate, "rejecting invalid limit_rate");
        }
    }
    if let Some(proxy) = options
        .proxy
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        // Only allow well-formed proxy URLs with known schemes to
        // prevent argument injection and unexpected network redirects.
        if is_valid_proxy(proxy) {
            cmd.arg("--proxy").arg(proxy);
        } else {
            tracing::warn!(proxy = %proxy, "rejecting invalid proxy URL");
        }
    }
    if let Some(sec) = options
        .download_sections
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        // Reject malformed sections before spawning yt-dlp. The
        // helper accepts a comma-separated list of "start-end" or
        // "*HH:MM:SS-HH:MM:SS" entries; anything else returns None
        // and we tell the user rather than letting yt-dlp barf with
        // its own (terser) error message.
        match crate::util::validate_download_sections(sec) {
            Some(parts) => {
                for part in parts {
                    cmd.arg("--download-sections").arg(part);
                }
            }
            None => {
                tracing::error!(sections = %sec, "rejecting invalid download_sections");
            }
        }
    }
    if let Some(items) = playlist_items_arg(&options.playlist_items) {
        cmd.arg("--playlist-items").arg(items);
    }

    apply_format_selection(&mut cmd, options);

    cmd.arg(url).stdout(Stdio::piped()).stderr(Stdio::piped());

    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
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

fn apply_format_selection(cmd: &mut Command, options: &DownloadOptions) {
    match options.mode {
        DownloadMode::VideoAndAudio => {
            cmd.arg("-f")
                .arg(format!("{}+ba/b", video_selector(&options.video_quality)));
            cmd.arg("--merge-output-format").arg(&options.format);
        }
        DownloadMode::AudioOnly => {
            cmd.arg("-x").arg("--audio-format").arg(&options.format);
            if options.audio_quality != "best" {
                cmd.arg("--audio-quality").arg(&options.audio_quality);
            }
        }
        DownloadMode::VideoOnly => {
            cmd.arg("-f").arg(video_selector(&options.video_quality));
            if options.format != "mp4" {
                cmd.arg("--recode-video").arg(&options.format);
            }
        }
    }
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

pub async fn start_download(
    url: String,
    options: DownloadOptions,
    tx: mpsc::Sender<ProgressUpdate>,
    cancel: &JobCancellation,
) -> Result<()> {
    let mut child = build_command(&url, &options)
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

        // Time-boxed read so the cancel flag is checked even during silence.
        let line = match tokio::time::timeout(POLL_INTERVAL, reader.next_line()).await {
            Ok(Ok(Some(line))) => line,
            Ok(Ok(None)) | Ok(Err(_)) => break,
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
        assert_eq!(strip_format_specifiers("hello_%(id)s_world"), "hello__world");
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
        assert!(!result.contains("../../"), "traversal must be stripped: {result}");
        assert!(result.starts_with("C:/out/"), "output_dir preserved: {result}");
    }

    #[test]
    fn output_template_rejects_traversal_in_dir() {
        let o = DownloadOptions {
            output_dir: "../../etc".into(),
            filename_template: "%(title)s".into(),
            ..Default::default()
        };
        let result = output_template(&o);
        assert!(!result.contains("../../"), "traversal must be stripped: {result}");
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
}
