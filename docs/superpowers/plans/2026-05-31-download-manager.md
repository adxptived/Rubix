# Rubix Download Manager Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a session download queue with playlist selection, retries, advanced yt-dlp options, binary health checks, stderr diagnostics, quality fallback reporting, and safer update comparison.

**Architecture:** Keep downloading in `core::download`, metadata in `core::metadata`, and introduce a small pure `queue` model for job state and playlist selections. The Dioxus app owns the session queue and dispatches one active job at a time, while backend functions expose richer progress/error data without depending on UI state.

**Tech Stack:** Rust 2021, Dioxus Desktop 0.6, Tokio, yt-dlp/ffmpeg, reqwest, semver.

---

### Task 1: Backend Download Options And Diagnostics

**Files:**
- Modify: `Cargo.toml`
- Modify: `src/ui/options.rs`
- Modify: `src/core/download.rs`
- Modify: `src/core/update.rs`

- [ ] Add `semver` dependency.
- [ ] Extend `DownloadOptions` with `subtitle_languages` and `playlist_items`.
- [ ] Pass `--playlist-items` and user subtitle languages to yt-dlp.
- [ ] Read stderr concurrently, keep the last 20 lines, and include them in errors.
- [ ] Parse progress JSON height fields where available for actual quality reporting.
- [ ] Use semver comparison in updater checks.

### Task 2: Queue Model

**Files:**
- Create: `src/queue.rs`
- Modify: `src/main.rs`

- [ ] Define `DownloadJob`, `JobStatus`, `BinaryHealth`, and helpers for creating jobs, choosing playlist items, appending diagnostics, and finding the next queued job.
- [ ] Add unit tests for playlist item formatting and diagnostics tail truncation.
- [ ] Register `mod queue;` in `main.rs`.

### Task 3: Metadata And Thumbnail Retry

**Files:**
- Modify: `src/core/metadata.rs`
- Modify: `src/app.rs`

- [ ] Add HTTP timeouts for thumbnails.
- [ ] Add thumbnail fallback candidates from video id and metadata thumbnail.
- [ ] Track metadata fetch generation per job so stale responses cannot overwrite newer state.
- [ ] Add `Retry metadata` and `Retry thumbnail` actions.

### Task 4: UI Queue, History, Playlist Selection, Advanced Settings

**Files:**
- Modify: `src/app.rs`
- Modify: `src/style.css`

- [ ] Add URL multi-add queue behavior.
- [ ] Render a compact queue/history panel.
- [ ] Render playlist checkboxes with select all/none and use selected indexes for downloads.
- [ ] Render advanced settings for proxy, rate limit, filename template, time range, and subtitle languages.
- [ ] Render diagnostics tail with a copy button.
- [ ] Render binary health checks and install/update buttons.

### Task 5: Verification

**Files:**
- Modify tests only if needed after implementation.

- [ ] Run `cargo fmt`.
- [ ] Run `cargo test`.
- [ ] Run `cargo clippy --all-targets --all-features -- -D warnings`.
- [ ] Run `cargo build --release`.
- [ ] Fix regressions until the commands pass or document any external blocker.

