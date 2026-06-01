//! End-to-end style tests for Rubix's pure logic layer.
//!
//! Rubix is a binary crate, so these tests include the real `util` module
//! directly via `#[path]` and exercise the same functions the UI uses for
//! URL handling, playlist links, title clamping and thumbnail saving.

#[path = "../src/util.rs"]
mod util;

use util::*;

#[test]
fn e2e_url_to_watch_and_thumbnail() {
    let input = "https://youtu.be/dQw4w9WgXcQ?t=42";
    assert!(is_valid_youtube_url(input));

    let id = extract_youtube_id(input).expect("id");
    assert_eq!(id, "dQw4w9WgXcQ");
    assert_eq!(
        watch_url(&id),
        "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
    );
}

#[test]
fn e2e_rejects_non_youtube() {
    for bad in ["", "hello", "https://vimeo.com/1", "ftp://youtube.com/x"] {
        assert!(!is_valid_youtube_url(bad), "should reject: {bad}");
    }
}

#[test]
fn e2e_playlist_entry_links() {
    // Simulate building clickable links for playlist entries by id.
    let ids = ["aaaaaaaaaaa", "bbbbbbbbbbb", "ccccccccccc"];
    let links: Vec<String> = ids.iter().map(|id| watch_url(id)).collect();
    assert_eq!(links[0], "https://www.youtube.com/watch?v=aaaaaaaaaaa");
    assert_eq!(links.len(), 3);
}

#[test]
fn e2e_long_title_never_overflows() {
    let title = "Опять очень очень очень длинное название видео которое \
                 не должно вылезать за пределы карточки превью никогда";
    let clamped = clamp_title(title, 40);
    assert!(clamped.chars().count() <= 40);
    assert!(clamped.ends_with('…'));

    // Short titles are returned intact (after whitespace collapse).
    assert_eq!(clamp_title("Hello   world", 40), "Hello world");
}

#[test]
fn e2e_thumbnail_filename_is_safe_and_unique() {
    // Illegal characters get sanitized.
    let stem = sanitize_filename("My/Video: \"Best\" *2024*?");
    assert!(!stem.contains('/'));
    assert!(!stem.contains(':'));
    assert!(!stem.contains('*'));
    assert!(!stem.contains('?'));

    // First save uses the plain name; a second collides and gets a suffix.
    let mut taken: Vec<String> = vec![];
    let p1 = thumbnail_save_path("out", "clip", |p| taken.iter().any(|t| t == p));
    taken.push(p1.clone());
    let p2 = thumbnail_save_path("out", "clip", |p| taken.iter().any(|t| t == p));

    assert_eq!(p1, "out/clip.jpg");
    assert_eq!(p2, "out/clip (1).jpg");
    assert_ne!(p1, p2);
}

#[test]
fn e2e_duration_formatting_matches_ui() {
    assert_eq!(format_duration(0.0), "0s");
    assert_eq!(format_duration(125.0), "2m 5s");
    assert_eq!(format_duration(3725.0), "1h 2m 5s");
}

#[test]
fn e2e_quality_labels() {
    assert_eq!(pretty_video("best"), "Best");
    assert_eq!(pretty_video("2160"), "2160p");
    assert_eq!(pretty_audio("192K"), "192 kbps");
}

#[test]
fn e2e_ctrl_v_works_on_any_keyboard_layout() {
    // Regression: Ctrl+V used to be ignored on a Russian layout because the
    // logical key was Cyrillic "м" instead of V. We now also accept the
    // layout-independent physical key.

    // English layout: logical V present.
    assert!(is_paste_shortcut(true, true, true, true, false));

    // Russian layout: logical key is NOT V, physical key IS V.
    assert!(is_paste_shortcut(true, true, false, true, false));

    // Negative cases.
    assert!(!is_paste_shortcut(true, false, true, true, false)); // no Ctrl/Cmd
    assert!(!is_paste_shortcut(false, true, true, true, false)); // key released
    assert!(!is_paste_shortcut(true, true, false, false, false)); // not the V key
                                                                  // AltGr is held -> reject the chord so AltGr+V produces √, not a paste.
    assert!(!is_paste_shortcut(true, true, true, true, true));
}
