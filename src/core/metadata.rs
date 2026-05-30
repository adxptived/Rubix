use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::process::Stdio;
use tokio::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoFormat {
    pub format_id: String,
    pub ext: String,
    pub resolution: Option<String>,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    pub height: Option<u32>,
    pub fps: Option<f32>,
    pub abr: Option<f32>,
    pub vbr: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaylistEntry {
    pub id: String,
    pub title: String,
    pub url: Option<String>,
    pub duration: Option<f64>,
    pub uploader: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoMetadata {
    #[serde(rename = "_type")]
    pub type_name: Option<String>,
    pub id: Option<String>,
    pub title: String,
    pub uploader: Option<String>,
    pub duration: Option<f64>,
    pub thumbnail: Option<String>,
    pub formats: Option<Vec<VideoFormat>>,
    pub entries: Option<Vec<PlaylistEntry>>,
}

pub async fn fetch_metadata(url: &str) -> Result<VideoMetadata> {
    let exe_path = std::env::current_exe()?;
    let bin_dir = exe_path.parent().context("No parent dir")?.join("bin");

    let yt_dlp_path = bin_dir.join("yt-dlp.exe");
    let yt_dlp_cmd = if yt_dlp_path.exists() {
        yt_dlp_path.to_string_lossy().to_string()
    } else {
        "yt-dlp".to_string()
    };

    let mut cmd = Command::new(yt_dlp_cmd);
    cmd.arg("--dump-single-json")
        .arg("--flat-playlist")
        .arg(url)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(windows)]
    {
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }

    let output = cmd.output().await?;

    if !output.status.success() {
        let err_str = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("yt-dlp error: {}", err_str);
    }

    let json_str = String::from_utf8_lossy(&output.stdout);
    let metadata: VideoMetadata = serde_json::from_str(&json_str)?;

    Ok(metadata)
}

pub async fn fetch_thumbnail(url: &str) -> Result<Vec<u8>> {
    let client = reqwest::Client::new();
    let response = client.get(url).send().await?;
    let bytes = response.bytes().await?;
    Ok(bytes.to_vec())
}
