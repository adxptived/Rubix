use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::process::Stdio;
use std::sync::OnceLock;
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

/// Fetch video/playlist metadata via yt-dlp.
///
/// Uses `--flat-playlist` for speed (no per-entry network calls) plus a short
/// socket timeout so a stalled connection can't hang the UI indefinitely.
pub async fn fetch_metadata(url: &str) -> Result<VideoMetadata> {
    let mut cmd = Command::new(crate::core::binaries::yt_dlp());
    cmd.args([
        "--dump-single-json",
        "--flat-playlist",
        "--socket-timeout",
        "15",
        "--no-warnings",
        // Skip format/JS-player extraction work we don't use for the flat
        // listing, so the metadata JSON comes back faster.
        "--extractor-args",
        "youtube:skip=hls,dash;player_skip=js",
    ])
    .arg(url)
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());

    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }

    let output = cmd.output().await.context("failed to launch yt-dlp")?;
    if !output.status.success() {
        anyhow::bail!("yt-dlp error: {}", String::from_utf8_lossy(&output.stderr));
    }

    serde_json::from_slice(&output.stdout).context("failed to parse yt-dlp JSON")
}

/// Process-wide HTTP client reused across thumbnail requests so we don't pay the
/// TLS/connection-pool setup cost on every fetch.
fn thumb_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(reqwest::Client::new)
}

pub async fn fetch_thumbnail(url: &str) -> Result<Vec<u8>> {
    let bytes = thumb_client()
        .get(url)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    Ok(bytes.to_vec())
}
