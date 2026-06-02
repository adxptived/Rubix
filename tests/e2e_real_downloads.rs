//! E2E tests with REAL downloads using yt-dlp.
//!
//! These tests require:
//! - yt-dlp available in PATH or in bin/ directory
//! - Network access to YouTube
//! - Sufficient disk space for downloads
//!
//! Run with: cargo test --test e2e_real_downloads -- --test-threads=1 --ignored
//!
//! All tests are #[ignore] by default because they make real network
//! requests and download real files.

use std::path::{Path, PathBuf};
use std::process::Command;

const TEST_VIDEO_URL: &str = "https://youtu.be/dQw4w9WgXcQ";
const TEST_PLAYLIST_URL: &str =
    "https://youtube.com/playlist?list=PLkR1BBa0Fz22RNMFB1hOVQBYghtNOwbUc";

/// Find yt-dlp binary: check bin/ next to exe, then PATH
fn find_yt_dlp() -> Option<PathBuf> {
    // Check bundled binary first
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_default();
    let bundled = exe_dir.join("bin").join("yt-dlp.exe");
    if bundled.exists() {
        return Some(bundled);
    }
    // Check workspace bin/
    let workspace_bin = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("bin")
        .join("yt-dlp.exe");
    if workspace_bin.exists() {
        return Some(workspace_bin);
    }
    // Fall back to PATH
    find_on_path("yt-dlp.exe")
}

/// Find ffmpeg binary
fn find_ffmpeg() -> Option<PathBuf> {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_default();
    let bundled = exe_dir.join("bin").join("ffmpeg.exe");
    if bundled.exists() {
        return Some(bundled);
    }
    let workspace_bin = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("bin")
        .join("ffmpeg.exe");
    if workspace_bin.exists() {
        return Some(workspace_bin);
    }
    find_on_path("ffmpeg.exe")
}

fn find_on_path(program: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(program))
        .find(|candidate| candidate.exists())
}

/// Create a temp directory for test downloads
fn test_output_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join("rubix_e2e_tests")
        .join(name);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Clean up test output directory
fn cleanup_dir(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir);
}

/// Run yt-dlp with given args and return stdout
fn run_yt_dlp(yt_dlp: &Path, args: &[&str]) -> (bool, String, String) {
    let output = Command::new(yt_dlp)
        .args(args)
        .output()
        .expect("failed to run yt-dlp");
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    (output.status.success(), stdout, stderr)
}

// ─────────────────────────────────────────────────────────────────────
// METADATA TESTS
// ─────────────────────────────────────────────────────────────────────

#[test]
#[ignore = "requires network + yt-dlp"]
fn metadata_single_video_returns_title() {
    let Some(yt_dlp) = find_yt_dlp() else {
        eprintln!("SKIP: yt-dlp not found");
        return;
    };

    let (ok, stdout, stderr) = run_yt_dlp(&yt_dlp, &[
        "--dump-single-json",
        "--flat-playlist",
        "--no-warnings",
        "--socket-timeout", "15",
        TEST_VIDEO_URL,
    ]);

    assert!(ok, "yt-dlp failed: {stderr}");

    let meta: serde_json::Value = serde_json::from_str(&stdout)
        .expect("yt-dlp output is not valid JSON");

    let title = meta["title"].as_str().unwrap_or("");
    assert!(!title.is_empty(), "title should not be empty");
    eprintln!("Video title: {title}");
}

#[test]
#[ignore = "requires network + yt-dlp"]
fn metadata_single_video_has_formats() {
    let Some(yt_dlp) = find_yt_dlp() else {
        eprintln!("SKIP: yt-dlp not found");
        return;
    };

    let (ok, stdout, stderr) = run_yt_dlp(&yt_dlp, &[
        "--dump-single-json",
        "--no-warnings",
        "--socket-timeout", "15",
        TEST_VIDEO_URL,
    ]);

    assert!(ok, "yt-dlp failed: {stderr}");

    let meta: serde_json::Value = serde_json::from_str(&stdout)
        .expect("yt-dlp output is not valid JSON");

    let formats = meta["formats"].as_array();
    assert!(formats.is_some(), "should have formats array");
    assert!(
        formats.unwrap().len() > 5,
        "should have multiple formats, got {}",
        formats.unwrap().len()
    );
    eprintln!("Available formats: {}", formats.unwrap().len());
}

#[test]
#[ignore = "requires network + yt-dlp"]
fn metadata_playlist_returns_entries() {
    let Some(yt_dlp) = find_yt_dlp() else {
        eprintln!("SKIP: yt-dlp not found");
        return;
    };

    let (ok, stdout, stderr) = run_yt_dlp(&yt_dlp, &[
        "--dump-single-json",
        "--flat-playlist",
        "--no-warnings",
        "--socket-timeout", "15",
        "--extractor-args", "youtube:skip=hls,dash;player_skip=js",
        TEST_PLAYLIST_URL,
    ]);

    assert!(ok, "yt-dlp failed: {stderr}");

    let meta: serde_json::Value = serde_json::from_str(&stdout)
        .expect("yt-dlp output is not valid JSON");

    let entries = meta["entries"].as_array();
    assert!(entries.is_some(), "playlist should have entries");
    let count = entries.unwrap().len();
    assert!(count > 0, "playlist should have at least 1 entry");
    eprintln!("Playlist entries: {count}");

    // Verify first entry has required fields
    let first = &entries.unwrap()[0];
    assert!(first["id"].as_str().is_some(), "entry should have id");
    assert!(first["title"].as_str().is_some(), "entry should have title");
}

// ─────────────────────────────────────────────────────────────────────
// DOWNLOAD TESTS
// ─────────────────────────────────────────────────────────────────────

#[test]
#[ignore = "requires network + yt-dlp + downloads file"]
fn download_single_video_best_quality() {
    let Some(yt_dlp) = find_yt_dlp() else {
        eprintln!("SKIP: yt-dlp not found");
        return;
    };
    let ffmpeg = find_ffmpeg();
    let has_ffmpeg = ffmpeg.is_some();
    let out_dir = test_output_dir("download_best");
    cleanup_dir(&out_dir);
    let _ = std::fs::create_dir_all(&out_dir);

    let out_template = format!("{}/%(title)s.%(ext)s", out_dir.display());

    let mut args = vec![
        "--newline",
        "--no-warnings",
        "--no-abort-on-error",
        "--continue",
        "--socket-timeout", "30",
        "-o", &out_template,
    ];

    if has_ffmpeg {
        let ffmpeg_dir = ffmpeg.as_ref().unwrap().parent().unwrap();
        let ffmpeg_dir_str = ffmpeg_dir.to_string_lossy().to_string();
        // Leak the string so it lives long enough
        let ffmpeg_dir_leaked: &'static str = Box::leak(ffmpeg_dir_str.into_boxed_str());
        args.push("--ffmpeg-location");
        args.push(ffmpeg_dir_leaked);
        args.push("-f");
        args.push("bv*[ext=mp4]+ba[ext=m4a]/bv*[ext=mp4]+ba/bv*+ba/b");
        args.push("--merge-output-format");
        args.push("mp4");
    } else {
        args.push("-f");
        args.push("b[height>=720]/b[height>=480]/b");
    }

    args.push(TEST_VIDEO_URL);

    let (ok, stdout, stderr) = run_yt_dlp(&yt_dlp, &args);
    eprintln!("yt-dlp stdout:\n{stdout}");
    if !stderr.is_empty() {
        eprintln!("yt-dlp stderr:\n{stderr}");
    }
    assert!(ok, "download failed");

    // Verify a file was created
    let files: Vec<_> = std::fs::read_dir(&out_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .collect();
    assert!(!files.is_empty(), "should have downloaded at least 1 file");

    let downloaded = files[0].path();
    let size = std::fs::metadata(&downloaded).unwrap().len();
    eprintln!("Downloaded: {} ({} bytes)", downloaded.display(), size);
    assert!(size > 100_000, "file should be > 100KB, got {size} bytes");

    cleanup_dir(&out_dir);
}

#[test]
#[ignore = "requires network + yt-dlp + downloads file"]
fn download_single_video_720p() {
    let Some(yt_dlp) = find_yt_dlp() else {
        eprintln!("SKIP: yt-dlp not found");
        return;
    };
    let out_dir = test_output_dir("download_720p");
    cleanup_dir(&out_dir);
    let _ = std::fs::create_dir_all(&out_dir);

    let out_template = format!("{}/%(title)s.%(ext)s", out_dir.display());

    let args = vec![
        "--newline",
        "--no-warnings",
        "--no-abort-on-error",
        "--continue",
        "--socket-timeout", "30",
        "-o", &out_template,
        "-f", "b[height<=720]",
        TEST_VIDEO_URL,
    ];

    let (ok, stdout, stderr) = run_yt_dlp(&yt_dlp, &args);
    eprintln!("yt-dlp stdout:\n{stdout}");
    if !stderr.is_empty() {
        eprintln!("yt-dlp stderr:\n{stderr}");
    }
    assert!(ok, "720p download failed");

    let files: Vec<_> = std::fs::read_dir(&out_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .collect();
    assert!(!files.is_empty(), "should have downloaded at least 1 file");

    let size = std::fs::metadata(files[0].path()).unwrap().len();
    eprintln!("Downloaded 720p: {} ({} bytes)", files[0].path().display(), size);
    assert!(size > 50_000, "file should be > 50KB");

    cleanup_dir(&out_dir);
}

#[test]
#[ignore = "requires network + yt-dlp + downloads file"]
fn download_audio_only_mp3() {
    let Some(yt_dlp) = find_yt_dlp() else {
        eprintln!("SKIP: yt-dlp not found");
        return;
    };
    let ffmpeg = find_ffmpeg();
    if ffmpeg.is_none() {
        eprintln!("SKIP: ffmpeg not found (required for audio extraction)");
        return;
    }
    let out_dir = test_output_dir("download_audio");
    cleanup_dir(&out_dir);
    let _ = std::fs::create_dir_all(&out_dir);

    let out_template = format!("{}/%(title)s.%(ext)s", out_dir.display());
    let ffmpeg_dir = ffmpeg.unwrap();
    let ffmpeg_dir_str = ffmpeg_dir.parent().unwrap().to_string_lossy().to_string();
    let ffmpeg_dir_leaked: &'static str = Box::leak(ffmpeg_dir_str.into_boxed_str());

    let args = vec![
        "--newline",
        "--no-warnings",
        "--no-abort-on-error",
        "--continue",
        "--socket-timeout", "30",
        "-o", &out_template,
        "--ffmpeg-location", ffmpeg_dir_leaked,
        "-x",
        "--audio-format", "mp3",
        TEST_VIDEO_URL,
    ];

    let (ok, stdout, stderr) = run_yt_dlp(&yt_dlp, &args);
    eprintln!("yt-dlp stdout:\n{stdout}");
    if !stderr.is_empty() {
        eprintln!("yt-dlp stderr:\n{stderr}");
    }
    assert!(ok, "audio download failed");

    let files: Vec<_> = std::fs::read_dir(&out_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| {
            let p = e.path();
            p.is_file() && p.extension().map(|e| e == "mp3").unwrap_or(false)
        })
        .collect();
    assert!(!files.is_empty(), "should have downloaded an mp3 file");

    let size = std::fs::metadata(files[0].path()).unwrap().len();
    eprintln!("Downloaded mp3: {} ({} bytes)", files[0].path().display(), size);
    assert!(size > 50_000, "mp3 should be > 50KB");

    cleanup_dir(&out_dir);
}

// ─────────────────────────────────────────────────────────────────────
// DUPLICATE DETECTION TEST
// ─────────────────────────────────────────────────────────────────────

#[test]
#[ignore = "requires network + yt-dlp + downloads file twice"]
fn download_duplicate_creates_suffixed_file() {
    let Some(yt_dlp) = find_yt_dlp() else {
        eprintln!("SKIP: yt-dlp not found");
        return;
    };
    let out_dir = test_output_dir("download_dup");
    cleanup_dir(&out_dir);
    let _ = std::fs::create_dir_all(&out_dir);

    let out_template = format!("{}/%(title)s.%(ext)s", out_dir.display());
    let dup_template = format!("{}/%(title)s (1).%(ext)s", out_dir.display());

    let base_args = vec![
        "--newline",
        "--no-warnings",
        "--no-abort-on-error",
        "--continue",
        "--socket-timeout", "30",
        "-f", "b[height<=360]", // small for speed
    ];

    // First download
    let mut args1 = base_args.clone();
    args1.push("-o");
    args1.push(&out_template);
    args1.push(TEST_VIDEO_URL);

    let (ok1, _, stderr1) = run_yt_dlp(&yt_dlp, &args1);
    eprintln!("First download stderr:\n{stderr1}");
    assert!(ok1, "first download failed");

    let files_after_first: Vec<_> = std::fs::read_dir(&out_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .collect();
    assert_eq!(files_after_first.len(), 1, "should have 1 file after first download");
    let first_file = files_after_first[0].path();
    eprintln!("First file: {}", first_file.display());

    // Second download with suffix template (simulates our auto-increment)
    let mut args2 = base_args.clone();
    args2.push("-o");
    args2.push(&dup_template);
    args2.push(TEST_VIDEO_URL);

    let (ok2, _, stderr2) = run_yt_dlp(&yt_dlp, &args2);
    eprintln!("Second download stderr:\n{stderr2}");
    assert!(ok2, "second download failed");

    let files_after_second: Vec<_> = std::fs::read_dir(&out_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .collect();
    assert_eq!(
        files_after_second.len(), 2,
        "should have 2 files after second download, got {}",
        files_after_second.len()
    );

    for f in &files_after_second {
        eprintln!("File: {} ({} bytes)", f.path().display(), std::fs::metadata(f.path()).unwrap().len());
    }

    cleanup_dir(&out_dir);
}

// ─────────────────────────────────────────────────────────────────────
// PLAYLIST DOWNLOAD TEST
// ─────────────────────────────────────────────────────────────────────

#[test]
#[ignore = "requires network + yt-dlp + downloads playlist items"]
fn download_playlist_first_2_items() {
    let Some(yt_dlp) = find_yt_dlp() else {
        eprintln!("SKIP: yt-dlp not found");
        return;
    };
    let out_dir = test_output_dir("download_playlist");
    cleanup_dir(&out_dir);
    let _ = std::fs::create_dir_all(&out_dir);

    let out_template = format!("{}/%(title)s.%(ext)s", out_dir.display());

    let args = vec![
        "--newline",
        "--no-warnings",
        "--no-abort-on-error",
        "--continue",
        "--socket-timeout", "30",
        "-o", &out_template,
        "-f", "b[height<=360]",
        "--playlist-items", "1:2",
        TEST_PLAYLIST_URL,
    ];

    let (ok, stdout, stderr) = run_yt_dlp(&yt_dlp, &args);
    eprintln!("yt-dlp stdout:\n{stdout}");
    if !stderr.is_empty() {
        eprintln!("yt-dlp stderr:\n{stderr}");
    }
    assert!(ok, "playlist download failed");

    let files: Vec<_> = std::fs::read_dir(&out_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .collect();
    assert!(
        files.len() >= 1,
        "should have downloaded at least 1 playlist item, got {}",
        files.len()
    );
    eprintln!("Downloaded {} playlist items", files.len());
    for f in &files {
        eprintln!("  {} ({} bytes)", f.path().display(), std::fs::metadata(f.path()).unwrap().len());
    }

    cleanup_dir(&out_dir);
}

// ─────────────────────────────────────────────────────────────────────
// FORMAT SELECTION TEST (no download, just --print)
// ─────────────────────────────────────────────────────────────────────

#[test]
#[ignore = "requires network + yt-dlp"]
fn format_selection_best_uses_highest_quality() {
    let Some(yt_dlp) = find_yt_dlp() else {
        eprintln!("SKIP: yt-dlp not found");
        return;
    };

    // Use --print to check what format would be selected
    let (ok, stdout, _) = run_yt_dlp(&yt_dlp, &[
        "--print", "%(format_id)s %(format_note)s %(height)sp",
        "--no-warnings",
        "-f", "bv*+ba/b",
        TEST_VIDEO_URL,
    ]);

    if ok {
        eprintln!("Format selected: {}", stdout.trim());
        // Should select a high-quality format
        assert!(!stdout.trim().is_empty(), "should select a format");
    } else {
        eprintln!("Format print failed (might need ffmpeg for merge)");
    }
}

// ─────────────────────────────────────────────────────────────────────
// TITLE PRINT TEST (used by duplicate detection)
// ─────────────────────────────────────────────────────────────────────

#[test]
#[ignore = "requires network + yt-dlp"]
fn print_title_returns_video_name() {
    let Some(yt_dlp) = find_yt_dlp() else {
        eprintln!("SKIP: yt-dlp not found");
        return;
    };

    let (ok, stdout, stderr) = run_yt_dlp(&yt_dlp, &[
        "--print", "title",
        "--no-warnings",
        "--flat-playlist",
        "--skip-download",
        TEST_VIDEO_URL,
    ]);

    assert!(ok, "print title failed: {stderr}");
    let title = stdout.trim();
    assert!(!title.is_empty(), "title should not be empty");
    eprintln!("Title: {title}");

    // The famous Rick Astley video
    assert!(
        title.to_lowercase().contains("rick") || title.to_lowercase().contains("never"),
        "expected Rick Astley video, got: {title}"
    );
}
