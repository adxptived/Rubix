//! Integration tests that exercise Rubix's full download pipeline:
//! metadata fetch → format selection → yt-dlp command → download → file verification.
//!
//! These tests use the actual library code (not just yt-dlp CLI).
//! Run with: cargo test --test e2e_full_pipeline -- --ignored --test-threads=1

use rubix::core::binaries;
use rubix::core::download::{build_command_args, format_selection_args, start_download_with_title, JobCancellation, ProgressUpdate};
use rubix::core::metadata::{fetch_metadata, fetch_thumbnail_first};
use rubix::ui::options::{DownloadMode, DownloadOptions};
use std::path::{Path, PathBuf};
use tokio::sync::mpsc;

const TEST_VIDEO_URL: &str = "https://youtu.be/dQw4w9WgXcQ";
const TEST_PLAYLIST_URL: &str =
    "https://youtube.com/playlist?list=PLkR1BBa0Fz22RNMFB1hOVQBYghtNOwbUc";

fn test_output_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join("rubix_pipeline_tests").join(name);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn cleanup_dir(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir);
}

fn has_yt_dlp() -> bool {
    binaries::yt_dlp().is_some()
}

fn has_ffmpeg() -> bool {
    binaries::ffmpeg().is_some()
}

fn default_video_options() -> DownloadOptions {
    DownloadOptions {
        mode: DownloadMode::VideoAndAudio,
        format: "mp4".to_string(),
        video_quality: "best".to_string(),
        audio_quality: "best".to_string(),
        codec: "best".to_string(),
        output_dir: std::env::temp_dir()
            .join("rubix_pipeline_tests")
            .to_string_lossy()
            .to_string(),
        embed_metadata: false,
        embed_thumbnail: false,
        download_subtitles: false,
        subtitle_languages: "all".to_string(),
        limit_rate: None,
        proxy: None,
        filename_template: "%(title)s.%(ext)s".to_string(),
        download_sections: None,
        playlist_items: Vec::new(),
    }
}

// ─────────────────────────────────────────────────────────────────────
// METADATA FETCH (through Rubix's fetch_metadata function)
// ─────────────────────────────────────────────────────────────────────

#[tokio::test]
#[ignore = "requires network + yt-dlp"]
async fn pipeline_fetch_metadata_single_video() {
    if !has_yt_dlp() {
        eprintln!("SKIP: yt-dlp not found");
        return;
    }

    let meta = fetch_metadata(TEST_VIDEO_URL).await.expect("fetch_metadata failed");

    assert!(!meta.title.is_empty(), "title should not be empty");
    eprintln!("Title: {}", meta.title);

    // --flat-playlist may not return full format list for single videos
    if let Some(formats) = meta.formats.as_ref() {
        eprintln!("Formats: {}", formats.len());
    } else {
        eprintln!("Formats: not available (flat-playlist mode)");
    }

    // Should NOT have entries (it's a single video, not a playlist)
    let entries = meta.entries.as_ref();
    assert!(
        entries.is_none() || entries.unwrap().is_empty(),
        "single video should not have playlist entries"
    );
}

#[tokio::test]
#[ignore = "requires network + yt-dlp"]
async fn pipeline_fetch_metadata_playlist() {
    if !has_yt_dlp() {
        eprintln!("SKIP: yt-dlp not found");
        return;
    }

    let meta = fetch_metadata(TEST_PLAYLIST_URL).await.expect("fetch_metadata failed");

    assert!(!meta.title.is_empty(), "playlist title should not be empty");
    eprintln!("Playlist title: {}", meta.title);

    // Should have entries for a playlist
    let entries = meta.entries.as_ref();
    assert!(entries.is_some(), "playlist should have entries");
    let count = entries.unwrap().len();
    assert!(count > 0, "playlist should have at least 1 entry");
    eprintln!("Playlist entries: {count}");

    // Verify first entry
    let first = &entries.unwrap()[0];
    assert!(!first.id.is_empty(), "entry should have id");
    assert!(!first.title.is_empty(), "entry should have title");
    eprintln!("First entry: {} - {}", first.id, first.title);
}

#[tokio::test]
#[ignore = "requires network + yt-dlp"]
async fn pipeline_fetch_thumbnail() {
    if !has_yt_dlp() {
        eprintln!("SKIP: yt-dlp not found");
        return;
    }

    // First get metadata to find the thumbnail URL
    let meta = fetch_metadata(TEST_VIDEO_URL).await.expect("fetch_metadata failed");

    // Build candidate URLs from the video ID
    let id = meta.id.as_deref().unwrap_or("dQw4w9WgXcQ");
    let urls = vec![
        format!("https://i.ytimg.com/vi/{id}/maxresdefault.jpg"),
        format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"),
        format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"),
    ];

    let bytes = fetch_thumbnail_first(urls).await.expect("thumbnail fetch failed");
    assert!(bytes.len() > 1000, "thumbnail should be > 1KB, got {} bytes", bytes.len());
    eprintln!("Thumbnail: {} bytes", bytes.len());
}

// ─────────────────────────────────────────────────────────────────────
// METADATA CACHE (through Rubix's cache)
// ─────────────────────────────────────────────────────────────────────

#[tokio::test]
#[ignore = "requires network + yt-dlp"]
async fn pipeline_metadata_cache_hit() {
    if !has_yt_dlp() {
        eprintln!("SKIP: yt-dlp not found");
        return;
    }

    // Clear cache first
    rubix::core::metadata_cache::clear();

    // First fetch — cache miss, calls yt-dlp
    let t1 = std::time::Instant::now();
    let meta1 = fetch_metadata(TEST_VIDEO_URL).await.expect("first fetch failed");
    let d1 = t1.elapsed();
    eprintln!("First fetch (cache miss): {:?}", d1);

    // Second fetch — cache hit, should be instant
    let t2 = std::time::Instant::now();
    let meta2 = fetch_metadata(TEST_VIDEO_URL).await.expect("second fetch failed");
    let d2 = t2.elapsed();
    eprintln!("Second fetch (cache hit): {:?}", d2);

    assert_eq!(meta1.title, meta2.title, "cached metadata should match");
    assert!(d2 < d1, "cache hit ({:?}) should be faster than miss ({:?})", d2, d1);
}

// ─────────────────────────────────────────────────────────────────────
// FORMAT SELECTION (through Rubix's format_selection_args)
// ─────────────────────────────────────────────────────────────────────

#[test]
fn pipeline_format_selection_video_audio_with_ffmpeg() {
    let opts = default_video_options();
    let args = format_selection_args(&opts, true);

    let f_idx = args.iter().position(|a| a == "-f").expect("should have -f flag");
    let selector = &args[f_idx + 1];
    eprintln!("Format selector: {selector}");

    assert!(selector.contains("+"), "with ffmpeg should merge video+audio");
    assert!(selector.contains("mp4"), "should prefer mp4");
    assert!(args.contains(&"--merge-output-format".to_string()));
}

#[test]
fn pipeline_format_selection_video_audio_without_ffmpeg() {
    let opts = default_video_options();
    let args = format_selection_args(&opts, false);

    let f_idx = args.iter().position(|a| a == "-f").expect("should have -f flag");
    let selector = &args[f_idx + 1];
    eprintln!("Format selector (no ffmpeg): {selector}");

    assert!(!selector.contains("+"), "without ffmpeg should NOT merge");
    assert!(selector.contains("720") || selector.contains("480"), "should try higher quality than 360p");
}

#[test]
fn pipeline_format_selection_audio_only() {
    let opts = DownloadOptions {
        mode: DownloadMode::AudioOnly,
        format: "mp3".to_string(),
        audio_quality: "192K".to_string(),
        ..default_video_options()
    };
    let args = format_selection_args(&opts, true);

    assert!(args.contains(&"-x".to_string()), "should extract audio");
    assert!(args.contains(&"--audio-format".to_string()));
    assert!(args.contains(&"mp3".to_string()));
    assert!(args.contains(&"--audio-quality".to_string()));
    assert!(args.contains(&"192K".to_string()));
}

#[test]
fn pipeline_format_selection_720p() {
    let opts = DownloadOptions {
        video_quality: "720".to_string(),
        ..default_video_options()
    };
    let args = format_selection_args(&opts, true);

    let f_idx = args.iter().position(|a| a == "-f").expect("should have -f flag");
    let selector = &args[f_idx + 1];
    assert!(selector.contains("720"), "should limit to 720p: {selector}");
}

// ─────────────────────────────────────────────────────────────────────
// BUILD COMMAND (through Rubix's build_command_args)
// ─────────────────────────────────────────────────────────────────────

#[test]
fn pipeline_build_command_has_core_flags() {
    let opts = default_video_options();
    let args = build_command_args(TEST_VIDEO_URL, &opts, true, "");

    assert!(args.contains(&"--newline".to_string()));
    assert!(args.contains(&"--no-warnings".to_string()));
    assert!(args.contains(&"--continue".to_string()));
    assert!(args.contains(&"-N".to_string()));
    assert!(args.contains(&"--buffer-size".to_string()));

    // URL should be last
    assert_eq!(args.last().map(|s| s.as_str()), Some(TEST_VIDEO_URL));
}

#[test]
fn pipeline_build_command_with_suffix() {
    let opts = default_video_options();
    let args = build_command_args(TEST_VIDEO_URL, &opts, true, " (1)");

    let o_idx = args.iter().position(|a| a == "-o").expect("should have -o flag");
    let template = &args[o_idx + 1];
    eprintln!("Output template with suffix: {template}");
    assert!(template.contains("(1)"), "template should contain suffix: {template}");
}

// ─────────────────────────────────────────────────────────────────────
// FULL DOWNLOAD (through Rubix's start_download_with_title)
// ─────────────────────────────────────────────────────────────────────

#[tokio::test]
#[ignore = "requires network + yt-dlp + downloads file"]
async fn pipeline_full_download_single_video() {
    if !has_yt_dlp() {
        eprintln!("SKIP: yt-dlp not found");
        return;
    }

    let out_dir = test_output_dir("full_download");
    cleanup_dir(&out_dir);
    let _ = std::fs::create_dir_all(&out_dir);

    // Step 1: Fetch metadata
    let meta = fetch_metadata(TEST_VIDEO_URL).await.expect("metadata fetch failed");
    eprintln!("Title: {}", meta.title);

    // Step 2: Build download options
    let mut opts = default_video_options();
    opts.output_dir = out_dir.to_string_lossy().to_string();
    opts.video_quality = "360".to_string(); // small for speed

    // Step 3: Start download through Rubix's pipeline
    let (tx, mut rx) = mpsc::channel::<ProgressUpdate>(32);
    let cancel = JobCancellation::new();

    // Spawn progress receiver
    let progress_task = tokio::spawn(async move {
        let mut last_pct = 0.0f32;
        while let Some(prog) = rx.recv().await {
            if prog.percent > last_pct + 10.0 {
                eprintln!("Progress: {:.1}% | {} | {}", prog.percent, prog.speed, prog.eta);
                last_pct = prog.percent;
            }
        }
    });

    let title = meta.title.clone();
    let result = start_download_with_title(
        TEST_VIDEO_URL.to_string(),
        opts,
        tx,
        &cancel,
        Some(title),
    )
    .await;

    progress_task.abort();

    assert!(result.is_ok(), "download failed: {:?}", result.err());

    // Step 4: Verify file exists
    let files: Vec<_> = std::fs::read_dir(&out_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .collect();
    assert!(!files.is_empty(), "should have downloaded at least 1 file");

    let downloaded = files[0].path();
    let size = std::fs::metadata(&downloaded).unwrap().len();
    eprintln!("Downloaded: {} ({} bytes)", downloaded.display(), size);
    assert!(size > 50_000, "file should be > 50KB, got {size} bytes");

    cleanup_dir(&out_dir);
}

#[tokio::test]
#[ignore = "requires network + yt-dlp + downloads file twice"]
async fn pipeline_duplicate_download_creates_suffixed_file() {
    if !has_yt_dlp() {
        eprintln!("SKIP: yt-dlp not found");
        return;
    }

    let out_dir = test_output_dir("dup_pipeline");
    cleanup_dir(&out_dir);
    let _ = std::fs::create_dir_all(&out_dir);

    let mut opts = default_video_options();
    opts.output_dir = out_dir.to_string_lossy().to_string();
    opts.video_quality = "360".to_string();

    // Fetch metadata once
    let meta = fetch_metadata(TEST_VIDEO_URL).await.expect("metadata failed");
    let title = meta.title.clone();
    eprintln!("Title: {title}");

    // First download
    let (tx1, _rx1) = mpsc::channel(32);
    let cancel1 = JobCancellation::new();
    let result1 = start_download_with_title(
        TEST_VIDEO_URL.to_string(),
        opts.clone(),
        tx1,
        &cancel1,
        Some(title.clone()),
    )
    .await;
    assert!(result1.is_ok(), "first download failed: {:?}", result1.err());

    let files_after_first: Vec<_> = std::fs::read_dir(&out_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .collect();
    eprintln!("Files after first download: {}", files_after_first.len());
    assert_eq!(files_after_first.len(), 1, "should have 1 file");

    // Second download — should auto-detect and use (1) suffix
    let (tx2, _rx2) = mpsc::channel(32);
    let cancel2 = JobCancellation::new();
    let result2 = start_download_with_title(
        TEST_VIDEO_URL.to_string(),
        opts,
        tx2,
        &cancel2,
        Some(title),
    )
    .await;
    assert!(result2.is_ok(), "second download failed: {:?}", result2.err());

    let files_after_second: Vec<_> = std::fs::read_dir(&out_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .collect();
    eprintln!("Files after second download: {}", files_after_second.len());
    for f in &files_after_second {
        eprintln!("  {} ({} bytes)", f.path().display(), std::fs::metadata(f.path()).unwrap().len());
    }
    assert_eq!(files_after_second.len(), 2, "should have 2 files (original + (1))");

    cleanup_dir(&out_dir);
}

#[tokio::test]
#[ignore = "requires network + yt-dlp + ffmpeg + downloads file"]
async fn pipeline_download_audio_mp3() {
    if !has_yt_dlp() {
        eprintln!("SKIP: yt-dlp not found");
        return;
    }
    if !has_ffmpeg() {
        eprintln!("SKIP: ffmpeg not found");
        return;
    }

    let out_dir = test_output_dir("audio_pipeline");
    cleanup_dir(&out_dir);
    let _ = std::fs::create_dir_all(&out_dir);

    let meta = fetch_metadata(TEST_VIDEO_URL).await.expect("metadata failed");
    let title = meta.title.clone();

    let mut opts = default_video_options();
    opts.output_dir = out_dir.to_string_lossy().to_string();
    opts.mode = DownloadMode::AudioOnly;
    opts.format = "mp3".to_string();
    opts.audio_quality = "128K".to_string();

    let (tx, _rx) = mpsc::channel(32);
    let cancel = JobCancellation::new();

    let result = start_download_with_title(
        TEST_VIDEO_URL.to_string(),
        opts,
        tx,
        &cancel,
        Some(title),
    )
    .await;
    assert!(result.is_ok(), "audio download failed: {:?}", result.err());

    let mp3_files: Vec<_> = std::fs::read_dir(&out_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.path()
                .extension()
                .map(|ext| ext == "mp3")
                .unwrap_or(false)
        })
        .collect();
    assert!(!mp3_files.is_empty(), "should have downloaded an mp3 file");

    let size = std::fs::metadata(mp3_files[0].path()).unwrap().len();
    eprintln!("MP3: {} ({} bytes)", mp3_files[0].path().display(), size);
    assert!(size > 50_000, "mp3 should be > 50KB");

    cleanup_dir(&out_dir);
}

// ─────────────────────────────────────────────────────────────────────
// PLAYLIST DOWNLOAD (full pipeline: metadata → select items → download)
// ─────────────────────────────────────────────────────────────────────

#[tokio::test]
#[ignore = "requires network + yt-dlp + downloads playlist items"]
async fn pipeline_download_playlist_items() {
    if !has_yt_dlp() {
        eprintln!("SKIP: yt-dlp not found");
        return;
    }

    let out_dir = test_output_dir("playlist_pipeline");
    cleanup_dir(&out_dir);
    let _ = std::fs::create_dir_all(&out_dir);

    // Step 1: Fetch playlist metadata
    let meta = fetch_metadata(TEST_PLAYLIST_URL)
        .await
        .expect("playlist metadata fetch failed");
    eprintln!("Playlist: {}", meta.title);

    let entries = meta.entries.as_ref().expect("playlist should have entries");
    assert!(!entries.is_empty(), "playlist should have at least 1 entry");
    eprintln!("Total entries: {}", entries.len());

    for (i, entry) in entries.iter().take(3).enumerate() {
        eprintln!("  [{}] {} - {}", i + 1, entry.id, entry.title);
    }

    // Step 2: Configure download for first 2 playlist items
    let mut opts = default_video_options();
    opts.output_dir = out_dir.to_string_lossy().to_string();
    opts.video_quality = "360".to_string(); // small for speed
    opts.playlist_items = vec![1, 2]; // yt-dlp uses 1-based indexing

    // Step 3: Download through pipeline
    let (tx, _rx) = mpsc::channel::<ProgressUpdate>(32);
    let cancel = JobCancellation::new();

    let result = start_download_with_title(
        TEST_PLAYLIST_URL.to_string(),
        opts,
        tx,
        &cancel,
        Some(meta.title.clone()),
    )
    .await;
    assert!(result.is_ok(), "playlist download failed: {:?}", result.err());

    // Step 4: Verify files
    let files: Vec<_> = std::fs::read_dir(&out_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .collect();
    eprintln!("Downloaded {} files from playlist", files.len());
    for f in &files {
        let size = std::fs::metadata(f.path()).unwrap().len();
        eprintln!("  {} ({} bytes)", f.path().display(), size);
    }
    assert!(
        files.len() >= 1,
        "should have downloaded at least 1 playlist item, got {}",
        files.len()
    );

    cleanup_dir(&out_dir);
}

#[tokio::test]
#[ignore = "requires network + yt-dlp + downloads full playlist"]
async fn pipeline_playlist_select_all_items() {
    if !has_yt_dlp() {
        eprintln!("SKIP: yt-dlp not found");
        return;
    }

    let out_dir = test_output_dir("playlist_all");
    cleanup_dir(&out_dir);
    let _ = std::fs::create_dir_all(&out_dir);

    let meta = fetch_metadata(TEST_PLAYLIST_URL)
        .await
        .expect("playlist metadata failed");

    let entry_count = meta
        .entries
        .as_ref()
        .map(|e| e.len())
        .unwrap_or(0);
    eprintln!("Playlist: {} ({} entries)", meta.title, entry_count);

    let mut opts = default_video_options();
    opts.output_dir = out_dir.to_string_lossy().to_string();
    opts.video_quality = "360".to_string();
    opts.playlist_items = (1..=entry_count).collect();

    let (tx, _rx) = mpsc::channel::<ProgressUpdate>(32);
    let cancel = JobCancellation::new();

    let result = start_download_with_title(
        TEST_PLAYLIST_URL.to_string(),
        opts,
        tx,
        &cancel,
        Some(meta.title),
    )
    .await;
    assert!(result.is_ok(), "full playlist download failed: {:?}", result.err());

    let files: Vec<_> = std::fs::read_dir(&out_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .collect();
    eprintln!("Downloaded all {} files from playlist", files.len());
    assert!(
        files.len() >= 1,
        "should have downloaded playlist items, got {}",
        files.len()
    );

    cleanup_dir(&out_dir);
}
