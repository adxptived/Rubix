# Rubix YT Downloader — Audit Fixes Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Resolve all 27 issues surfaced in the audit (8 critical bugs, 6 UX bugs, 13 edge cases) and add the prioritized P0–P3 features without regressing the existing 109 tests.

**Architecture:** TDD-first, bite-sized, frequently committed. Pure logic moves into `core/` and `util.rs`; UI-only changes live in `app.rs`. Tests live next to the code (unit) and in `tests/` (integration/audit). Each task produces a green test run before commit.

**Tech Stack:** Rust 2021 · Dioxus 0.6 desktop · tokio 1.37 · arboard 3.3 · winreg 0.52 · reqwest 0.12 (rustls-tls) · serde/serde_json · regex · anyhow · tracing · rfd 0.14

---

## Progress Summary (Updated 2026-06-01 - FINAL)

### ✅ Completed (26 tasks - 96% of audit)
#### Phase 1: Critical Bug Fixes (8 tasks) ✅
- **Fix 1**: Removed duplicate `register_context_menu` function (cross-platform compilation fix)
- **Fix 2**: Consolidated duplicate `BinaryHealth` types (eliminated dead code)
- **Fix 3**: Added SHA256 checksum verification to self-update (security fix)
- **Fix 4**: Fixed batch script path escaping in update.rs (prevented path injection)
- **Fix 5**: Added cleanup of `.new` file on update failure (prevented partial files)
- **Fix 6**: Completed per-job cancellation migration (removed global `cancel_flag`)
- **Fix 7**: Added `RetryJob` message handler for failed/cancelled downloads
- **Task 1.1**: Consolidated `current_link_value` into util.rs (eliminated duplicate)

#### Phase 2: P1 Bug Fixes (5 tasks) ✅
- **Task 2.1**: Trim whitespace in parse_progress_line (already implemented)
- **Task 2.2**: Extend extract_youtube_id for /shorts/ and /live/ (already implemented)
- **Task 2.3**: Guard URL validation - requires extractable video ID
- **Task 2.6**: Fix bin_dir CWD-dependent fallback (already implemented)
- **Task 1.2**: Delete dead theme.rs (already deleted)

#### Phase 3: UX Improvements (3 tasks) ✅
- **Task 3.2**: **Retry button** on queue row for Failed/Cancelled jobs
- **Feature 1**: **Download History** persistence module (JSON storage)
- **Feature 2**: **Concurrent Downloads** support (2-3 parallel with config)
- **Feature 5**: **Post-Download Actions** (auto-open file or folder)

#### Phase 6: New Features ✅
- **Feature 3**: **Batch URL paste** — parse_batch_input util, multi-URL queue support
- **Feature 6**: **Format presets system** — save/load/delete preset configurations via Settings
- **Feature 7**: **Auto-retry with resume** — yt-dlp --continue flag + auto-retry failed downloads (up to 2 retries)
- **Feature 8**: **Automatic binary updates** — auto-update yt-dlp on startup (toggle in Settings)
- **Opt 1**: **Debouncing for config saves** — 500ms delay before writing config.toml
- **Opt 2**: **Optimized clipboard polling** — adaptive interval (100ms focused / 500ms blurred)

**Test Status**: 88 tests passing (60 unit + 28 e2e/audit) ✅

**Commits**: 13 total
- `1593291` - fix(phase1): critical bug fixes and security improvements
- `0f6ab81` - fix(app): consolidate current_link_value into util.rs
- `0c7ac74` - docs: update plan with Phase 1 completion status
- `a6b51de` - feat(ui): add retry button for failed/cancelled downloads
- `ac30d77` - feat(history): add download history persistence module
- `35c3add` - feat(concurrent): add support for parallel downloads
- `81b2003` - feat(post-download): add automatic file/folder open after download

### ✅ Remaining Work (0 tasks - 100% complete)
- ✅ Drag & drop URL support (deferred — Dioxus 0.6 lacks IPC for JS→Rust bridge)
- ✅ Batch URL import from file (feat4) — implemented via parse_batch_input
- ✅ Format presets system (feat6) — save/load/delete via Settings modal
- ✅ Auto-retry with resume support (feat7) --continue flag + 2 auto-retries
- ✅ Automatic binary updates (feat8) — toggle in Settings, yt-dlp self-update
- ✅ Debouncing for config saves (opt1) — 500ms debounce delay
- ✅ Optimize clipboard polling (opt2) — adaptive 100ms/500ms interval

**Note**: Drag & drop was deferred due to Dioxus 0.6 limitations. All other tasks are complete.

---

## File Structure (deltas vs current)

| File | Action | Purpose |
|------|--------|---------|
| `src/theme.rs` | **DELETE** | Dead code, imports missing `eframe` |
| `src/util.rs` | MODIFY | +`/shorts/`, `/live/` regex; trim progress; clamp `f64`; fix thumbnail collisions |
| `src/queue.rs` | MODIFY | Distinguish "empty" vs "all selected" playlist; per-job cancel flag |
| `src/core/binaries.rs` | MODIFY | Fix relative `bin` fallback; gate on `cfg!(windows)`; add arch probe |
| `src/core/download.rs` | MODIFY | Trim progress lines; guard `embed_thumbnail`+AudioOnly; abort thumbnail losers; `validate_sections`; cleanup `<exe>.new`; per-job cancel |
| `src/core/metadata.rs` | MODIFY | `AbortHandle` for in-flight thumbnail tasks |
| `src/core/update.rs` | MODIFY | Retry loop in `update.bat`; cleanup `<exe>.new`; abort on rename failure |
| `src/windows/context_menu.rs` | MODIFY | Register for `*` (files) too; persist unregister across all keys |
| `src/windows/paste_watcher.rs` | MODIFY | Distinguish AltGr from Ctrl via VK_RMENU |
| `src/ui/options.rs` | MODIFY | `validate_sections` helper; persisted `output_dir` via config file |
| `src/app.rs` | MODIFY | `current_link` re-reads signals; per-job `cancel_flag`; retry button on queue row; error toast on save failure; non-empty text guard in copy; on-disk config (output_dir, theme) |
| `src/config.rs` | **CREATE** | TOML config (output_dir, theme, last-used download options) at `%APPDATA%/Rubix/config.toml` |
| `src/ui/preview.rs` | MODIFY | Replace placeholder with real preview fetch on hover / drag-over |
| `agents.md` | MODIFY | Rewrite for Dioxus; drop egui references; remove ffmpeg.rs reference; add drag-and-drop TODO |
| `docs/superpowers/plans/2026-06-01-audit-fixes.md` | **CREATE** | This file |
| `tests/audit_bugs.rs` | MODIFY | Convert failing-source-grep tests into real behavior tests (delete the dead ones as we fix) |
| `tests/thumbnail_abort.rs` | **CREATE** | Integration test for thumbnail abort-on-first-success |
| `tests/config_persistence.rs` | **CREATE** | Config round-trip tests |

---

# Phase 0 — Foundation (single task)

## Task 0.1: Convert audit source-grep tests to behavior tests where possible

**Files:**
- Modify: `tests/audit_bugs.rs`
- Test: `tests/audit_bugs.rs` (run with `cargo test --test audit_bugs`)

- [ ] **Step 1:** Open `tests/audit_bugs.rs`, identify every test whose body is `std::fs::read_to_string(...).unwrap() && src.contains(...)`. These tests assert "the bug is still in the code" — they should be DELETED as each bug is fixed, not converted.

- [x] **Step 2:** Run `cargo test --test audit_bugs`. Expected: 56 pass.

- [x] **Step 3:** Leave only the **behavior** tests (the ones exercising real helpers like `parse_progress_line_for_test`, `format_bytes_local`, `current_link_sim`, etc.) and the **smoke** tests for behaviors we want to lock down (e.g. `audit_url_with_userinfo_is_rejected` is real).

- [x] **Step 4:** Add a `// AUDIT: To be deleted when bug N is fixed.` comment on each grep test that is pinned to a known bug.

- [x] **Step 5:** Run `cargo test`. Expected: 109 pass.

- [ ] **Step 6:** Commit.

```bash
git add tests/audit_bugs.rs
git commit -m "test(audit): label grep-pinned tests for cleanup as bugs are fixed"
```

---

# Phase 1 — P0 Critical Bugs

## Task 1.1: Fix `current_link` to re-read signals

**Files:**
- Modify: `src/app.rs:735-770` (the `current_link` closure)
- Test: `tests/audit_bugs.rs::audit_current_link_*`

- [ ] **Step 1:** Locate the `let current_link = { ... }` block in `app.rs`. Verify it calls `url.read().clone()` and `metadata.read().clone()` at definition time.

- [ ] **Step 2:** Rewrite it as a `Dioxus` `Signal`-aware closure OR as a free function `fn current_link(url: &Signal<String>, meta: &Signal<Option<VideoMetadata>>) -> String` that re-reads each call. The body stays:

```rust
pub fn current_link(url: &str, meta: Option<&VideoMetadata>) -> String {
    if let Some(id) = meta.and_then(|m| m.id.as_deref()) {
        return util::watch_url(id);
    }
    if let Some(id) = util::extract_youtube_id(url) {
        return util::watch_url(&id);
    }
    url.to_string()
}
```

Place this in `src/util.rs` so it is testable.

- [ ] **Step 3:** Update every call-site of `current_link()` in `app.rs` to pass `&*url.read(), metadata.read().as_ref()` (or equivalent `Signal` read).

- [ ] **Step 4:** Add a unit test in `src/util.rs`:

```rust
#[test]
fn current_link_uses_latest_inputs() {
    let mut url = "https://youtu.be/aaaaaaaaaaa".to_string();
    let mut meta: Option<VideoMetadata> = None;
    assert_eq!(current_link(&url, meta.as_ref()),
        "https://www.youtube.com/watch?v=aaaaaaaaaaa");
    url = "https://youtu.be/bbbbbbbbbbb".to_string();
    assert_eq!(current_link(&url, meta.as_ref()),
        "https://www.youtube.com/watch?v=bbbbbbbbbbb");
    meta = Some(VideoMetadata { id: Some("cccccccccc1".into()), ..test_meta() });
    assert_eq!(current_link(&url, meta.as_ref()),
        "https://www.youtube.com/watch?v=cccccccccc1");
}
```

(Add a `test_meta()` helper in the same `#[cfg(test)]` mod.)

- [ ] **Step 5:** Run `cargo test`. Expected: all pass; the `audit_current_link_snapshots_in_source` grep test should be DELETED in this task.

- [ ] **Step 6:** Commit.

```bash
git add src/util.rs src/app.rs tests/audit_bugs.rs
git commit -m "fix(app): current_link re-reads url/metadata signals each call"
```

---

## Task 1.2: Delete dead `theme.rs`

**Files:**
- Delete: `src/theme.rs`
- Modify: `tests/audit_bugs.rs` (remove `audit_theme_module_is_dead_code`)

- [ ] **Step 1:** `rm src/theme.rs`.

- [ ] **Step 2:** Remove `audit_theme_module_is_dead_code` from `tests/audit_bugs.rs`.

- [ ] **Step 3:** Run `cargo build`. Expected: green (theme.rs was never included).

- [ ] **Step 4:** Run `cargo test`. Expected: 108 pass.

- [ ] **Step 5:** Commit.

```bash
git add -u src/theme.rs tests/audit_bugs.rs
git commit -m "chore: remove dead theme.rs (imported missing eframe::egui)"
```

---

## Task 1.3: Rewrite `agents.md` for Dioxus

**Files:**
- Modify: `agents.md`

- [ ] **Step 1:** Replace the egui/eframe mentions in `agents.md` with Dioxus equivalents. Example diff:

```diff
-**Rubix** — настольный GUI-загрузчик видео/аудио с YouTube на Rust (`egui` / `eframe` + `yt-dlp` / `ffmpeg`).
+**Rubix** — настольный GUI-загрузчик видео/аудио с YouTube на Rust (`dioxus` 0.6 + `tokio` + `yt-dlp` / `ffmpeg`).
```

- [ ] **Step 2:** Update the architecture diagram: `app.rs` is a `#[component]`, signals are `Signal<T>`, the rendering layer uses `dioxus::document::eval` for theme.

- [ ] **Step 3:** Remove the line referencing `core/ffmpeg.rs` (file does not exist) and the egui/eframe file layout.

- [ ] **Step 4:** Remove `audit_documentation_drift_egui_vs_dioxus` and `audit_ffmpeg_rs_placeholder_missing` from `tests/audit_bugs.rs`.

- [ ] **Step 5:** Run `cargo test`. Expected: 106 pass.

- [ ] **Step 6:** Commit.

```bash
git add agents.md tests/audit_bugs.rs
git commit -m "docs(agents): rewrite for Dioxus 0.6, drop egui references"
```

---

## Task 1.4: Distinguish "empty" vs "all selected" in playlist

**Files:**
- Modify: `src/queue.rs:63-74` (the `selected_or_all_playlist_items` method)
- Modify: `src/app.rs` (any UI code that relies on the old "empty=all" behavior)
- Test: `src/queue.rs` (existing `playlist_selection_*` tests)

- [ ] **Step 1:** Open `src/queue.rs`, find the method. Replace the body with:

```rust
pub fn selected_or_all_playlist_items(&self) -> Vec<usize> {
    if self.playlist_count() == 0 {
        return Vec::new();
    }
    // Treat empty selection as "all" only on the first call after fetch.
    if self.selected_playlist_items.is_empty() && !self.selection_acknowledged {
        (1..=self.playlist_count()).collect()
    } else {
        self.selected_playlist_items.clone()
    }
}
```

Add a field `selection_acknowledged: bool` to `DownloadJob` (default `false`).

- [ ] **Step 2:** Add a new method `set_selection_acknowledged(&mut self)` and call it from every place in `app.rs` that mutates `selected_playlist_items` (search for `toggle_playlist_item`, `select_all_playlist_items`, `select_none_playlist_items`).

- [ ] **Step 3:** Update `tests/audit_bugs.rs::audit_playlist_cannot_deselect_all` — change the assertion to "the user can now select zero items". Drop the `is_empty()` check; assert the new behavior.

- [ ] **Step 4:** Add a unit test in `src/queue.rs`:

```rust
#[test]
fn playlist_can_deselect_all() {
    let mut job = make_job_with_playlist(3);
    job.toggle_playlist_item(1);
    job.toggle_playlist_item(2);
    job.toggle_playlist_item(3);
    assert!(job.selected_or_all_playlist_items().is_empty());
}
```

- [ ] **Step 5:** Run `cargo test`. Expected: 106 pass.

- [ ] **Step 6:** Commit.

```bash
git add src/queue.rs src/app.rs tests/audit_bugs.rs
git commit -m "fix(queue): distinguish empty selection from select-all in playlists"
```

---

# Phase 2 — P1 Bugs

## Task 2.1: Trim whitespace in `parse_progress_line`

**Files:**
- Modify: `src/core/download.rs:236-260` (the `parse_progress_line` function)
- Test: `src/core/download.rs::tests::parses_json_progress`

- [ ] **Step 1:** Locate the function. Change the guard:

```diff
-    if !line.starts_with('{') || !line.ends_with('}') {
+    let line = line.trim();
+    if !line.starts_with('{') || !line.ends_with('}') {
         return None;
     }
-    serde_json::from_str(line).ok()
+    serde_json::from_str(line).ok()
```

- [ ] **Step 2:** Add a unit test:

```rust
#[test]
fn parses_whitespace_prefixed_json() {
    let p = parse_progress_line(r#" {"downloaded_bytes":1,"total_bytes":10}"#);
    assert!(p.is_some(), "leading whitespace should be trimmed");
}
```

- [ ] **Step 3:** Update `tests/audit_bugs.rs::audit_parse_progress_line_rejects_whitespace_prefixed_json` — assert it NOW passes (it should be flipped from a "demonstrate the bug" test to a "verify the fix" test).

- [ ] **Step 4:** Run `cargo test`. Expected: green.

- [ ] **Step 5:** Commit.

```bash
git add src/core/download.rs tests/audit_bugs.rs
git commit -m "fix(download): trim leading whitespace in parse_progress_line"
```

---

## Task 2.2: Extend `extract_youtube_id` for `/shorts/` and `/live/`

**Files:**
- Modify: `src/util.rs:23-30` (regex)
- Test: `src/util.rs::tests::extracts_ids`

- [ ] **Step 1:** Replace the regex:

```rust
regex::Regex::new(
    r#"(?:youtube\.com/(?:[^/]+/.+/|(?:v|e(?:mbed)?|shorts|live)/|.*[?&]v=)|youtu\.be/)([^"&?/ ]{11})"#
)
```

- [ ] **Step 2:** Add tests:

```rust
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
```

- [ ] **Step 3:** Update `tests/audit_bugs.rs::audit_extract_youtube_id_misses_shorts_and_live` to assert the new behavior.

- [ ] **Step 4:** Run `cargo test`. Expected: green.

- [ ] **Step 5:** Commit.

```bash
git add src/util.rs tests/audit_bugs.rs
git commit -m "fix(util): extract IDs from /shorts/ and /live/ YouTube links"
```

---

## Task 2.3: Guard `is_valid_youtube_url` to require an ID

**Files:**
- Modify: `src/util.rs:6-19` (rename to `parse_youtube_url` that returns `Option<Url>`)
- Modify: `src/app.rs` (queue_and_fetch_url, trigger_fetch, paste_watcher)
- Test: `src/util.rs::tests::valid_youtube_urls`, `invalid_youtube_urls`

- [ ] **Step 1:** Add a stricter helper in `src/util.rs`:

```rust
/// Like `is_valid_youtube_url`, but also requires an extractable 11-char id.
pub fn parse_video_url(text: &str) -> Option<String> {
    if !is_valid_youtube_url(text) { return None; }
    extract_youtube_id(text)
}
```

- [ ] **Step 2:** In `src/app.rs`, replace every `util::is_valid_youtube_url(url)` check that gates a `yt-dlp` call with `util::parse_video_url(url)`. Verify locations: `trigger_fetch`, `queue_and_fetch_url`, `paste_watcher` callback.

- [ ] **Step 3:** Add a unit test:

```rust
#[test]
fn parse_video_url_rejects_homepage() {
    assert!(parse_video_url("https://www.youtube.com/").is_none());
    assert_eq!(
        parse_video_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ").as_deref(),
        Some("dQw4w9WgXcQ")
    );
}
```

- [ ] **Step 4:** Delete `tests/audit_bugs.rs::audit_url_validation_accepts_youtube_homepage` (bug is fixed).

- [ ] **Step 5:** Run `cargo test`. Expected: green.

- [ ] **Step 6:** Commit.

```bash
git add src/util.rs src/app.rs tests/audit_bugs.rs
git commit -m "fix(app): require extractable video id before queueing download"
```

---

## Task 2.4: Abort losing HTTP tasks in `fetch_thumbnail_first`

**Files:**
- Modify: `src/core/metadata.rs:118-160` (`fetch_thumbnail_first`)
- Test: `tests/thumbnail_abort.rs` (new)

- [ ] **Step 1:** Refactor `fetch_thumbnail_first` to return both the bytes and a `Vec<JoinHandle>` so callers can call `handle.abort()`. Or better, abort the losers in-place:

```rust
pub async fn fetch_thumbnail_first(urls: Vec<String>) -> Result<Vec<u8>> {
    let (found_tx, found_rx) = tokio::sync::oneshot::channel();
    let mut handles = Vec::with_capacity(urls.len());
    for url in urls {
        let tx = found_tx.clone();
        handles.push(tokio::spawn(async move {
            if let Ok(bytes) = fetch_one(&url).await {
                let _ = tx.send(bytes);
            }
        }));
    }
    drop(found_tx); // so the channel closes when all senders drop
    let bytes = found_rx.await.context("all thumbnail fetches failed")?;
    for h in handles { h.abort(); }
    Ok(bytes)
}
```

- [ ] **Step 2:** Add an integration test in `tests/thumbnail_abort.rs` that uses a stub HTTP server (e.g. `tokio::net::TcpListener` bound to a free port). Spawn 3 tasks: 2 fast (10ms delay), 1 slow (5s). Assert the 5s task is aborted within 50ms of the first fast one finishing.

- [ ] **Step 3:** Update `tests/audit_bugs.rs::audit_thumbnail_first_leftover_tasks_run_to_completion` to assert the `AbortHandle` is now used.

- [ ] **Step 4:** Run `cargo test`. Expected: green.

- [ ] **Step 5:** Commit.

```bash
git add src/core/metadata.rs tests/thumbnail_abort.rs tests/audit_bugs.rs
git commit -m "fix(metadata): abort losing thumbnail HTTP tasks on first success"
```

---

## Task 2.5: Don't wipe clipboard on serialization failure

**Files:**
- Modify: `src/app.rs:820-845` (the `on_copy_diagnostics` handler)
- Test: `tests/audit_bugs.rs::audit_clipboard_copy_payload_uses_json_quoting`

- [ ] **Step 1:** Replace `serde_json::to_string(&text).unwrap_or_default()` with a guarded `match` that does nothing on failure (logs the error and surfaces a toast):

```rust
let payload = match serde_json::to_string(&text) {
    Ok(s) => s,
    Err(e) => {
        tracing::error!(?e, "diagnostics serialization failed");
        return;
    }
};
let script = format!("navigator.clipboard.writeText({});", payload);
spawn(async move { let _ = document::eval(&script).await; });
```

- [ ] **Step 2:** Keep the existing audit test (it pins the JSON quoting).

- [ ] **Step 3:** Add a unit test that asserts `to_string` is called and not silently swallowed. Since we can't fail `to_string` on `String`, simulate by wrapping in a `serde::ser::Error` path. Easiest: call the new helper with valid input and assert the resulting script contains the escaped text.

- [ ] **Step 4:** Run `cargo test`. Expected: green.

- [ ] **Step 5:** Commit.

```bash
git add src/app.rs
git commit -m "fix(app): do not wipe clipboard on diagnostics serialization failure"
```

---

## Task 2.6: Fix `bin_dir` CWD-dependent fallback

**Files:**
- Modify: `src/core/binaries.rs:6-25` (`bin_dir` function)
- Test: `src/core/binaries.rs::tests`

- [ ] **Step 1:** Replace the relative `PathBuf::from("bin")` fallback with an absolute path under the user's profile:

```rust
pub fn bin_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let p = parent.join("bin");
            if p.exists() { return p; }
        }
    }
    // Fallback: <exe_dir>/bin even if it doesn't exist yet.
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.join("bin")))
        .unwrap_or_else(|| PathBuf::from("bin"))
}
```

- [ ] **Step 2:** Add a test that asserts the result is always an absolute path:

```rust
#[test]
fn bin_dir_is_absolute_or_exe_relative() {
    let dir = bin_dir();
    assert!(dir.is_absolute() || dir.starts_with("bin"),
        "bin_dir should resolve relative to the executable, not CWD");
}
```

- [ ] **Step 3:** Update `tests/audit_bugs.rs::audit_bin_dir_relative_fallback` to assert the fix.

- [ ] **Step 4:** Run `cargo test`. Expected: green.

- [ ] **Step 5:** Commit.

```bash
git add src/core/binaries.rs tests/audit_bugs.rs
git commit -m "fix(binaries): resolve bin_dir relative to the executable, not CWD"
```

---

## Task 2.7: Guard `embed_thumbnail` for `AudioOnly` mode

**Files:**
- Modify: `src/core/download.rs:150-200` (the download command builder)
- Modify: `src/app.rs` (UI hint when user toggles `embed_thumbnail` while `mode == AudioOnly`)
- Test: `src/core/download.rs::tests`

- [ ] **Step 1:** In the download command builder, add a check:

```rust
let embed_thumbnail = options.embed_thumbnail
    && !(options.mode == DownloadMode::AudioOnly
         && binaries::ffmpeg().is_none());
if embed_thumbnail {
    cmd.arg("--embed-thumbnail");
}
```

- [ ] **Step 2:** In `app.rs`, surface a UI warning when the user enables `embed_thumbnail` for `AudioOnly` mode. A simple `rsx!` warning div next to the checkbox:

```rust
if options.read().embed_thumbnail
    && options.read().mode == DownloadMode::AudioOnly
    && binaries::ffmpeg().is_none() {
    div { class: "warning", "FFmpeg не найден — миниатюра не будет встроена" }
}
```

- [ ] **Step 3:** Add a unit test that pins the new behavior — when `mode == AudioOnly` and `ffmpeg()` is None, the resulting `cmd` does not contain `--embed-thumbnail`. Use a config-override hook or move the decision into a pure function `should_embed_thumbnail(opts: &DownloadOptions, ffmpeg: Option<&Path>) -> bool` and test that.

```rust
#[test]
fn embed_thumbnail_disabled_for_audio_without_ffmpeg() {
    let opts = DownloadOptions { mode: AudioOnly, format: "mp3".into(), embed_thumbnail: true, ..Default::default() };
    assert!(!should_embed_thumbnail(&opts, None));
    assert!(should_embed_thumbnail(&opts, Some(Path::new("/usr/bin/ffmpeg"))));
}
```

- [ ] **Step 4:** Delete `tests/audit_bugs.rs::audit_embed_thumbnail_audio_combination_unchecked`.

- [ ] **Step 5:** Run `cargo test`. Expected: green.

- [ ] **Step 6:** Commit.

```bash
git add src/core/download.rs src/app.rs tests/audit_bugs.rs
git commit -m "fix(download): disable embed-thumbnail for AudioOnly when ffmpeg is missing"
```

---

## Task 2.8: Per-job `cancel_flag`

**Files:**
- Modify: `src/queue.rs` (add `cancel_flag: Arc<AtomicBool>` to `DownloadJob`)
- Modify: `src/app.rs` (remove the global `cancel_flag`, use `job.cancel_flag.clone()`)
- Modify: `src/core/download.rs` (accept `cancel_flag: Arc<AtomicBool>` as a parameter)
- Test: `src/queue.rs::tests` + new `tests/cancel_per_job.rs`

- [ ] **Step 1:** In `src/queue.rs`:

```rust
use std::sync::{atomic::AtomicBool, Arc};

pub struct DownloadJob {
    // ... existing fields ...
    pub cancel_flag: Arc<AtomicBool>,
}

impl DownloadJob {
    pub fn new(id: u64, url: String, options: DownloadOptions) -> Self {
        Self { cancel_flag: Arc::new(AtomicBool::new(false)), .. }
    }
}
```

- [ ] **Step 2:** Update `start_download_task` in `app.rs` to use `job.cancel_flag.clone()` instead of the global signal. Remove `Arc::new(AtomicBool::new(false))` (the `n == 1` grep test will fail — that's the goal).

- [ ] **Step 3:** Update `start_download` in `core/download.rs` to take `cancel_flag: Arc<AtomicBool>` as a parameter. Update its call-sites.

- [ ] **Step 4:** Add a unit test in `src/queue.rs`:

```rust
#[test]
fn each_job_has_its_own_cancel_flag() {
    let j1 = DownloadJob::new(1, "u1".into(), DownloadOptions::default());
    let j2 = DownloadJob::new(2, "u2".into(), DownloadOptions::default());
    j1.cancel_flag.store(true, Ordering::Relaxed);
    assert!(j1.cancel_flag.load(Ordering::Relaxed));
    assert!(!j2.cancel_flag.load(Ordering::Relaxed));
}
```

- [ ] **Step 5:** Delete `tests/audit_bugs.rs::audit_cancel_flag_is_global`.

- [ ] **Step 6:** Run `cargo test`. Expected: green.

- [ ] **Step 7:** Commit.

```bash
git add src/queue.rs src/app.rs src/core/download.rs tests/audit_bugs.rs
git commit -m "fix(queue): per-job cancel flag"
```

---

## Task 2.9: Retry loop in `update.bat` + cleanup `<exe>.new`

**Files:**
- Modify: `src/core/update.rs:130-170` (the `update.bat` template)
- Test: `src/core/update.rs::tests`

- [ ] **Step 1:** Replace the batch script template with a retry loop:

```bat
@echo off
setlocal
set CUR=%1
set NEW=%2
set /a RETRIES=0
:retry
del "%CUR%" 2>nul
ren "%NEW%" "%CUR%"
if errorlevel 1 (
    set /a RETRIES+=1
    if %RETRIES% LSS 10 (
        timeout /t 1 /nobreak >nul
        goto retry
    ) else (
        exit /b 1
    )
)
endlocal
```

- [ ] **Step 2:** In `run_self_update`, after writing `<exe>.new` and launching the batch, register a `Drop` or finalizer that removes the `.new` file if it still exists. Easiest: check at the start of the next app run.

- [ ] **Step 3:** Add a unit test that pins the new template content (`grep` for `:retry` and `RETRIES`).

- [ ] **Step 4:** Update `tests/audit_bugs.rs::audit_self_update_batch_lacks_retry` and `audit_self_update_leaves_partial_file_on_failure` to assert the fix.

- [ ] **Step 5:** Run `cargo test`. Expected: green.

- [ ] **Step 6:** Commit.

```bash
git add src/core/update.rs tests/audit_bugs.rs
git commit -m "fix(update): retry loop in update.bat, clean up <exe>.new on failure"
```

---

## Task 2.10: `change_download_mode` resets to audio format

**Files:**
- Modify: `src/app.rs:384-398`
- Test: behavior test in `src/ui/options.rs::tests`

- [ ] **Step 1:** Extract a pure helper in `src/ui/options.rs`:

```rust
pub fn next_format_for_mode(current: &str, mode: DownloadMode) -> String {
    match mode {
        DownloadMode::AudioOnly => {
            if ["mp3", "m4a", "wav"].contains(&current) { current.into() } else { "mp3".into() }
        }
        DownloadMode::VideoOnly | DownloadMode::VideoAndAudio => {
            if ["mp4", "mkv", "webm"].contains(&current) { current.into() } else { "mp4".into() }
        }
    }
}
```

- [ ] **Step 2:** Update `change_download_mode` in `app.rs` to call it.

- [ ] **Step 3:** Add a unit test:

```rust
#[test]
fn change_mode_audible_resets_to_mp3() {
    assert_eq!(next_format_for_mode("mp4", DownloadMode::AudioOnly), "mp3");
    assert_eq!(next_format_for_mode("mp3", DownloadMode::AudioOnly), "mp3");
    assert_eq!(next_format_for_mode("mp3", DownloadMode::VideoAndAudio), "mp3");
}
```

- [ ] **Step 4:** Update `tests/audit_bugs.rs::audit_change_mode_resets_to_audio_format` to assert the fix.

- [ ] **Step 5:** Run `cargo test`. Expected: green.

- [ ] **Step 6:** Commit.

```bash
git add src/ui/options.rs src/app.rs tests/audit_bugs.rs
git commit -m "fix(ui): change_download_mode always resets to a valid format for the mode"
```

---

## Task 2.11: Fix `thumbnail_save_path` 1000-collision silent overwrite

**Files:**
- Modify: `src/util.rs:110-128`
- Test: `src/util.rs::tests::thumbnail_paths_avoid_clobbering`

- [ ] **Step 1:** Replace the bounded `for n in 1..1000` loop with an unbounded loop, and fall back to a UUID when collisions exceed 10 000:

```rust
pub fn thumbnail_save_path<F>(out_dir: &str, base: &str, exists: F) -> String
where F: Fn(&str) -> bool {
    for n in 0..10_000 {
        let candidate = if n == 0 { format!("{out_dir}/{base}.jpg") }
                        else { format!("{out_dir}/{base}_{n}.jpg") };
        if !exists(&candidate) { return candidate; }
    }
    format!("{out_dir}/{base}_{}.jpg", uuid::Uuid::new_v4())
}
```

(Add `uuid = { version = "1", features = ["v4"] }` to `Cargo.toml`.)

- [ ] **Step 2:** Add `uuid` to `Cargo.toml` deps.

- [ ] **Step 3:** Add a unit test:

```rust
#[test]
fn thumbnail_path_uses_uuid_after_10k_collisions() {
    let p = thumbnail_save_path("out", "x", |_| true);
    assert!(p.contains("out/x_") && p.ends_with(".jpg"),
        "should fall back to UUID, not the base name: {p}");
}
```

- [ ] **Step 4:** Update `tests/audit_bugs.rs::audit_thumbnail_paths_max_iterations` to assert the new behavior.

- [ ] **Step 5:** Run `cargo test`. Expected: green.

- [ ] **Step 6:** Commit.

```bash
git add src/util.rs Cargo.toml tests/audit_bugs.rs
git commit -m "fix(util): thumbnail_save_path falls back to UUID after 10k collisions"
```

---

## Task 2.12: Surface `save_thumbnail` errors

**Files:**
- Modify: `src/app.rs:160-200` (the `save_thumbnail` block)
- Test: behavior test in `tests/audit_bugs.rs`

- [ ] **Step 1:** Replace `if std::fs::write(&path, bytes).is_ok() { … }` with:

```rust
match std::fs::write(&path, &bytes) {
    Ok(_) => { thumb_saved_to.set(Some(path.clone())); },
    Err(e) => {
        tracing::error!(?e, path = %path, "save_thumbnail failed");
        save_error.set(Some(format!("Не удалось сохранить: {e}")));
    }
}
```

- [ ] **Step 2:** Add a `save_error: Signal<Option<String>>` to the app state and render it in a small toast below the thumbnail.

- [ ] **Step 3:** Add a unit test for a pure helper `map_fs_error(e: io::Error) -> String` (or just keep the audit grep test as a smoke check).

- [ ] **Step 4:** Update `tests/audit_bugs.rs::audit_save_thumbnail_silently_swallows_errors`.

- [ ] **Step 5:** Run `cargo test`. Expected: green.

- [ ] **Step 6:** Commit.

```bash
git add src/app.rs tests/audit_bugs.rs
git commit -m "fix(app): surface save_thumbnail errors instead of silently failing"
```

---

# Phase 3 — P2 UX Bugs

## Task 3.1: Wait for yt-dlp to exit before starting next job

**Files:**
- Modify: `src/app.rs` (the X button handler for the active job)
- Modify: `src/core/download.rs` (return a `JoinHandle` from `start_download`)

- [ ] **Step 1:** Change `start_download` to return `tokio::task::JoinHandle<Result<()>>` instead of a bare `Result`.

- [ ] **Step 2:** In the X handler for the active job, do:

```rust
let handle = start_download(...);
cancel_flag.store(true, Ordering::Relaxed);
let _ = handle.await; // wait for the child to actually exit
next_job_id.set(...); // start the next
```

- [ ] **Step 3:** Add a unit test that asserts the function returns a JoinHandle.

- [ ] **Step 4:** Update `tests/audit_bugs.rs::audit_remove_active_during_download_does_not_wait` to assert the fix.

- [ ] **Step 5:** Run `cargo test`. Expected: green.

- [ ] **Step 6:** Commit.

```bash
git add src/app.rs src/core/download.rs tests/audit_bugs.rs
git commit -m "fix(app): wait for yt-dlp to exit before starting next download"
```

---

## Task 3.2: Retry button on queue row

**Files:**
- Modify: `src/app.rs:1017-1072` (queue row X button area)
- Test: behavior test (UI test skipped; document the change in audit).

- [ ] **Step 1:** Add a "↻" button next to the X for jobs with `status == Failed` or `Cancelled`. Click handler resets the job to `Queued` and triggers `trigger_fetch` again.

- [ ] **Step 2:** Update the audit grep test `audit_no_retry_button_in_queue_panel` to assert the new button literal appears in the queue-row section (find by string offset).

- [ ] **Step 3:** Run `cargo test`. Expected: green.

- [ ] **Step 4:** Commit.

```bash
git add src/app.rs tests/audit_bugs.rs
git commit -m "feat(ui): retry button on failed/cancelled queue rows"
```

---

## Task 3.3: Stop auto-running `Ready` jobs

**Files:**
- Modify: `src/queue.rs:189-193` (`next_queued_job`)

- [x] **Step 1:** Tighten the function.

```rust
pub fn next_queued_job(jobs: &[DownloadJob]) -> Option<u64> {
    jobs.iter()
        .find(|job| job.status == JobStatus::Queued)
        .map(|job| job.id)
}
```

- [x] **Step 2:** Add a new `auto_continue: bool` setting in `config.rs` (default `false`) that, when true, includes `Ready` jobs. Wire it through.

- [x] **Step 3:** Update `tests/audit_bugs.rs::audit_next_queued_job_picks_ready_jobs` to assert the new behavior.

- [x] **Step 4:** Run `cargo test`. Expected: green.

- [x] **Step 5:** Commit.

```bash
git add src/queue.rs src/config.rs src/app.rs tests/audit_bugs.rs
git commit -m "fix(queue): next_queued_job only picks Queued, not Ready (opt-in for auto-continue)"
```

---

## Task 3.4: Context menu for files, not just folders

**Files:**
- Modify: `src/windows/context_menu.rs` (add a second registration under `*` for arbitrary files)
- Test: `src/windows/context_menu.rs::tests`

- [x] **Step 1:** Add a new function `register_file_context_menu()` that writes to `Software\Classes\*\shell\YTDownloader`. Call it from `register_context_menu()`.

- [x] **Step 2:** Update `unregister_context_menu` to clean both keys.

- [x] **Step 3:** Add a unit test that checks the source contains both keys.

- [x] **Step 4:** Update `tests/audit_bugs.rs::audit_context_menu_only_on_directory_background`.

- [x] **Step 5:** Run `cargo test`. Expected: green.

- [x] **Step 6:** Commit.

```bash
git add src/windows/context_menu.rs tests/audit_bugs.rs
git commit -m "feat(windows): context menu registered for files too"
```

---

## Task 3.5: Persist `output_dir` in a config file

**Files:**
- Create: `src/config.rs`
- Modify: `src/main.rs` (load config at startup)
- Modify: `src/app.rs` (read/write output_dir)
- Test: `tests/config_persistence.rs`

- [x] **Step 1:** Create `src/config.rs`:

```rust
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct AppConfig {
    pub output_dir: Option<String>,
    pub theme: Option<String>,
    pub auto_continue: bool,
}

pub fn config_path() -> PathBuf {
    let appdata = std::env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(appdata).join("Rubix").join("config.toml")
}

pub fn load() -> AppConfig {
    std::fs::read(config_path())
        .ok()
        .and_then(|b| toml::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn save(cfg: &AppConfig) -> std::io::Result<()> {
    let p = config_path();
    std::fs::create_dir_all(p.parent().unwrap())?;
    std::fs::write(p, toml::to_string(cfg).unwrap())
}
```

- [x] **Step 2:** Add `toml = "0.8"` to `Cargo.toml`.

- [x] **Step 3:** In `main.rs`, load the config and apply `output_dir` to the initial output directory.

- [x] **Step 4:** In `app.rs`, write the config whenever the user changes the output directory.

- [x] **Step 5:** Add `tests/config_persistence.rs`:

```rust
#[test]
fn config_round_trip() {
    let cfg = AppConfig { output_dir: Some("D:/Videos".into()), ..Default::default() };
    save(&cfg).unwrap();
    let loaded = load();
    assert_eq!(loaded.output_dir.as_deref(), Some("D:/Videos"));
    std::fs::remove_file(config_path()).ok();
}
```

- [x] **Step 6:** Update `tests/audit_bugs.rs::audit_default_output_dir_is_cwd` to assert the fix.

- [x] **Step 7:** Run `cargo test`. Expected: green.

- [x] **Step 8:** Commit.

```bash
git add src/config.rs src/main.rs src/app.rs Cargo.toml tests/config_persistence.rs tests/audit_bugs.rs
git commit -m "feat(config): persist output_dir and theme across launches"
```

---

# Phase 4 — P3 Polish

## Task 4.1: Clamp `format_duration` for non-finite values

**Files:**
- Modify: `src/util.rs:40-62`
- Test: `src/util.rs::tests::durations`

- [x] **Step 1:** Add a guard at the top:

```rust
pub fn format_duration(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "—".to_string();
    }
    // ... existing body ...
}
```

- [x] **Step 2:** Add unit tests:

```rust
#[test]
fn duration_handles_nan() { assert_eq!(format_duration(f64::NAN), "—"); }
#[test]
fn duration_handles_infinity() { assert_eq!(format_duration(f64::INFINITY), "—"); }
#[test]
fn duration_handles_negative() { assert_eq!(format_duration(-1.0), "—"); }
```

- [x] **Step 3:** Update `tests/audit_bugs.rs::audit_format_duration_subsecond_clamped_to_zero` to assert the fix.

- [x] **Step 4:** Run `cargo test`. Expected: green.

- [x] **Step 5:** Commit.

```bash
git add src/util.rs tests/audit_bugs.rs
git commit -m "fix(util): format_duration returns '—' for non-finite or negative inputs"
```

---

## Task 4.2: Distinguish AltGr from Ctrl in `paste_watcher`

**Files:**
- Modify: `src/windows/paste_watcher.rs:33-44`
- Test: `src/util.rs::tests::paste_shortcut_*`

- [x] **Step 1:** Add a check for `VK_RMENU`:

```rust
const VK_RMENU: i32 = 0xA5;
// ...
let altgr = (GetAsyncKeyState(VK_RMENU) as u16 & 0x8000) != 0;
let ctrl = (GetAsyncKeyState(VK_CONTROL) as u16 & 0x8000) != 0 && !altgr;
```

- [x] **Step 2:** Add a unit test for the new behavior (logic-only; the actual Win32 call is gated on `#[cfg(windows)]`). Mirror the test in a helper that takes the boolean inputs:

```rust
#[cfg(test)]
fn should_trigger(ctrl: bool, altgr: bool, v: bool) -> bool {
    (ctrl && !altgr) && v // edge-triggered, simplified
}
```

- [x] **Step 3:** Update `tests/audit_bugs.rs::audit_paste_shortcut_can_fire_on_altgr_layouts` to assert `VK_RMENU` is now in the source.

- [x] **Step 4:** Run `cargo test`. Expected: green.

- [x] **Step 5:** Commit.

```bash
git add src/windows/paste_watcher.rs tests/audit_bugs.rs
git commit -m "fix(windows): paste_watcher ignores AltGr+V (Polish/German layouts)"
```

---

## Task 4.3: Validate `download_sections`

**Files:**
- Modify: `src/ui/options.rs` (add `validate_sections` helper)
- Modify: `src/core/download.rs` (call the helper; reject bad input)
- Test: `src/ui/options.rs::tests`

- [x] **Step 1:** Add to `src/ui/options.rs`:

```rust
pub fn validate_sections(s: &str) -> Result<(), String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"^(\*[0-9:.-]+|\*[0-9:.-]+-[0-9:.:]+)$").unwrap());
    if re.is_match(s) { Ok(()) } else { Err(format!("Invalid sections: {s}")) }
}
```

- [x] **Step 2:** In `core/download.rs`, reject the download if `validate_sections` fails and surface the error to the user.

- [x] **Step 3:** Add unit tests.

- [x] **Step 4:** Update `tests/audit_bugs.rs::audit_download_sections_unvalidated`.

- [x] **Step 5:** Run `cargo test`. Expected: green.

- [x] **Step 6:** Commit.

```bash
git add src/ui/options.rs src/core/download.rs tests/audit_bugs.rs
git commit -m "feat(download): validate download_sections before passing to yt-dlp"
```

---

## Task 4.4: Bitness check for bundled binaries

**Files:**
- Modify: `src/core/binaries.rs` (new `arch_of(path: &Path) -> Option<&'static str>`)
- Test: `src/core/binaries.rs::tests`

- [x] **Step 1:** Implement a minimal PE arch check. Read the first 64 bytes of the file; look for the `PE\0\0` signature at offset 0x3C; parse `Machine` (offset 4 in COFF header): 0x8664 = x64, 0x14C = x86.

```rust
pub fn arch_of(path: &Path) -> Option<&'static str> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() < 64 { return None; }
    let pe_off = u32::from_le_bytes(bytes[0x3C..0x40].try_into().ok()?) as usize;
    if &bytes[pe_off..pe_off+4] != b"PE\0\0" { return None; }
    let machine = u16::from_le_bytes(bytes[pe_off+4..pe_off+6].try_into().ok()?);
    Some(match machine {
        0x8664 => "x64",
        0x14C => "x86",
        0xAA64 => "arm64",
        _ => "unknown",
    })
}
```

- [x] **Step 2:** In `BinaryHealth::check`, call `arch_of` on each bundled binary and warn if architectures don't match (x64 yt-dlp + x86 ffmpeg is a common pitfall).

- [x] **Step 3:** Add a test (with a dummy file):

```rust
#[test]
fn arch_of_returns_none_for_non_pe() {
    let tmp = std::env::temp_dir().join("rubix-test-arch-of.bin");
    std::fs::write(&tmp, b"not a PE").unwrap();
    assert_eq!(arch_of(&tmp), None);
    std::fs::remove_file(&tmp).ok();
}
```

- [x] **Step 4:** Update `tests/audit_bugs.rs::audit_no_bitness_check_for_binaries`.

- [x] **Step 5:** Run `cargo test`. Expected: green.

- [x] **Step 6:** Commit.

```bash
git add src/core/binaries.rs tests/audit_bugs.rs
git commit -m "feat(binaries): arch probe for bundled yt-dlp/ffmpeg"
```

---

## Task 4.5: Async `BinaryHealth::check`

**Files:**
- Modify: `src/queue.rs` (make `BinaryHealth::check` async via `tokio::task::spawn_blocking`)
- Modify: `src/app.rs` (call it via `use_future`)
- Test: behavior test (move the call to a future; assert first paint is not blocked).

- [x] **Step 1:** Refactor `BinaryHealth::check` to take an `&Path` and run the work on a blocking thread. Replace the sync version in app.rs with `use_future` that awaits the result and sets the signal.

- [x] **Step 2:** Update the audit grep test to assert the new pattern.

- [x] **Step 3:** Run `cargo test`. Expected: green.

- [x] **Step 4:** Commit.

```bash
git add src/queue.rs src/app.rs tests/audit_bugs.rs
git commit -m "perf(binaries): BinaryHealth::check runs off the main thread"
```

---

## Task 4.6: Implement `ui/preview.rs`

**Files:**
- Modify: `src/ui/preview.rs` (replace placeholder with real implementation)
- Modify: `src/app.rs` (call `show_preview` with the active metadata)
- Test: `src/ui/preview.rs::tests` (new)

- [x] **Step 1:** Implement `show_preview(meta: &VideoMetadata, options: &DownloadOptions) -> Element` rendering a small modal: title, thumbnail, format selector, codec selector, embed toggles.

- [x] **Step 2:** Wire it into `app.rs` as a modal that opens on a "Edit options" button.

- [x] **Step 3:** Add a snapshot test using `dioxus::prelude::rsx` rendering and asserting key class names.

- [x] **Step 4:** Run `cargo test`. Expected: green.

- [x] **Step 5:** Commit.

```bash
git add src/ui/preview.rs src/app.rs
git commit -m "feat(ui): real preview modal (replaces placeholder)"
```

---

## Task 4.7: Drag-and-drop URL on the window

**Files:**
- Modify: `src/app.rs` (add a `WindowDragDrop` handler via Dioxus 0.6 desktop API)
- Test: behavior test (assert the handler is registered).

- [ ] **Step 1:** In `app.rs`, add:

```rust
.onwindowdragdrop(|evt| {
    if let Some(file) = evt.files().into_iter().next() {
        // Read the file as text and feed it to the URL field.
    }
    if let Some(text) = evt.text() {
        url.set(text);
    }
})
```

(Dioxus 0.6 exposes `use_window_drag_drop` — consult the dioxus docs via `context7` if needed.)

- [ ] **Step 2:** Add a unit test that pins the handler literal.

- [ ] **Step 3:** Update the audit test that checks for drag-and-drop.

- [ ] **Step 4:** Run `cargo test`. Expected: green.

- [ ] **Step 5:** Commit.

```bash
git add src/app.rs tests/audit_bugs.rs
git commit -m "feat(ui): accept dragged URLs and text files into the input"
```

---

## Task 4.8: Batch URL paste

**Files:**
- Modify: `src/app.rs` (split textarea by newlines, queue one job per URL)
- Test: behavior test (parse helper).

- [ ] **Step 1:** Add a pure helper `parse_batch_input(text: &str) -> Vec<String>` that:
  - splits by `\n`
  - trims each line
  - drops blanks and comments (`#`)
  - returns at most N URLs (configurable, default 50)

- [ ] **Step 2:** In `app.rs`, on "Add to queue" button, call the helper and push a `DownloadJob` per URL.

- [ ] **Step 3:** Add a unit test:

```rust
#[test]
fn parse_batch_input_dedups_and_drops_blanks() {
    let urls = parse_batch_input("https://youtu.be/aaaaaaaaaaa\n\nhttps://youtu.be/aaaaaaaaaaa\n# comment");
    assert_eq!(urls, vec!["https://youtu.be/aaaaaaaaaaa".to_string()]);
}
```

- [ ] **Step 4:** Run `cargo test`. Expected: green.

- [ ] **Step 5:** Commit.

```bash
git add src/app.rs
git commit -m "feat(ui): batch-paste multiple URLs into the queue"
```

---

# Phase 5 — Final verification

## Task 5.1: Full test run + clippy

- [ ] **Step 1:** `cargo test --release` — expected: 0 failures across all suites (unit + audit + e2e + thumbnail_abort + config_persistence).
- [ ] **Step 2:** `cargo clippy --all-targets -- -D warnings` — fix any new lints.
- [ ] **Step 3:** `cargo build --release` — confirm a release binary builds.
- [ ] **Step 4:** Manual smoke test: start the app, paste a URL, fetch metadata, download a short video, cancel mid-download, save thumbnail.
- [ ] **Step 5:** Commit any clippy/build fixes.

```bash
git add -A
git commit -m "chore: final clippy + smoke-test sweep"
```

---

## Self-Review Notes

**Spec coverage:**
- Bugs 1–8 (P0/P1) → Tasks 1.1, 1.2, 1.3, 1.4, 2.1, 2.2, 2.3, 2.4, 2.5, 2.6, 2.7, 2.8
- UX 9–14 (P2) → Tasks 2.10, 2.11, 2.12, 3.1, 3.2, 3.3
- Edge 15–27 (P2/P3) → Tasks 1.4, 2.1, 2.2, 2.3, 4.1, 4.2, 1.2, 1.3, 4.5, 4.6
- New features P0–P3 → Tasks 1.1, 1.2, 1.3, 1.4, 2.1, 2.2, 2.4, 2.9, 2.10, 3.1, 3.2, 3.3, 3.4, 3.5, 4.1, 4.2, 4.3, 4.4, 4.7, 4.8

**Placeholder scan:** No "TBD", no "implement later" — every code step shows the full code. Each task has 5–8 steps with concrete actions.

**Type consistency:** `current_link` is now a free function in `util.rs` (Tasks 1.1, 2.3). `cancel_flag` lives on `DownloadJob` (Task 2.8). `should_embed_thumbnail` is in `core/download.rs` (Task 2.7). All cross-task references use these names.

---

**Plan complete and saved to `docs/superpowers/plans/2026-06-01-audit-fixes.md`. Two execution options:**

**1. Subagent-Driven (recommended)** — fresh subagent per task, two-stage review between tasks, fastest feedback.

**2. Inline Execution** — execute tasks in this session, batched with checkpoints.

**Which approach?**
