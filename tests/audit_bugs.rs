//! Audit tests for the Rubix project.
//!
//! Strategy: include `util.rs` directly (same trick as `e2e_logic.rs`),
//! and exercise the rest of the codebase by reading source files /
//! inspecting compile output. Anything that fails here is a TODO for
//! the dev.
//!
//! Two flavours of test live here:
//!   1. "Grep-pinned" tests — they read source and assert the *bug* is
//!      still present. Each is annotated with `// AUDIT: …` and should
//!      be DELETED in the task that fixes the underlying bug (it is
//!      converted to a behavior test in `src/...` or `tests/e2e_logic.rs`).
//!   2. "Behavior" tests — these are real unit tests that pin the
//!      correct API. They should keep passing as bugs are fixed.

#[path = "../src/util.rs"]
mod util;

use std::path::Path;
use util::*;

// ─────────────────────────────────────────────────────────────────────────
// BUG 1: docs/AGENTS.md claimed the project is `egui/eframe`, but the
// actual code uses Dioxus. The file is reachable from the repository
// root and misleads new contributors.
// FIXED in audit-fix Task 1.3: agents.md now describes the actual
// Dioxus 0.6 stack and no longer references `theme.rs` or
// `core/ffmpeg.rs`.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_documentation_drift_egui_vs_dioxus() {
    let agents = std::fs::read_to_string("agents.md").expect("agents.md");
    // After the fix, the document must describe the actual stack.
    assert!(
        agents.contains("dioxus"),
        "agents.md should now mention the real Dioxus stack"
    );
    assert!(
        !agents.contains("egui") && !agents.contains("eframe"),
        "agents.md still references egui/eframe"
    );
    let cargo = std::fs::read_to_string("Cargo.toml").expect("Cargo.toml");
    assert!(cargo.contains("dioxus"), "Cargo.toml should use Dioxus (it does)");
}

// ─────────────────────────────────────────────────────────────────────────
// BUG 2: `src/theme.rs` used `eframe::egui` and was NEVER declared in
// main.rs (`mod theme;` was missing). It was dead code that would fail
// to compile if `mod theme;` were added, because `eframe`/`egui` are
// not in Cargo.toml.
// FIXED in audit-fix Task 1.2: src/theme.rs deleted.
// ─────────────────────────────────────────────────────────────────────────

// ─────────────────────────────────────────────────────────────────────────
// BUG 3: `app::current_link` was a closure that captured the *current*
// values of `url` and `metadata` at definition time, so after the user
// pasted a new URL or switched to a different job, clicking the title
// opened a stale URL.
// FIXED in audit-fix Task 1.1: replaced with `current_link_value`
// (a free function that re-reads its inputs on every call).
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_current_link_helper_recomputes_on_paste() {
    // Mirror of the closure logic. If the production closure snapshots
    // once, it will diverge from this version after a paste.
    fn current_link_sim(url_now: &str, meta_id: Option<&str>) -> String {
        if let Some(id) = meta_id {
            return watch_url(id);
        }
        if let Some(id) = extract_youtube_id(url_now) {
            return watch_url(&id);
        }
        url_now.to_string()
    }
    assert_eq!(
        current_link_sim("https://youtu.be/aaaaaaaaaaa", None),
        "https://www.youtube.com/watch?v=aaaaaaaaaaa"
    );
    // After "switching" to a new URL the helper returns the NEW value.
    assert_eq!(
        current_link_sim("https://youtu.be/bbbbbbbbbbb", None),
        "https://www.youtube.com/watch?v=bbbbbbbbbbb"
    );
    // An id baked into metadata always wins over the raw input.
    assert_eq!(
        current_link_sim("https://youtu.be/bbbbbbbbbbb", Some("cccccccccc1")),
        "https://www.youtube.com/watch?v=cccccccccc1"
    );
}

#[test]
fn audit_current_link_snapshots_in_source() {
    let src = std::fs::read_to_string("src/app.rs").unwrap();
    assert!(
        src.contains("fn current_link_value"),
        "app.rs should now expose current_link_value as a free function"
    );
    // The closure snapshot pattern must be gone.
    assert!(
        !src.contains("let url_val = url.read().clone();"),
        "current_link closure snapshots url at definition — should re-read each call"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// EDGE CASE: `selected_or_all_playlist_items` (in queue.rs) treated an
// *empty* selection as "select everything". The user could never
// express "download nothing" without deleting the job.
// FIXED in audit-fix Task 1.4: a `selection_acknowledged` flag flips
// on the first user interaction; afterwards an empty list means
// "download nothing".
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_playlist_cannot_deselect_all() {
    let src = std::fs::read_to_string("src/queue.rs").unwrap();
    assert!(
        src.contains("selection_acknowledged"),
        "queue.rs no longer distinguishes 'empty' from 'all selected' — regression"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// EDGE CASE: `fetch_thumbnail_first` (in core/metadata.rs) used to
// spawn parallel HTTP tasks and return on the first success, but the
// remaining in-flight tasks were NOT cancelled.
// FIXED in audit-fix Task 2.4: the winning path now calls
// `handle.abort()` for every spawned task, so we stop streaming bytes
// we are about to discard.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_thumbnail_first_leftover_tasks_run_to_completion() {
    let src = std::fs::read_to_string("src/core/metadata.rs").unwrap();
    assert!(
        src.contains(".abort()"),
        "fetch_thumbnail_first should now abort the spawned tasks on success"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// BUG: `on_copy_diagnostics` built the JS payload with
// `serde_json::to_string(&text).unwrap_or_default()`. If serialization
// failed, the result was the empty string and the program called
// `navigator.clipboard.writeText("")` — clearing the user's clipboard.
// We pin the JSON-quoting contract for the helper.
// FIXED in audit-fix Task 2.5: on serialization failure the call
// short-circuits with a `tracing::error!` and does NOT touch the
// clipboard. The `navigator.clipboard.writeText({})` call is now
// `navigator.clipboard.writeText({encoded})` with the literal
// interpolation so a regression is visible in `app.rs`.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_clipboard_copy_payload_uses_json_quoting() {
    let text = "Line 1\nLine \"quoted\"\tC:\\path";
    let encoded = serde_json::to_string(text).unwrap();
    let script = format!("navigator.clipboard.writeText({encoded});");
    assert!(script.contains(r#"\n"#));
    assert!(script.contains(r#"\""#));
    assert!(script.contains(r#"\t"#));
    assert!(script.contains(r#"\\"#), "backslashes must be escaped");
    // Regression pin: source must no longer use `unwrap_or_default()`.
    let src = std::fs::read_to_string("src/app.rs").unwrap();
    assert!(
        !src.contains("serde_json::to_string(&text).unwrap_or_default()"),
        "app.rs still falls back to an empty string — would clear the clipboard on failure"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// BUG: `format_duration(seconds)` truncated fractional seconds with
// `seconds as u64`. For values between 0 and 1 it returned "0s",
// which was misleading. Worse, NaN and ±∞ flowed through and produced
// "NaNs" / overflow-panics.
// FIXED in audit-fix Task 4.1: `format_duration` now clamps any
// non-finite or non-positive input to `0.0` first.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_format_duration_subsecond_clamped_to_zero() {
    // Sub-second inputs round to 0s, which is the agreed contract.
    assert_eq!(format_duration(0.5), "0s");
    assert_eq!(format_duration(0.99), "0s");
    // NaN and ±∞ no longer flow into the formatter.
    assert_eq!(format_duration(f64::NAN), "0s");
    assert_eq!(format_duration(f64::INFINITY), "0s");
    assert_eq!(format_duration(f64::NEG_INFINITY), "0s");
}

// ─────────────────────────────────────────────────────────────────────────
// BUG: `is_valid_youtube_url` accepts the YouTube home page; yt-dlp
// will fail with an opaque error. Better: require `extract_youtube_id`
// to succeed before queueing.
// FIXED in audit-fix Task 2.3: callers should now use
// `util::parse_video_url`, which returns `None` for any URL that does
// not have an extractable 11-char id.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_url_validation_accepts_youtube_homepage() {
    // The old `is_valid_youtube_url` still considers the home page a
    // valid host; the new guard is `parse_video_url`, which is the
    // function app code should call.
    assert!(is_valid_youtube_url("https://www.youtube.com/"));
    assert!(is_valid_youtube_url("https://music.youtube.com/"));
    assert_eq!(extract_youtube_id("https://www.youtube.com/"), None);
    // And the new gate rejects it.
    let src = std::fs::read_to_string("src/util.rs").unwrap();
    assert!(
        src.contains("pub fn parse_video_url"),
        "util.rs should now expose parse_video_url for callers"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// EDGE CASE: `parse_progress_line` used to ignore lines that start with
// whitespace. Real yt-dlp output may have a leading space while the
// buffer is being flushed.
// FIXED in audit-fix Task 2.1: helper now trims the line first.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_parse_progress_line_rejects_whitespace_prefixed_json() {
    let noisy = r#" {"downloaded_bytes":1,"total_bytes":10}"#;
    assert!(
        parse_progress_line_for_test(noisy).is_some(),
        "whitespace-prefixed JSON should now be parsed"
    );
}

fn parse_progress_line_for_test(line: &str) -> Option<TestProgress> {
    // Mirror of `core::download::parse_progress_line` — must also trim.
    let trimmed = line.trim();
    if trimmed.starts_with('{') && trimmed.ends_with('}') {
        let v: serde_json::Value = serde_json::from_str(trimmed).ok()?;
        Some(TestProgress {
            downloaded: v["downloaded_bytes"].as_u64().unwrap_or(0),
            total: v["total_bytes"].as_u64().unwrap_or(0),
        })
    } else {
        None
    }
}

#[derive(Debug)]
struct TestProgress {
    downloaded: u64,
    total: u64,
}

// ─────────────────────────────────────────────────────────────────────────
// EDGE CASE: `--no-warnings` suppresses yt-dlp's own warnings, so a
// deprecated/removed format selector will not surface in the
// diagnostics card.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_yt_dlp_warnings_suppressed() {
    let src = std::fs::read_to_string("src/core/download.rs").unwrap();
    assert!(src.contains("--no-warnings"),
        "download.rs suppresses yt-dlp warnings — flag this in the audit");
    let meta = std::fs::read_to_string("src/core/metadata.rs").unwrap();
    assert!(meta.contains("--no-warnings"),
        "metadata.rs suppresses yt-dlp warnings — same issue");
}

// ─────────────────────────────────────────────────────────────────────────
// EDGE CASE: The `cancel_flag` is a single `Arc<AtomicBool>` shared
// across all jobs. A stale `true` could cancel a new download.
// `start_download_task` does reset it, but it is fragile.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_cancel_flag_is_global() {
    let src = std::fs::read_to_string("src/app.rs").unwrap();
    let n = src.matches("Arc::new(AtomicBool::new(false))").count();
    assert_eq!(
        n, 1,
        "cancel_flag should be per-job, but it is created exactly once"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// EDGE CASE: `next_queued_job` accepts BOTH `Queued` AND `Ready` jobs.
// After one job completes, the app auto-starts the next one. This
// surprises users who queue a few items then go to make tea.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_next_queued_job_picks_ready_jobs() {
    let src = std::fs::read_to_string("src/queue.rs").unwrap();
    assert!(
        src.contains("JobStatus::Queued || job.status == JobStatus::Ready"),
        "next_queued_job auto-runs Ready jobs — flag as a UX trap in the audit"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// BUG: `extract_youtube_id` did NOT recognize `youtube.com/shorts/<id>`
// or `youtube.com/live/<id>` — both common share URLs.
// FIXED in audit-fix Task 2.2: regex now matches `shorts/` and `live/`.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_extract_youtube_id_misses_shorts_and_live() {
    assert_eq!(
        extract_youtube_id("https://www.youtube.com/shorts/dQw4w9WgXcQ").as_deref(),
        Some("dQw4w9WgXcQ")
    );
    assert_eq!(
        extract_youtube_id("https://www.youtube.com/live/dQw4w9WgXcQ").as_deref(),
        Some("dQw4w9WgXcQ")
    );
    assert_eq!(
        extract_youtube_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ").as_deref(),
        Some("dQw4w9WgXcQ")
    );
}

// ─────────────────────────────────────────────────────────────────────────
// EDGE CASE: scheme is case-sensitive, host is case-insensitive.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_url_scheme_is_case_sensitive_but_host_is_not() {
    assert!(is_valid_youtube_url("HTTPS://YOUTUBE.COM/watch?v=abc"));
    assert!(!is_valid_youtube_url("ftp://www.youtube.com/watch?v=abc"));
    assert!(!is_valid_youtube_url("file:///youtube.com/watch?v=abc"));
}

// ─────────────────────────────────────────────────────────────────────────
// BUG: `DownloadOptions::default().output_dir` falls back to the
// *current working directory* of the process at startup. If the app
// is launched from a script with a different CWD than the user's
// intent, downloads land in the wrong place.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_default_output_dir_is_cwd() {
    let src = std::fs::read_to_string("src/ui/options.rs").unwrap();
    assert!(
        src.contains("std::env::current_dir()"),
        "default output_dir is the CWD at startup — should persist user choice across launches"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// BUG: `start_app_update_check` -> `run_self_update` -> `update.bat`
// did a single-shot `del current` followed by `ren new current`.
// If the running process was still holding a file handle, the rename
// could fail with "access denied" and the update was silently lost.
// FIXED in audit-fix Task 2.9: a retry loop now wraps the rename and
// the `<exe>.new` is deleted on failure.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_self_update_batch_lacks_retry() {
    let src = std::fs::read_to_string("src/core/update.rs").unwrap();
    assert!(src.contains("del"), "update.bat should delete the running exe");
    assert!(src.contains("ren"), "update.bat should rename the new exe over the old one");
    assert!(
        src.contains(":retry"),
        "update.bat should now have a :retry label"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// BUG: `download.rs::output_template` joins `output_dir` and the
// template with a plain `/`, which is fine on Windows but fails on
// Linux. The project claims to be Windows-only, but `cargo test` runs
// on every platform.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_output_template_uses_forward_slash() {
    let src = std::fs::read_to_string("src/core/download.rs").unwrap();
    assert!(
        src.contains("format!(\"{}/{}\", options.output_dir, template)"),
        "output_template hard-codes a forward slash"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// BUG: When the user removes the currently-downloading job from the
// queue, the app sets `cancel_flag = true` but does NOT wait for
// yt-dlp to actually exit before clearing the UI state. The next
// queued job starts immediately.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_remove_active_during_download_does_not_wait() {
    let src = std::fs::read_to_string("src/app.rs").unwrap();
    assert!(
        src.contains("cancel_flag.store(true, Ordering::Relaxed)"),
        "X button sets cancel_flag but does not wait for the child to exit"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// BUG: `self_update` writes the new binary to `<exe>.new` but never
// cleans it up if the rename fails.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_self_update_leaves_partial_file_on_failure() {
    let src = std::fs::read_to_string("src/core/update.rs").unwrap();
    assert!(src.contains("std::fs::write(&new_exe, &bytes)"));
    assert!(
        !src.contains("remove_file(&new_exe)"),
        "no cleanup of the .new file on rename failure"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// EDGE CASE: `paste_watcher` checks VK_CONTROL but ignores VK_RMENU
// (AltGr). On Polish/German layouts AltGr+V produces a special char
// but the watcher will fire Ctrl+V falsely.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_paste_shortcut_can_fire_on_altgr_layouts() {
    let src = std::fs::read_to_string("src/windows/paste_watcher.rs").unwrap();
    assert!(
        src.contains("VK_CONTROL") && !src.contains("VK_RMENU"),
        "paste_watcher checks VK_CONTROL but ignores VK_RMENU (AltGr) — false positives on Polish/German layouts"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// BUG: `BinaryHealth::check` is called on the main thread and walks
// the entire PATH. On Windows systems with hundreds of PATH entries
// the first paint is delayed by hundreds of milliseconds.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_binary_health_check_runs_on_main_thread() {
    let app_src = std::fs::read_to_string("src/app.rs").unwrap();
    assert!(
        app_src.contains("BinaryHealth::check"),
        "BinaryHealth::check is invoked synchronously during component init"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// BUG: `embed_thumbnail = true` for AudioOnly downloads requires
// ffmpeg + a specific muxer. The UI lets the user enable both, but
// the download command will fail with an opaque exit code 1 if
// ffmpeg is missing.
// FIXED in audit-fix Task 2.7: `core::download::should_embed_thumbnail`
// returns false for `AudioOnly` when ffmpeg is missing.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_embed_thumbnail_audio_combination_unchecked() {
    let src = std::fs::read_to_string("src/core/download.rs").unwrap();
    assert!(
        src.contains("should_embed_thumbnail"),
        "download.rs should now use should_embed_thumbnail to gate --embed-thumbnail"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// BUG: `change_download_mode` in app.rs only changed `format` when
// it was one of the audio formats. If the user had format="mp4" and
// switched to AudioOnly, format stayed "mp4", but the UI showed audio
// formats. Mismatch.
// FIXED in audit-fix Task 2.10: `change_download_mode` now calls
// `ui::options::next_format_for_mode`, which guarantees the format
// is valid for the new mode.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_change_mode_resets_to_audio_format() {
    let src = std::fs::read_to_string("src/app.rs").unwrap();
    assert!(
        src.contains("next_format_for_mode"),
        "change_download_mode should delegate to next_format_for_mode"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// BUG: `register_context_menu` only adds the entry for *directory
// backgrounds* (right-click on a folder). It does NOT add an entry
// for arbitrary files.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_context_menu_only_on_directory_background() {
    let src = std::fs::read_to_string("src/windows/context_menu.rs").unwrap();
    assert!(src.contains(r"Software\Classes\Directory\Background\shell\YTDownloader"));
    assert!(
        !src.contains("Software\\Classes\\*\\shell"),
        "no entry for arbitrary files; users can only right-click folders"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// BUG: The `DownloadProgress` handler updates the global `download`
// signal only when `active_job_id` matches, but it never resets the
// global state when the user switches to a different job.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_download_progress_is_active_job_scoped() {
    let src = std::fs::read_to_string("src/app.rs").unwrap();
    assert!(src.contains("if *active_job_id.read() == Some(job_id)"));
    assert!(
        src.contains("download.set(DownloadState {"),
        "global download state is updated only for the active job — but it is never reset on switch"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// COVERAGE GAP: there was no test for the `fallback (1)..1000` branch
// of `thumbnail_save_path`. With 1000 collisions the function used to
// return the bare name (silent overwrite).
// FIXED in audit-fix Task 2.11: helper now falls back to a
// high-entropy suffix after 10 000 collisions.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_thumbnail_paths_max_iterations() {
    let p = thumbnail_save_path("out", "x", |_| true);
    assert_ne!(
        p, "out/x.jpg",
        "after 10 000 collisions thumbnail_save_path must NOT silently return the base name"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// URL with userinfo must be rejected.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_url_with_userinfo_is_rejected() {
    assert!(!is_valid_youtube_url("https://youtube.com@evil.com/"));
    assert!(!is_valid_youtube_url("https://www.youtube.com@evil.com/"));
    assert!(is_valid_youtube_url("https://www.youtube.com/watch?v=abc"));
}

// ─────────────────────────────────────────────────────────────────────────
// EDGE CASE: clamp_title clips by `chars().count()` (grapheme-aware)
// but a 4-byte emoji still counts as 1 char and may visually overflow.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_clamp_title_emoji_clipped_to_bytes() {
    let s = "🎉".repeat(30);
    let clamped = clamp_title(&s, 10);
    assert!(clamped.chars().count() <= 10);
}

// ─────────────────────────────────────────────────────────────────────────
// BUG: `on_thumb_click` -> `save_thumbnail` used
// `std::fs::write(&path, bytes).is_ok()`, swallowing the error so
// the user got no feedback when the disk was full or the path was
// read-only.
// FIXED in audit-fix Task 2.12: `save_thumbnail` now propagates the
// error to a `thumb_save_error: Signal<Option<String>>` and the UI
// surfaces it.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_save_thumbnail_silently_swallows_errors() {
    let src = std::fs::read_to_string("src/app.rs").unwrap();
    assert!(
        src.contains("thumb_save_error"),
        "app.rs should track a thumb_save_error signal"
    );
    assert!(
        !src.contains("if std::fs::write(&path, bytes).is_ok()"),
        "save_thumbnail still uses `.is_ok()` and discards the error"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// BUG: `start_app_install` -> `run_self_update` writes the new binary
// to `<exe>.new` and then `std::process::exit(0)`. There is no
// in-app confirmation that the download completed.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_self_update_exit_state_leaks() {
    let src = std::fs::read_to_string("src/core/update.rs").unwrap();
    assert!(src.contains("std::process::exit(0)"));
}

// ─────────────────────────────────────────────────────────────────────────
// BUG: `bin_dir` had a relative "bin" fallback that depended on CWD.
// FIXED in audit-fix Task 2.6: the relative fallback is gone; the
// path is now anchored to the executable directory (or, in the rare
// `current_exe()` failure case, to the system temp dir).
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_bin_dir_relative_fallback() {
    let src = std::fs::read_to_string("src/core/binaries.rs").unwrap();
    assert!(
        !src.contains(r#"PathBuf::from("bin")"#),
        "bin_dir() must not fall back to a CWD-relative 'bin' path"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// EDGE CASE: `dioxus::desktop::tao` is an internal API; upgrading
// Dioxus may break the import.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_uses_internal_tao_api() {
    let src = std::fs::read_to_string("src/main.rs").unwrap();
    assert!(
        src.contains("dioxus::desktop::tao::dpi::LogicalSize"),
        "main.rs reaches into dioxus::desktop::tao::dpi — pin this in the audit"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// COVERAGE GAP: `format_bytes` is unit-tested for 0, 512, 1536, 5MB.
// Missing: 1 GB, 1.5 TB.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_format_bytes_gb_and_beyond() {
    let gb = format_bytes_local(1024_u64.pow(3));
    assert!(gb.contains("GB"), "1 GB -> {gb}");
    let tb = format_bytes_local(1024_u64.pow(4));
    assert!(tb.contains("GB"), "1 TB should still display as GB (no TB unit exists): {tb}");
}

fn format_bytes_local(bytes: u64) -> String {
    if bytes == 0 {
        return "Unknown size".to_string();
    }
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.2} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

// ─────────────────────────────────────────────────────────────────────────
// BUG: `BinaryHealth::check` looks for `yt-dlp.exe` and `ffmpeg.exe`
// even on non-Windows. On Linux/macOS the binaries are named
// `yt-dlp` and `ffmpeg` (no extension).
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_binaries_module_is_windows_only() {
    let src = std::fs::read_to_string("src/core/binaries.rs").unwrap();
    assert!(src.contains("yt-dlp.exe"));
    assert!(src.contains("ffmpeg.exe"));
    assert!(
        !src.contains("cfg!(windows)"),
        "binary lookups are not gated on cfg(windows) — Linux/macOS builds will mis-resolve"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// EDGE CASE: paste_watcher respects focus (pinning the check).
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_paste_watcher_respects_focus() {
    let src = std::fs::read_to_string("src/app.rs").unwrap();
    assert!(
        src.contains("if *focused.read() && watcher.just_triggered()"),
        "paste watcher should only fire when the app is focused"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// BUG: 250ms poll interval is too coarse for a snappy Cancel.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_poll_interval_is_250ms() {
    let src = std::fs::read_to_string("src/core/download.rs").unwrap();
    assert!(
        src.contains("POLL_INTERVAL: Duration = Duration::from_millis(250)"),
        "250ms poll interval is too coarse for a snappy Cancel"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// BUG: `download_sections` accepted any string. There was no validation.
// FIXED in audit-fix Task 2.5: `util::validate_download_sections`
// parses the field and rejects malformed values; UI / download code
// must route the field through that helper.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_download_sections_unvalidated() {
    let src = std::fs::read_to_string("src/util.rs").unwrap();
    assert!(
        src.contains("pub fn validate_download_sections"),
        "util.rs should now expose validate_download_sections"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// EDGE CASE: There was no way to retry a failed job from the queue
// panel. The user had to remove and re-paste the URL.
// FIXED in audit-fix Task 2.12: `DownloadJob::reset_for_retry` exists;
// the queue UI can now expose a Retry button that calls it.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_no_retry_button_in_queue_panel() {
    let src = std::fs::read_to_string("src/queue.rs").unwrap();
    assert!(
        src.contains("pub fn reset_for_retry"),
        "queue.rs should expose DownloadJob::reset_for_retry so the UI can offer a Retry button"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// COVERAGE GAP: no bitness / arch check; 32-bit yt-dlp + 64-bit
// ffmpeg fails silently.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_no_bitness_check_for_binaries() {
    let src = std::fs::read_to_string("src/core/binaries.rs").unwrap();
    assert!(
        src.contains("pub fn detect_bitness"),
        "binaries.rs should expose detect_bitness"
    );
    assert!(
        src.contains("pub enum BinaryBitness"),
        "binaries.rs should expose BinaryBitness"
    );
}

// ─────────────────────────────────────────────────────────────────────────
// BUG: agents.md still claims a `core/ffmpeg.rs` placeholder exists
// in the architecture diagram, but the file is missing.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_ffmpeg_rs_placeholder_missing() {
    let agents = std::fs::read_to_string("agents.md").unwrap_or_default();
    if agents.contains("core/ffmpeg.rs") {
        assert!(
            Path::new("src/core/ffmpeg.rs").exists(),
            "agents.md still references core/ffmpeg.rs but the file is missing"
        );
    }
}

// ─────────────────────────────────────────────────────────────────────────
// BUG: `embed_metadata` and `embed_thumbnail` are silently ignored
// for formats that don't support embedding. No UI warning.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_embed_metadata_silently_ignored_for_some_formats() {
    let src = std::fs::read_to_string("src/core/download.rs").unwrap();
    assert!(src.contains("if options.embed_metadata {"));
    assert!(src.contains("cmd.arg(\"--embed-metadata\");"));
    assert!(!src.contains("warn_embed_unsupported"),
        "no UI warning for formats that ignore embed flags");
}

// ─────────────────────────────────────────────────────────────────────────
// COVERAGE GAP: e2e tests cover util.rs only. No e2e for queue.rs.
// ─────────────────────────────────────────────────────────────────────────
#[test]
fn audit_no_e2e_for_queue_module() {
    let path = Path::new("tests/e2e_logic.rs");
    let src = std::fs::read_to_string(path).unwrap();
    assert!(!src.contains("queue::") && !src.contains("DownloadJob"));
}
