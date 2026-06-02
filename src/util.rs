//! Pure, side-effect-free helpers shared by the UI and covered by tests.

use std::sync::OnceLock;

/// Validate the user-supplied `download_sections` value.
///
/// Accepts either a single `*HH:MM:SS-HH:MM:SS` range, a single
/// `*SS-SS` range, or a comma-separated list of either. The leading
/// `*` is the convention yt-dlp uses for "best quality within the
/// given range" and is preserved when present.
pub fn validate_download_sections(s: &str) -> Option<Vec<String>> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return Some(Vec::new());
    }
    let parts: Vec<&str> = trimmed
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    let mut out = Vec::with_capacity(parts.len());
    for part in &parts {
        let body = part.strip_prefix('*').unwrap_or(part);
        // Expected shape: <start>-<end>. Each side is `SS` or `HH:MM:SS`.
        let (start, end) = body.split_once('-')?;

        if start.is_empty() || end.is_empty() {
            return None;
        }
        if !is_time_token(start) || !is_time_token(end) {
            return None;
        }
        out.push((*part).to_string());
    }
    Some(out)
}

fn is_time_token(t: &str) -> bool {
    // `SS` is a non-empty run of digits. `HH:MM:SS` is exactly two
    // colons separating three non-empty digit runs. Anything else is
    // rejected so the user gets a clear "fix this" error before we
    // hand the string to yt-dlp.
    if t.is_empty() {
        return false;
    }
    if !t.contains(':') {
        return t.chars().all(|c| c.is_ascii_digit());
    }
    let parts: Vec<&str> = t.split(':').collect();
    if parts.len() != 3 {
        return false;
    }
    parts
        .iter()
        .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

/// Accepts both video URLs and playlist URLs. Returns the trimmed URL
/// if it's a valid YouTube video or playlist link.
pub fn parse_youtube_url(text: &str) -> Option<String> {
    let trimmed = text.trim();
    if !is_valid_youtube_url(trimmed) {
        return None;
    }
    // Accept if it has a video ID or a playlist list= parameter
    if extract_youtube_id(trimmed).is_some() {
        return Some(trimmed.to_string());
    }
    // Check for playlist URL (has list= query parameter)
    if let Ok(url) = url::Url::parse(trimmed) {
        if url.query_pairs().any(|(key, _)| key == "list") {
            return Some(trimmed.to_string());
        }
        // Also accept /playlist/ path
        if url.path().starts_with("/playlist") {
            return Some(trimmed.to_string());
        }
    }
    None
}

/// Like `is_valid_youtube_url`, but also requires an extractable 11-char id.
/// This guards `yt-dlp` from being handed a home-page URL that *looks*
/// valid but has no specific video to act on.
pub fn parse_video_url(text: &str) -> Option<String> {
    if !is_valid_youtube_url(text) {
        return None;
    }
    extract_youtube_id(text)
}

/// Parse multi-line text into a list of unique, valid YouTube URLs.
///
/// Used for batch-paste and drag-and-drop: splits by newlines, trims each
/// line, drops blanks and comment lines starting with `#`, deduplicates
/// while preserving order, and returns at most `max_urls` results
/// (default 50).
pub fn parse_batch_input(text: &str, max_urls: Option<usize>) -> Vec<String> {
    let limit = max_urls.unwrap_or(50);
    let mut seen = std::collections::HashSet::new();
    let mut urls = Vec::new();

    for line in text.lines() {
        if urls.len() >= limit {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        // Accept video URLs (deduplicate by video ID) and playlist URLs
        if let Some(id) = extract_youtube_id(trimmed) {
            if seen.insert(id) {
                urls.push(trimmed.to_string());
            }
        } else if parse_youtube_url(trimmed).is_some() {
            // Playlist URL — deduplicate by full URL
            let key = format!("playlist:{trimmed}");
            if seen.insert(key) {
                urls.push(trimmed.to_string());
            }
        }
    }

    urls
}

/// Returns true if the given text looks like a valid YouTube URL.
pub fn is_valid_youtube_url(text: &str) -> bool {
    let Ok(url) = url::Url::parse(text.trim()) else {
        return false;
    };
    if url.scheme() != "http" && url.scheme() != "https" {
        return false;
    }
    matches!(
        url.host_str().map(str::to_ascii_lowercase).as_deref(),
        Some(
            "youtube.com" | "www.youtube.com" | "m.youtube.com" | "music.youtube.com" | "youtu.be"
        )
    )
}

/// Extract the 11-character YouTube video id from a URL, if present.
///
/// Recognised shapes:
///   * `youtube.com/watch?v=<id>` (incl. extra query params)
///   * `youtu.be/<id>` (incl. extra query params)
///   * `youtube.com/embed/<id>`
///   * `youtube.com/shorts/<id>`
///   * `youtube.com/live/<id>`
///   * `youtube.com/<channel>/.../<id>` (e.g. playlist/feature=share)
pub fn extract_youtube_id(url: &str) -> Option<String> {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::Regex::new(
            r#"(?:youtube\.com/(?:[^/]+/.+/|(?:v|e(?:mbed)?|shorts|live)/|.*[?&]v=)|youtu\.be/)([a-zA-Z0-9_-]{11})"#,
        )
        .expect("youtube id regex should compile")
    });
    let caps = re.captures(url)?;
    Some(caps.get(1)?.as_str().to_string())
}

/// Build a canonical watch URL from a video id.
pub fn watch_url(id: &str) -> String {
    format!("https://www.youtube.com/watch?v={id}")
}

/// Build the current canonical YouTube URL for "open in browser".
///
/// Takes live values on every call so the result never goes stale.
/// Prefers metadata's video id; falls back to extracting one from the
/// URL; ultimately returns the raw URL if nothing else matches.
#[allow(dead_code)]
pub fn current_link_value(url: &str, video_id: Option<&str>) -> String {
    if let Some(id) = video_id {
        return watch_url(id);
    }
    if let Some(id) = extract_youtube_id(url) {
        return watch_url(&id);
    }
    url.to_string()
}

/// Human-readable duration like "1h 2m 3s".
///
/// `NaN` and ±∞ are surfaced as `"—"` so the UI never sees
/// "NaNs" or "∞s" on screen. Negative inputs are treated the same
/// way — a "negative duration" is never meaningful here.
pub fn format_duration(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "\u{2014}".to_string();
    }
    let safe = if seconds > 0.0 { seconds } else { 0.0 };
    let s = safe as u64;
    let days = s / 86400;
    let hours = (s % 86400) / 3600;
    let mins = (s % 3600) / 60;
    let secs = s % 60;

    let mut parts = Vec::new();
    if days > 0 {
        parts.push(format!("{days}d"));
    }
    if hours > 0 {
        parts.push(format!("{hours}h"));
    }
    if mins > 0 {
        parts.push(format!("{mins}m"));
    }
    if secs > 0 || parts.is_empty() {
        parts.push(format!("{secs}s"));
    }

    parts.join(" ")
}

/// Capitalize the first character of a string.
pub fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        None => String::new(),
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
    }
}

pub fn pretty_video(v: &str) -> String {
    match v {
        "best" => "Best".to_string(),
        other => format!("{other}p"),
    }
}

pub fn pretty_audio(a: &str) -> String {
    match a {
        "best" => "Best".to_string(),
        other => format!("{} kbps", other.trim_end_matches('K')),
    }
}

/// Turn a video title into a filesystem-safe file stem.
pub fn sanitize_filename(title: &str) -> String {
    let cleaned: String = title
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if (c as u32) < 0x20 => '_',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').trim();
    let truncated: String = trimmed.chars().take(120).collect();
    if truncated.is_empty() {
        "thumbnail".to_string()
    } else {
        truncated
    }
}

/// Build a non-clobbering destination path for a saved thumbnail.
/// `exists` lets tests inject filesystem state; in the app it is `Path::exists`.
///
/// Up to 10 000 collisions are handled with ` (1)`, ` (2)`, ...; after that
/// we fall back to a high-entropy suffix derived from the current time
/// and the process id so we never silently overwrite an existing file.
pub fn thumbnail_save_path(dir: &str, title: &str, exists: impl Fn(&str) -> bool) -> String {
    let stem = sanitize_filename(title);
    let sep = if dir.ends_with('/') || dir.ends_with('\\') || dir.is_empty() {
        ""
    } else {
        "/"
    };
    let base = format!("{dir}{sep}{stem}");
    let first = format!("{base}.jpg");
    if !exists(&first) {
        return first;
    }
    for n in 1..10_000 {
        let candidate = format!("{base} ({n}).jpg");
        if !exists(&candidate) {
            return candidate;
        }
    }
    // Last-resort: timestamp + pid + monotonic counter. No new dependency.
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{base}_{ts}-{pid:x}-{n:x}.jpg")
}

/// Decide whether a key event is the "paste" shortcut (Ctrl/Cmd + V).
///
/// This is layout-independent: on a non-Latin layout (e.g. Russian) the
/// *logical* key is the Cyrillic character (`logical_is_v == false`), but the
/// *physical* key still maps to V. We accept either so Ctrl+V works on any
/// keyboard layout.
///
/// `alt_held` distinguishes AltGr from a real Ctrl. On European layouts,
/// AltGr is reported by Windows as a Ctrl+Alt chord, so naively listening
/// for `ctrl` would fire the paste action every time the user typed a
/// AltGr-symbol (e.g. `AltGr+V` to insert `√`). Reject the shortcut when
/// Alt is also held.
///
/// Kept as a tested, pure helper that documents the paste-shortcut rule; the
/// live Windows path uses OS-level polling (`windows::paste_watcher`).
pub fn is_paste_shortcut(
    pressed: bool,
    ctrl_or_cmd: bool,
    logical_is_v: bool,
    physical_is_v: bool,
    alt_held: bool,
) -> bool {
    pressed && ctrl_or_cmd && !alt_held && (logical_is_v || physical_is_v)
}

/// A short, single-line label that never overflows the hero card.
/// Collapses internal whitespace and clips to `max` chars with an ellipsis.
pub fn clamp_title(title: &str, max: usize) -> String {
    let collapsed = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= max {
        collapsed
    } else {
        let kept: String = collapsed.chars().take(max.saturating_sub(1)).collect();
        format!("{}…", kept.trim_end())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_youtube_urls() {
        assert!(is_valid_youtube_url(
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
        ));
        assert!(is_valid_youtube_url("  https://youtu.be/dQw4w9WgXcQ "));
        assert!(is_valid_youtube_url("HTTPS://YOUTUBE.COM/watch?v=abc"));
    }

    #[test]
    fn invalid_youtube_urls() {
        assert!(!is_valid_youtube_url("ftp://youtube.com"));
        assert!(!is_valid_youtube_url("https://vimeo.com/123"));
        assert!(!is_valid_youtube_url(
            "https://example.com/?next=youtube.com"
        ));
        assert!(!is_valid_youtube_url("just some text"));
        assert!(!is_valid_youtube_url(""));
    }

    #[test]
    fn validates_download_sections() {
        // Empty / whitespace -> empty result.
        assert_eq!(
            validate_download_sections("").unwrap(),
            Vec::<String>::new()
        );
        assert_eq!(
            validate_download_sections("   ").unwrap(),
            Vec::<String>::new()
        );
        // Single range, seconds form.
        assert_eq!(
            validate_download_sections("30-60").unwrap(),
            vec!["30-60".to_string()]
        );
        // Single range, time form.
        assert_eq!(
            validate_download_sections("*00:01:00-00:02:00").unwrap(),
            vec!["*00:01:00-00:02:00".to_string()]
        );
        // Comma-separated.
        assert_eq!(
            validate_download_sections("10-20, *00:01:00-00:02:00").unwrap(),
            vec!["10-20".to_string(), "*00:01:00-00:02:00".to_string()]
        );
        // Invalid: missing end, no digits, dangling colon, trailing dash.
        assert!(validate_download_sections("30-").is_none());
        assert!(validate_download_sections("abc-def").is_none());
        assert!(validate_download_sections("00:01-00:02:00").is_none());
        assert!(validate_download_sections("30-60-90").is_none());
    }

    #[test]
    fn parse_video_url_rejects_homepage() {
        // Host valid, but no extractable id — must NOT be accepted.
        assert!(parse_video_url("https://www.youtube.com/").is_none());
        assert!(parse_video_url("https://music.youtube.com/").is_none());
        assert!(parse_video_url("https://www.youtube.com/feed/trending").is_none());
        // Real video still works.
        assert_eq!(
            parse_video_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ").as_deref(),
            Some("dQw4w9WgXcQ")
        );
    }

    #[test]
    fn parse_batch_input_dedups_and_drops_blanks() {
        let urls = parse_batch_input(
            "https://youtu.be/aaaaaaaaaaa\n\nhttps://youtu.be/aaaaaaaaaaa\n# comment\nhttps://www.youtube.com/watch?v=bbbbbbbbbbb",
            None,
        );
        // Returns the original trimmed URLs, deduplicated by video ID
        assert_eq!(
            urls,
            vec![
                "https://youtu.be/aaaaaaaaaaa".to_string(),
                "https://www.youtube.com/watch?v=bbbbbbbbbbb".to_string(),
            ]
        );
    }

    #[test]
    fn parse_batch_input_respects_limit() {
        let text = (0..60)
            .map(|i| format!("https://youtu.be/{i:011}"))
            .collect::<Vec<_>>()
            .join("\n");
        let urls = parse_batch_input(&text, Some(25));
        assert_eq!(urls.len(), 25);
    }

    #[test]
    fn extracts_ids() {
        assert_eq!(
            extract_youtube_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ").as_deref(),
            Some("dQw4w9WgXcQ")
        );
        assert_eq!(
            extract_youtube_id("https://youtu.be/dQw4w9WgXcQ?t=10").as_deref(),
            Some("dQw4w9WgXcQ")
        );
        assert_eq!(
            extract_youtube_id("https://www.youtube.com/embed/dQw4w9WgXcQ").as_deref(),
            Some("dQw4w9WgXcQ")
        );
        assert_eq!(extract_youtube_id("https://example.com"), None);
    }

    #[test]
    fn extracts_shorts_and_live() {
        assert_eq!(
            extract_youtube_id("https://www.youtube.com/shorts/dQw4w9WgXcQ").as_deref(),
            Some("dQw4w9WgXcQ")
        );
        assert_eq!(
            extract_youtube_id("https://www.youtube.com/live/dQw4w9WgXcQ").as_deref(),
            Some("dQw4w9WgXcQ")
        );
    }

    #[test]
    fn builds_urls() {
        assert_eq!(watch_url("abc"), "https://www.youtube.com/watch?v=abc");
    }

    #[test]
    fn durations() {
        assert_eq!(format_duration(0.0), "0s");
        assert_eq!(format_duration(59.0), "59s");
        assert_eq!(format_duration(61.0), "1m 1s");
        assert_eq!(format_duration(3661.0), "1h 1m 1s");
        assert_eq!(format_duration(90061.0), "1d 1h 1m 1s");
    }

    #[test]
    fn pretty_labels() {
        assert_eq!(pretty_video("best"), "Best");
        assert_eq!(pretty_video("1080"), "1080p");
        assert_eq!(pretty_audio("best"), "Best");
        assert_eq!(pretty_audio("320K"), "320 kbps");
    }

    #[test]
    fn sanitizes_filenames() {
        assert_eq!(sanitize_filename("a/b:c*d?"), "a_b_c_d_");
        assert_eq!(sanitize_filename("   "), "thumbnail");
        assert_eq!(sanitize_filename("normal title"), "normal title");
        assert!(sanitize_filename(&"x".repeat(500)).chars().count() <= 120);
    }

    #[test]
    fn thumbnail_paths_avoid_clobbering() {
        // Nothing exists -> base name.
        let p = thumbnail_save_path("C:/out", "My Video", |_| false);
        assert_eq!(p, "C:/out/My Video.jpg");

        // Base exists -> suffix with (1).
        let p = thumbnail_save_path("C:/out", "My Video", |path| path == "C:/out/My Video.jpg");
        assert_eq!(p, "C:/out/My Video (1).jpg");

        // Trailing slash handled.
        let p = thumbnail_save_path("C:/out/", "x", |_| false);
        assert_eq!(p, "C:/out/x.jpg");
    }

    #[test]
    fn thumbnail_path_falls_back_after_10k_collisions() {
        // Every candidate collides -> the helper must NOT return the
        // base name (which would silently overwrite an existing file).
        let p = thumbnail_save_path("out", "x", |_| true);
        assert!(
            p.starts_with("out/x_") || p.starts_with("out/x ("),
            "expected high-entropy suffix, got: {p}"
        );
        assert!(p.ends_with(".jpg"));
    }

    #[test]
    fn clamps_long_titles() {
        assert_eq!(clamp_title("short", 20), "short");
        let long = "This is a really long video title that should be clipped";
        let clamped = clamp_title(long, 20);
        assert!(clamped.chars().count() <= 20);
        assert!(clamped.ends_with('…'));
        // Collapses whitespace.
        assert_eq!(clamp_title("a   b\n c", 50), "a b c");
    }

    #[test]
    fn capitalizes() {
        assert_eq!(capitalize("downloading"), "Downloading");
        assert_eq!(capitalize(""), "");
    }

    #[test]
    fn paste_shortcut_latin_layout() {
        // Ctrl+V on a Latin layout: logical key is V.
        assert!(is_paste_shortcut(true, true, true, true, false));
    }

    #[test]
    fn paste_shortcut_cyrillic_layout() {
        // Ctrl+V on a Russian layout: logical key is "м" (not V),
        // but the physical key is still V -> must still paste.
        assert!(is_paste_shortcut(true, true, false, true, false));
    }

    #[test]
    fn paste_shortcut_requires_modifier_and_press() {
        // No Ctrl/Cmd held.
        assert!(!is_paste_shortcut(true, false, true, true, false));
        // Key released, not pressed.
        assert!(!is_paste_shortcut(false, true, true, true, false));
        // Some other key entirely (neither logical nor physical V).
        assert!(!is_paste_shortcut(true, true, false, false, false));
    }

    #[test]
    fn paste_shortcut_rejects_altgr_chord() {
        // AltGr+V on a European layout produces a Ctrl+Alt+V chord
        // and the user wants the resulting symbol ("√"), not a paste.
        assert!(!is_paste_shortcut(true, true, true, true, true));
        assert!(!is_paste_shortcut(true, true, false, true, true));
    }
}
