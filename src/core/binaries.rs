//! Locating the bundled `yt-dlp` / `ffmpeg` binaries.

use std::path::PathBuf;

/// `<exe_dir>/bin` — where the bundled tools live.
pub fn bin_dir() -> PathBuf {
    // 1. Production: check bin/ folder next to the executable
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let p = parent.join("bin");
            if p.exists() {
                return p;
            }
        }
    }
    // 2. Development: check bin/ folder in current working directory
    if let Ok(cwd) = std::env::current_dir() {
        let p = cwd.join("bin");
        if p.exists() {
            return p;
        }
    }
    // 3. Fallback to relative "bin"
    PathBuf::from("bin")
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bin_dir_is_not_empty() {
        let dir = bin_dir();
        // Since tests can run in various envs, we just assert it returns *some* PathBuf ending in "bin"
        assert!(dir.to_string_lossy().ends_with("bin"));
    }

    #[test]
    fn yt_dlp_returns_a_string() {
        let path = yt_dlp();
        assert!(!path.is_empty());
    }
}
