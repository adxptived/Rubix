//! Pure, side-effect-free helpers shared by the UI and covered by tests.

use std::sync::OnceLock;

/// Like `is_valid_youtube_url`, but also requires an extractable 11-char id.
/// This guards `yt-dlp` from being handed a home-page URL that *looks*
/// valid but has no specific video to act on.
pub fn parse_video_url(text: &str) -> Option<String> {
    if !is_valid_youtube_url(text) {
        return None;
    }
    extract_youtube_id(text)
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
            r#"(?:youtube\.com/(?:[^/]+/.+/|(?:v|e(?:mbed)?|shorts|live)/|.*[?&]v=)|youtu\.be/)([^"&?/ ]{11})"#,
        )
        .expect("youtube id regex should compile")
    });
    let caps = re.captures(url)?;
    Some(caps.get(1)?.as_str().to_string())
}

/// Build a canonical watch URL from a video id.
pub fn watch_url(id: &str) -> String {
    format!("https://www.youtube.com/watch?v={}", id)
}

/// Human-readable duration like "1h 2m 3s".
pub fn format_duration(seconds: f64) -> String {
    let s = seconds as u64;
    let days = s / 86400;
    let hours = (s % 86400) / 3600;
    let mins = (s % 3600) / 60;
    let secs = s % 60;

    let mut parts = Vec::new();
    if days > 0 {
        parts.push(format!("{}d", days));
    }
    if hours > 0 {
        parts.push(format!("{}h", hours));
    }
    if mins > 0 {
        parts.push(format!("{}m", mins));
    }
    if secs > 0 || parts.is_empty() {
        parts.push(format!("{}s", secs));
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

#[allow(dead_code)]
pub fn pretty_video(v: &str) -> String {
    match v {
        "best" => "Best".to_string(),
        other => format!("{}p", other),
    }
}

#[allow(dead_code)]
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
    let base = format!("{}{}{}", dir, sep, stem);
    let first = format!("{}.jpg", base);
    if !exists(&first) {
        return first;
    }
    for n in 1..10_000 {
        let candidate = format!("{} ({}).jpg", base, n);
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
    format!("{}_{}-{:x}-{:x}.jpg", base, ts, pid, n)
}

/// Decide whether a key event is the "paste" shortcut (Ctrl/Cmd + V).
///
/// This is layout-independent: on a non-Latin layout (e.g. Russian) the
/// *logical* key is the Cyrillic character (`logical_is_v == false`), but the
/// *physical* key still maps to V. We accept either so Ctrl+V works on any
/// keyboard layout.
///
/// Kept as a tested, pure helper that documents the paste-shortcut rule; the
/// live Windows path uses OS-level polling (`windows::paste_watcher`).
#[allow(dead_code)]
pub fn is_paste_shortcut(
    pressed: bool,
    ctrl_or_cmd: bool,
    logical_is_v: bool,
    physical_is_v: bool,
) -> bool {
    pressed && ctrl_or_cmd && (logical_is_v || physical_is_v)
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
        assert!(is_paste_shortcut(true, true, true, true));
    }

    #[test]
    fn paste_shortcut_cyrillic_layout() {
        // Ctrl+V on a Russian layout: logical key is "м" (not V),
        // but the physical key is still V -> must still paste.
        assert!(is_paste_shortcut(true, true, false, true));
    }

    #[test]
    fn paste_shortcut_requires_modifier_and_press() {
        // No Ctrl/Cmd held.
        assert!(!is_paste_shortcut(true, false, true, true));
        // Key released, not pressed.
        assert!(!is_paste_shortcut(false, true, true, true));
        // Some other key entirely (neither logical nor physical V).
        assert!(!is_paste_shortcut(true, true, false, false));
    }
}
