//! E2E tests for URL validation, batch parsing, and pure utility logic.
//!
//! These tests include the real `util` module via `#[path]` and exercise
//! the same functions the UI uses.

#[path = "../src/util.rs"]
mod util;

use util::*;

#[test]
fn url_validation_accepts_various_formats() {
    let valid_urls = vec![
        "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
        "https://youtu.be/dQw4w9WgXcQ",
        "https://www.youtube.com/shorts/dQw4w9WgXcQ",
        "https://youtube.com/watch?v=dQw4w9WgXcQ",
        "https://m.youtube.com/watch?v=dQw4w9WgXcQ",
        "https://www.youtube.com/embed/dQw4w9WgXcQ",
        "https://www.youtube.com/live/dQw4w9WgXcQ",
    ];
    for url in valid_urls {
        assert!(is_valid_youtube_url(url), "Should accept: {url}");
    }
}

#[test]
fn url_validation_rejects_invalid_urls() {
    let invalid_urls = vec![
        "https://www.google.com",
        "not a url",
        "ftp://youtube.com/watch?v=dQw4w9WgXcQ",
    ];
    for url in invalid_urls {
        assert!(!is_valid_youtube_url(url), "Should reject: {url}");
    }
}

#[test]
fn batch_input_deduplicates_by_video_id() {
    let input = "https://youtube.com/watch?v=dQw4w9WgXcQ\nhttps://youtu.be/dQw4w9WgXcQ";
    let urls = parse_batch_input(input, Some(50));
    assert_eq!(urls.len(), 1, "Same video ID should be deduplicated");
}

#[test]
fn batch_input_handles_comments() {
    let input = "# This is a comment\nhttps://youtube.com/watch?v=dQw4w9WgXcQ\n# Another comment";
    let urls = parse_batch_input(input, Some(50));
    assert_eq!(urls.len(), 1);
}

#[test]
fn batch_input_respects_limit() {
    let urls: Vec<String> = (0..100)
        .map(|i| format!("https://youtube.com/watch?v={:011}", i))
        .collect();
    let input = urls.join("\n");
    let result = parse_batch_input(&input, Some(50));
    assert_eq!(result.len(), 50);
}

#[test]
fn extract_youtube_id_rejects_non_base64url() {
    // The fixed regex [a-zA-Z0-9_-]{11} should reject IDs with special chars
    assert_eq!(
        extract_youtube_id("https://youtube.com/watch?v=!!!!!!!!!!!"),
        None,
        "IDs with non-Base64URL chars must be rejected"
    );
    // Valid IDs should still work
    assert_eq!(
        extract_youtube_id("https://youtube.com/watch?v=dQw4w9WgXcQ"),
        Some("dQw4w9WgXcQ".to_string())
    );
}

#[test]
fn download_sections_validation() {
    // Valid: SS format (seconds only)
    assert!(validate_download_sections("10-20").is_some());
    // Valid: HH:MM:SS format
    assert!(validate_download_sections("0:01:30-0:02:45").is_some());
    // Valid: with * prefix and comma-separated
    assert!(validate_download_sections("*0:01:30-0:02:45, *0:03:00-0:04:00").is_some());

    // Invalid: MM:SS format (only one colon, needs exactly 0 or 2)
    assert!(validate_download_sections("1:30-2:45").is_none());
    // Invalid: non-numeric
    assert!(validate_download_sections("abc").is_none());
}
