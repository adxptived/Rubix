# Rubix Improvement Plan

Generated: 2026-06-01
Based on full codebase audit by 3 parallel subagents (UI/UX, Architecture, Windows Integration)

---

## P0 — Critical (breaks core user experience)

### 1. God Component: app.rs is ~2374 lines
**File:** `src/app.rs:454-2373`
**Problem:** Entire app state, logic, event handlers, and 1360 lines of RSX markup in one component. 25+ signals, 161-line message handler, dozens of closures. Untestable, unmaintainable.
**Fix:** Extract sub-components: `UrlBar`, `QueuePanel`, `MetadataCard`, `DownloadProgress`, `SettingsModal`, `UpdaterPanel`. Move domain logic into a `DownloadManager` struct.

### 2. Dual state model: signals + Vec<DownloadJob>
**File:** `src/app.rs:455-481, 1128-1152`
**Problem:** Active job state is duplicated into individual signals (`status`, `metadata`, `download`, etc.) and manually synced from `jobs` vector on every queue switch. Data synchronization nightmare.
**Fix:** Derive active state from `jobs` + `active_job_id` via `use_memo`. Remove duplicated signals.

### 3. AppConfig::load() called on every render pass
**File:** `src/app.rs:1541, 1557, 1973, 2024, 2157`
**Problem:** `AppConfig::load()` reads + parses TOML from disk. Called inside RSX render closures = disk I/O on every re-render. Called twice in `start_next_if_available` (line 263-264).
**Fix:** Load config once into a signal at startup. Mutate in-place, persist on change.

### 4. Context menu %V variable wrong for file entries
**File:** `src/windows/context_menu.rs:16, 44`
**Problem:** `%V` is used for both directory-background and file context menus. For file menus, `%1` is correct (path to selected file). `%V` is undefined in file context menus → passes empty string.
**Fix:** Use `%V` for `Directory\Background`, `%1` for `*\shell`.

### 5. No pause/resume for downloads
**File:** `src/app.rs:1779`
**Problem:** Only "Cancel" exists during download. Users expect pause/resume for large files.
**Fix:** Implement yt-dlp's `--no-continue` toggle and partial file preservation.

---

## P1 — High (significantly impacts usability)

### 6. Window is fixed 480x695, non-resizable
**File:** `src/main.rs:115-116`
**Problem:** Users with long titles, large playlists, or high-DPI displays can't resize.
**Fix:** Make resizable with min-width/min-height constraints. Add responsive CSS.

### 7. No download history persistence
**File:** `src/app.rs:470`
**Problem:** `jobs` vector initialized empty on every launch. Completed downloads lost on restart.
**Fix:** Persist jobs to `%APPDATA%/Rubix/history.json`. Load on startup.

### 8. Error state has no recovery beyond "Dismiss"
**File:** `src/app.rs:1823-1836`
**Problem:** Error UI only shows "Dismiss" and raw error text. No Retry, Edit URL, or Copy error.
**Fix:** Add Retry button (already exists in dropdown, move to prominent position). Add "Copy error" and "Edit URL" actions.

### 9. Paste watcher polls globally, no dedup
**File:** `src/app.rs:767-799`, `src/windows/paste_watcher.rs:34-48`
**Problem:** `GetAsyncKeyState` reads global keyboard state even when app is unfocused. No clipboard content hash tracking → re-processes same URL repeatedly.
**Fix:** Check `GetForegroundWindow` before polling. Track last-seen clipboard hash.

### 10. No notification/toast on background download completion
**File:** `src/app.rs:654-688`
**Problem:** When download completes while user is in another window, no notification appears.
**Fix:** Use Windows toast notifications (`windows-rs` or `winrt-notification` crate).

### 11. Missing CSS classes used in RSX
**File:** `src/style.css` vs `src/app.rs`
**Problem:** 10+ CSS classes used in rsx! are never defined: `playlist-section`, `presets-row`, `presets-label`, `presets-select`, `preset-save-row`, `preset-name-input`, `btn-icon`, `preset-delete-btn`, `status-text`, `presets-section`.
**Fix:** Add missing CSS definitions.

### 12. No DPI awareness manifest
**File:** `build.rs`
**Problem:** No `dpiAware`/`dpiAwareness` manifest entries. Windows DPI-virtualizes the window → blurry on high-DPI displays.
**Fix:** Add DPI awareness manifest via winresource.

### 13. No confirm-before-close while downloading
**File:** `src/app.rs:1030`
**Problem:** Escape key closes the entire app with no confirmation. Active downloads are killed silently.
**Fix:** Show confirmation dialog when downloads are in progress.

### 14. Silent config parse errors
**File:** `src/config.rs:94-99`
**Problem:** Corrupted config file silently resets all user settings to defaults. No logging, no notification.
**Fix:** Log parse errors. Show warning dialog if config was corrupted.

### 15. `build_command` in download.rs is private and untested
**File:** `src/core/download.rs:294-395`
**Problem:** The function that constructs the yt-dlp command line (the core of the app) has zero test coverage. It's private and coupled to Dioxus signals.
**Fix:** Extract as a pure function taking `&DownloadOptions`, make it `pub(crate)`, add comprehensive tests.

---

## P2 — Medium (nice to have, polish)

### 16. All UI strings hardcoded in English
**File:** `src/app.rs` (throughout)
**Problem:** No i18n framework. One error message is in Russian (line 176: "Не удалось сохранить превью"). Mixed languages.
**Fix:** Add `fluent` or `rust-i18n` crate. Externalize all strings.

### 17. No ARIA roles or keyboard focus indicators
**File:** `src/app.rs`, `src/style.css`
**Problem:** Zero `aria-*` attributes. Emoji icon buttons (⛭ × ⋮ ↻ ✓) have no text alternatives. No `:focus-visible` styles. `user-select: none` prevents text copying.
**Fix:** Add ARIA roles, labels, focus styles. Allow text selection on error messages.

### 18. Unused `chrono` dependency
**File:** `Cargo.toml:25`
**Problem:** `chrono` with `serde` feature is declared but never imported anywhere.
**Fix:** Remove from Cargo.toml.

### 19. No playlist search/filter
**File:** `src/style.css:477`
**Problem:** Large playlists in a 150px scrollable container are hard to navigate. No search field.
**Fix:** Add filter input above playlist entries.

### 20. No estimated total time for playlists
**File:** `src/app.rs`
**Problem:** No aggregate progress or "X of Y completed" indicator when downloading playlists.
**Fix:** Track completed/total counts in queue state. Show aggregate progress.

### 21. Diagnostics card covers most of the 480px window
**File:** `src/style.css:978-995`
**Problem:** `position: fixed; width: 400px` on a 480px window = covers 83% of content.
**Fix:** Make it a collapsible panel or use a slide-out drawer.

### 22. Undefined CSS variable `--fg-muted`
**File:** `src/style.css:1103`
**Problem:** `.queue-retry-btn` references `var(--fg-muted)` which is never defined in either theme.
**Fix:** Define `--fg-muted` in both `:root.dark` and `:root.light`.

### 23. No drag-and-drop URL input
**File:** `src/app.rs:1069`
**Problem:** URL input only supports paste/typing. No file-drop or URL drag support.
**Fix:** Add `ondragover`/`ondrop` handlers on the input area.

### 24. Manual CLI argument parsing
**File:** `src/main.rs:56-67`
**Problem:** `if args[1] == "--from-context"` is fragile. No help text, no validation.
**Fix:** Use `clap` with derive macros.

### 25. Missing Windows exe metadata fields
**File:** `build.rs`
**Problem:** Missing `FileVersion`, `ProductVersion`, `LegalCopyright`, `CompanyName`, `OriginalFilename`. Helps with AV whitelisting and diagnostics.
**Fix:** Add all standard fields via `winresource`.

### 26. Help tooltip hardcoded dark in light theme
**File:** `src/style.css:1267`
**Problem:** `.help-icon::after` uses hardcoded `#1e222a` background. In light theme, shows as jarring dark rectangle.
**Fix:** Use `var(--surface)` instead.

### 27. `mix-blend-mode: difference` unreliable across WebView2 versions
**File:** `src/style.css:722-723`
**Problem:** Progress text uses `mix-blend-mode: difference`. Not uniformly supported, can produce unreadable text.
**Fix:** Use a contrasting text shadow or outline instead.

---

## P3 — Low (technical debt, minor improvements)

### 28. `_thumb_save_error` signal written but never read
**File:** `src/app.rs:462`
**Problem:** Error is captured but silently discarded. Either show it or remove the signal.

### 29. `DownloadState` struct mirrors `ProgressUpdate`
**File:** `src/app.rs:13-20` vs `src/core/download.rs:52-62`
**Problem:** Same data with different field names, manually converted.

### 30. `exe_dir()` duplicated in 3 places
**Files:** `src/main.rs:21-24`, `src/core/update.rs:21-27`, `src/core/binaries.rs:12-23`

### 31. `BinaryHealth` defined in queue.rs instead of binaries.rs
**File:** `src/queue.rs:168-247`
**Problem:** Dead comment in binaries.rs line 122 says it was moved but it belongs in binaries module.

### 32. Status mapping `JobStatus -> AppStatus` duplicated
**File:** `src/app.rs:1143-1151`

### 33. Debounced config save spawns tasks without cancellation
**File:** `src/app.rs:557-581`
**Problem:** Each keystroke spawns a task. 20 rapid keystrokes = 20 spawned tasks (they exit early but still waste resources).
**Fix:** Use `CancellationToken` to cancel the previous timer.

### 34. No code signing or installer
**Problem:** No NSIS/WiX config, no code signing, no Scoop/Winget manifests.

---

## Status

| # | Issue | Priority | Status |
|---|-------|----------|--------|
| 1 | God Component | P0 | pending |
| 2 | Dual state model | P0 | pending |
| 3 | Config load on render | P0 | pending |
| 4 | Context menu %V for files | P0 | pending |
| 5 | No pause/resume | P0 | pending |
| 6 | Fixed window size | P1 | pending |
| 7 | No download history | P1 | pending |
| 8 | Error recovery | P1 | pending |
| 9 | Paste watcher global poll | P1 | pending |
| 10 | No toast notifications | P1 | pending |
| 11 | Missing CSS classes | P1 | pending |
| 12 | No DPI manifest | P1 | pending |
| 13 | No close confirmation | P1 | pending |
| 14 | Silent config errors | P1 | pending |
| 15 | Untested build_command | P1 | pending |
| 16 | No i18n | P2 | pending |
| 17 | No accessibility | P2 | pending |
| 18 | Unused chrono | P2 | pending |
| 19 | No playlist search | P2 | pending |
| 20 | No playlist progress | P2 | pending |
| 21 | Diagnostics card overlap | P2 | pending |
| 22 | Undefined CSS variable | P2 | pending |
| 23 | No drag-and-drop | P2 | pending |
| 24 | Manual CLI parsing | P2 | pending |
| 25 | Missing exe metadata | P2 | pending |
| 26 | Dark tooltip in light theme | P2 | pending |
| 27 | mix-blend-mode | P2 | pending |
| 28 | Unused thumb error signal | P3 | pending |
| 29 | DownloadState mirror | P3 | pending |
| 30 | exe_dir duplicated | P3 | pending |
| 31 | BinaryHealth placement | P3 | pending |
| 32 | Status mapping dup | P3 | pending |
| 33 | Debounce without cancel | P3 | pending |
| 34 | No installer/signing | P3 | pending |
