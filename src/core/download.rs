use crate::ui::options::{DownloadMode, DownloadOptions};
use anyhow::{Context, Result};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;

#[derive(Debug, Clone)]
pub struct ProgressUpdate {
    pub percent: f32,
    pub status: String,
}

pub async fn start_download(
    url: String,
    options: DownloadOptions,
    tx: mpsc::Sender<ProgressUpdate>,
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
       .arg("%(progress._percent_str)s")
       .arg("-N").arg("4") // 4 concurrent fragments for speed
       .arg("-o")
       .arg(format!("{}/%(title)s.%(ext)s", options.output_dir));

    if ffmpeg_path.exists() {
        cmd.arg("--ffmpeg-location").arg(ffmpeg_path.to_string_lossy().to_string());
    }

    if options.embed_metadata {
        cmd.arg("--embed-metadata");
    }

    if options.download_subtitles {
        cmd.arg("--write-subs").arg("--embed-subs").arg("--sub-langs").arg("all");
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
            // Remux if needed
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

    while let Ok(Some(line)) = reader.next_line().await {
        let line = line.trim();
        if line.ends_with('%') {
            let val_str = line.trim_end_matches('%').trim();
            if let Ok(percent) = val_str.parse::<f32>() {
                let _ = tx
                    .send(ProgressUpdate {
                        percent,
                        status: "Downloading...".to_string(),
                    })
                    .await;
            }
        }
    }

    let status = child.wait().await?;
    if !status.success() {
        anyhow::bail!("Download failed with status: {}", status);
    }

    Ok(())
}
