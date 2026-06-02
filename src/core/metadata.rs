use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::process::Stdio;
use std::sync::OnceLock;
use std::time::Duration;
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

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct VideoMetadata {
    #[serde(rename = "_type")]
    pub type_name: Option<String>,
    pub id: Option<String>,
    #[serde(default)]
    pub title: String,
    pub uploader: Option<String>,
    /// Direct channel URL from yt-dlp (e.g. https://www.youtube.com/@ChannelName)
    pub channel_url: Option<String>,
    /// Channel display name (may differ from uploader)
    pub channel: Option<String>,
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
    if let Some(cached) = super::metadata_cache::get(url) {
        tracing::info!(url = %url, "metadata cache hit");
        return Ok(cached);
    }

    let yt_dlp_path = crate::core::binaries::yt_dlp()
        .context("yt-dlp not found — please update binaries in Settings")?;
    let mut cmd = Command::new(yt_dlp_path);
    cmd.args([
        "--dump-single-json",
        "--flat-playlist",
        "--socket-timeout",
        "15",
        "--no-warnings",
        "--no-check-certificates",
        "--geo-bypass",
        "--extractor-args",
        "youtube:skip=hls,dash;player_skip=js",
    ])
    .arg(url)
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .kill_on_drop(true);

    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }

    let output = tokio::time::timeout(Duration::from_secs(60), cmd.output())
        .await
        .context("yt-dlp timed out after 60 seconds")?
        .context("failed to launch yt-dlp")?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("yt-dlp error: {stderr}");
    }

    let meta: VideoMetadata = serde_json::from_slice(&output.stdout)
        .with_context(|| {
            let stderr = String::from_utf8_lossy(&output.stderr);
            format!("failed to parse yt-dlp JSON (stderr: {stderr})")
        })?;

    super::metadata_cache::insert(url, meta.clone());
    Ok(meta)
}

/// Process-wide HTTP client reused across thumbnail requests so we don't pay the
/// TLS/connection-pool setup cost on every fetch.
fn thumb_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(4))
            .timeout(Duration::from_secs(15))
            .build()
            .expect("thumbnail HTTP client should build")
    })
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

/// Try all candidate URLs **in parallel** — returns bytes from whichever
/// responds successfully first, **aborting the rest** so we don't waste
/// bandwidth on URLs that have already lost the race.
pub async fn fetch_thumbnail_first(urls: Vec<String>) -> Result<Vec<u8>> {
    use std::sync::Arc;
    use tokio::sync::{oneshot, Mutex};

    if urls.is_empty() {
        anyhow::bail!("no thumbnail candidates");
    }

    // Single-winner channel wrapped in an `Arc<Mutex<Option<…>>>` so
    // every spawned task can race for it; the first successful sender
    // claims the channel and the rest become no-ops.
    let (found_tx, found_rx) = oneshot::channel::<Vec<u8>>();
    let sender_slot: Arc<Mutex<Option<oneshot::Sender<Vec<u8>>>>> =
        Arc::new(Mutex::new(Some(found_tx)));

    let handles: Vec<_> = urls
        .into_iter()
        .map(|url| {
            let slot = sender_slot.clone();
            tokio::spawn(async move {
                if let Ok(bytes) = fetch_thumbnail(&url).await {
                    let mut guard = slot.lock().await;
                    if let Some(s) = guard.take() {
                        let _ = s.send(bytes);
                    }
                }
            })
        })
        .collect();

    let bytes = found_rx.await.context("all thumbnail candidates failed")?;

    // Cancel the in-flight HTTP requests. Without this the other
    // tasks keep streaming bytes we are about to discard.
    for h in handles {
        h.abort();
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_video_format_json() {
        let json = r#"{
            "format_id": "137",
            "ext": "mp4",
            "resolution": "1920x1080",
            "vcodec": "avc1.640028",
            "acodec": "none",
            "height": 1080,
            "fps": 30.0,
            "vbr": 3500.5
        }"#;

        let fmt: VideoFormat = serde_json::from_str(json).unwrap();
        assert_eq!(fmt.format_id, "137");
        assert_eq!(fmt.ext, "mp4");
        assert_eq!(fmt.resolution.as_deref(), Some("1920x1080"));
        assert_eq!(fmt.vcodec.as_deref(), Some("avc1.640028"));
        assert_eq!(fmt.acodec.as_deref(), Some("none"));
        assert_eq!(fmt.height, Some(1080));
        assert_eq!(fmt.fps, Some(30.0));
        assert_eq!(fmt.vbr, Some(3500.5));
    }

    #[test]
    fn parses_playlist_entry_json() {
        let json = r#"{
            "id": "dQw4w9WgXcQ",
            "title": "Rick Astley",
            "duration": 212.0
        }"#;

        let entry: PlaylistEntry = serde_json::from_str(json).unwrap();
        assert_eq!(entry.id, "dQw4w9WgXcQ");
        assert_eq!(entry.title, "Rick Astley");
        assert_eq!(entry.duration, Some(212.0));
    }
}
