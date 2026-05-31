//! Locating the bundled `yt-dlp` / `ffmpeg` binaries.

use std::path::PathBuf;

/// `<exe_dir>/bin` — where the bundled tools live.
pub fn bin_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("bin")
}

/// Path/name to invoke yt-dlp with: the bundled binary if present, otherwise
/// rely on `yt-dlp` being on PATH.
pub fn yt_dlp() -> String {
    let bundled = bin_dir().join("yt-dlp.exe");
    if bundled.exists() {
        bundled.to_string_lossy().into_owned()
    } else {
        "yt-dlp".to_string()
    }
}

/// Bundled ffmpeg path, if it exists.
pub fn ffmpeg() -> Option<PathBuf> {
    let p = bin_dir().join("ffmpeg.exe");
    p.exists().then_some(p)
}
