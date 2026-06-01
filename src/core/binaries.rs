//! Locating the bundled `yt-dlp` / `ffmpeg` binaries.

use std::path::PathBuf;

/// `<exe_dir>/bin` — where the bundled tools live.
///
/// Resolution order:
///   1. `<exe_dir>/bin` if it exists (production layout)
///   2. `<exe_dir>/bin` even if it does not exist (preserves the
///      contract that this path is independent of the current working
///      directory — the previous CWD-relative fallback was a bug)
pub fn bin_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            return parent.join("bin");
        }
    }
    // `current_exe` only fails on platforms without procfs; this is
    // extremely unlikely for a desktop app, but keep a last-ditch
    // absolute path under the system temp dir instead of a CWD-relative
    // one, so the result never depends on the working directory.
    std::env::temp_dir().join("rubix").join("bin")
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
    fn bin_dir_does_not_depend_on_cwd() {
        // Swap the working directory to a temp dir and re-evaluate;
        // the result must NOT change because of it.
        let original_cwd = std::env::current_dir().unwrap();
        let alt = std::env::temp_dir();
        let _ = std::env::set_current_dir(&alt);
        let after = bin_dir();
        let _ = std::env::set_current_dir(&original_cwd);
        let before = bin_dir();
        assert_eq!(
            before, after,
            "bin_dir must not depend on the current working directory"
        );
    }

    #[test]
    fn yt_dlp_returns_a_string() {
        let path = yt_dlp();
        assert!(!path.is_empty());
    }
}
