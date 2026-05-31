use crate::ui::options::{DownloadMode, DownloadOptions};
use anyhow::{Context, Result};
use serde::Deserialize;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;

#[derive(Debug, Clone)]
pub struct ProgressUpdate {
    pub percent: f32,
    pub speed: String,
    pub eta: String,
    pub size_str: String,
    pub status: String,
}

#[derive(Deserialize, Debug)]
struct YtDlpProgressJson {
    downloaded_bytes: Option<u64>,
    total_bytes: Option<u64>,
    total_bytes_estimate: Option<u64>,
    speed: Option<f64>,
    eta: Option<f64>,
    status: Option<String>,
}

fn format_bytes(bytes: u64) -> String {
    if bytes == 0 {
        return "Unknown size".to_string();
    }
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;

    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.2} KB", b / KB)
    } else {
        format!("{} B", bytes)
    }
}

fn format_bytes_per_second(speed: f64) -> String {
    if speed <= 0.0 {
        return "0 B/s".to_string();
    }
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;

    if speed >= MB {
        format!("{:.2} MB/s", speed / MB)
    } else if speed >= KB {
        format!("{:.2} KB/s", speed / KB)
    } else {
        format!("{:.0} B/s", speed)
    }
}

fn format_eta(eta: f64) -> String {
    if eta <= 0.0 {
        return "Unknown".to_string();
    }
    let s = eta as u64;
    let hours = s / 3600;
    let mins = (s % 3600) / 60;
    let secs = s % 60;

    if hours > 0 {
        format!("{:02}:{:02}:{:02}", hours, mins, secs)
    } else {
        format!("{:02}:{:02}", mins, secs)
    }
}

pub async fn start_download(
    url: String,
    options: DownloadOptions,
    tx: mpsc::Sender<ProgressUpdate>,
    cancel_flag: Arc<AtomicBool>,
) -> Result<()> {
    let exe_path = std::env::current_exe()?;
    let bin_dir = exe_path.parent().context("No parent dir")?.join("bin");

    let yt_dlp_path = bin_dir.join("yt-dlp.exe");
    let yt_dlp_cmd = if yt_dlp_path.exists() {
        yt_dlp_path.to_string_lossy().to_string()
    } else {
        "yt-dlp".to_string()
    };

    let ffmpeg_path = bin_dir.join("ffmpeg.exe");

    let mut cmd = Command::new(yt_dlp_cmd);

    // Base arguments
    cmd.arg("--newline")
       .arg("--progress-template")
       .arg("%(progress)j")
       .arg("-N").arg("4"); // 4 concurrent fragments for speed

    // Custom filename template
    let template = if options.filename_template.is_empty() {
        "%(title)s.%(ext)s".to_string()
    } else {
        options.filename_template.clone()
    };
    let final_template = if !template.contains("%(ext)s") {
        let trimmed = template.trim_end_matches('.');
        format!("{}.%(ext)s", trimmed)
    } else {
        template
    };
    cmd.arg("-o").arg(format!("{}/{}", options.output_dir, final_template));

    if ffmpeg_path.exists() {
        cmd.arg("--ffmpeg-location").arg(ffmpeg_path.to_string_lossy().to_string());
    }

    if options.embed_metadata {
        cmd.arg("--embed-metadata");
    }

    if options.embed_thumbnail {
        cmd.arg("--embed-thumbnail");
    }

    if options.download_subtitles {
        cmd.arg("--write-subs").arg("--embed-subs").arg("--sub-langs").arg("all");
    }

    if let Some(rate) = &options.limit_rate {
        if !rate.trim().is_empty() {
            cmd.arg("--limit-rate").arg(rate.trim());
        }
    }

    if let Some(proxy) = &options.proxy {
        if !proxy.trim().is_empty() {
            cmd.arg("--proxy").arg(proxy.trim());
        }
    }

    if let Some(sections) = &options.download_sections {
        if !sections.trim().is_empty() {
            cmd.arg("--download-sections").arg(sections.trim());
        }
    }

    // Format selection based on mode
    match options.mode {
        DownloadMode::VideoAndAudio => {
            let mut format_str = String::new();
            if options.video_quality != "best" {
                format_str.push_str(&format!("bv*[height<={}]", options.video_quality));
            } else {
                format_str.push_str("bv*");
            }
            format_str.push_str("+ba/b");
            cmd.arg("-f").arg(format_str);
            cmd.arg("--merge-output-format").arg(&options.format);
        }
        DownloadMode::AudioOnly => {
            cmd.arg("-x").arg("--audio-format").arg(&options.format);
            if options.audio_quality != "best" {
                cmd.arg("--audio-quality").arg(&options.audio_quality);
            }
        }
        DownloadMode::VideoOnly => {
            let mut format_str = String::new();
            if options.video_quality != "best" {
                format_str.push_str(&format!("bv*[height<={}]", options.video_quality));
            } else {
                format_str.push_str("bv*");
            }
            cmd.arg("-f").arg(format_str);
            if options.format != "mp4" {
                cmd.arg("--recode-video").arg(&options.format);
            }
        }
    }

    cmd.arg(&url);
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());

    #[cfg(windows)]
    {
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }

    let mut child = cmd.spawn()?;
    let stdout = child.stdout.take().context("No stdout")?;
    let mut reader = BufReader::new(stdout).lines();

    loop {
        // Cooperative cancellation: kill the child process if requested.
        if cancel_flag.load(Ordering::Relaxed) {
            let _ = child.start_kill();
            let _ = child.wait().await;
            anyhow::bail!("Download cancelled.");
        }

        // Poll the next line with a timeout so the cancel flag is checked
        // even when yt-dlp emits no output for a while.
        let line = match tokio::time::timeout(Duration::from_millis(250), reader.next_line()).await {
            Ok(Ok(Some(line))) => line,
            Ok(Ok(None)) => break,
            Ok(Err(_)) => break,
            Err(_) => continue, // timeout, re-check cancel flag
        };
        let line = line.trim();
        if line.starts_with('{') && line.ends_with('}') {
            if let Ok(prog_json) = serde_json::from_str::<YtDlpProgressJson>(line) {
                let total = prog_json.total_bytes.or(prog_json.total_bytes_estimate).unwrap_or(0);
                let downloaded = prog_json.downloaded_bytes.unwrap_or(0);
                let percent = if total > 0 {
                    (downloaded as f32 / total as f32) * 100.0
                } else {
                    0.0
                };
                let speed_val = prog_json.speed.unwrap_or(0.0);
                let speed_str = format_bytes_per_second(speed_val);
                let eta_val = prog_json.eta.unwrap_or(0.0);
                let eta_str = format_eta(eta_val);
                let size_str = if total > 0 {
                    format!("{} / {}", format_bytes(downloaded), format_bytes(total))
                } else {
                    format_bytes(downloaded)
                };
                let status_str = prog_json.status.unwrap_or_else(|| "downloading".to_string());

                let _ = tx
                    .send(ProgressUpdate {
                        percent,
                        speed: speed_str,
                        eta: eta_str,
                        size_str,
                        status: status_str,
                    })
                    .await;
            }
        } else if line.starts_with('[') {
            let stage = if let Some(end_idx) = line.find(']') {
                line[1..end_idx].to_string()
            } else {
                "downloading".to_string()
            };
            let _ = tx
                .send(ProgressUpdate {
                    percent: 0.0,
                    speed: "".to_string(),
                    eta: "".to_string(),
                    size_str: "".to_string(),
                    status: stage,
                })
                .await;
        }
    }

    if cancel_flag.load(Ordering::Relaxed) {
        let _ = child.start_kill();
        let _ = child.wait().await;
        anyhow::bail!("Download cancelled.");
    }

    let status = child.wait().await?;
    if !status.success() {
        anyhow::bail!("Download failed with status: {}", status);
    }

    Ok(())
}
