use crate::clipboard::read_clipboard;
use crate::core::download::{start_download, ProgressUpdate};
use crate::core::metadata::{fetch_metadata, VideoMetadata};
use crate::ui::options::{DownloadMode, DownloadOptions};
use crate::util;
use dioxus::prelude::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use base64::Engine;
use tokio::sync::mpsc;

/// Rich progress snapshot shown during a download.
#[derive(Clone, Default)]
pub struct DownloadState {
    pub percent: f32,
    pub status: String,
    pub speed: String,
    pub eta: String,
    pub size: String,
}

#[derive(Default, PartialEq, Clone)]
pub enum AppStatus {
    #[default]
    Idle,
    Fetching,
    Ready,
    Downloading,
    Done,
    Error(String),
}

pub enum AppMessage {
    MetadataFetched(VideoMetadata),
    FetchError(String),
    ThumbnailFetched(Vec<u8>),
    DownloadProgress(ProgressUpdate),
    DownloadComplete,
    DownloadError(String),
    AppUpdateChecked(Result<Option<String>, String>),
    YtDlpUpdated(Result<(), String>),
}

/// State machine for the in-app updater UI (shown in Settings).
#[derive(Clone, Default, PartialEq)]
pub enum UpdateState {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(String),
    Working,
    Error(String),
}

fn spawn_thumbnail_fetch(tx: mpsc::Sender<AppMessage>, url: String) {
    tokio::spawn(async move {
        if let Ok(bytes) = crate::core::metadata::fetch_thumbnail(&url).await {
            let _ = tx.send(AppMessage::ThumbnailFetched(bytes)).await;
        }
    });
}

async fn fetch_playlist_thumbnail(tx: mpsc::Sender<AppMessage>, meta: &VideoMetadata) {
    let direct = meta.thumbnail.clone();
    let first_id = meta
        .entries
        .as_ref()
        .and_then(|e| e.first())
        .map(|e| e.id.clone());
    let thumb_url = direct.or_else(|| first_id.map(|id| util::thumbnail_url(&id)));
    let Some(thumb_url) = thumb_url else { return };
    spawn_thumbnail_fetch(tx, thumb_url);
}

fn trigger_fetch(
    url_val: String,
    tx: mpsc::Sender<AppMessage>,
    status: &mut Signal<AppStatus>,
    metadata: &mut Signal<Option<VideoMetadata>>,
    thumbnail_base64: &mut Signal<Option<String>>,
    thumbnail_bytes: &mut Signal<Option<Vec<u8>>>,
    thumb_saved_to: &mut Signal<Option<String>>,
    show_playlist: &mut Signal<bool>,
) {
    if !util::is_valid_youtube_url(&url_val) {
        status.set(AppStatus::Error("Please enter a valid YouTube link.".to_string()));
        return;
    }

    status.set(AppStatus::Fetching);
    metadata.set(None);
    thumbnail_base64.set(None);
    thumbnail_bytes.set(None);
    thumb_saved_to.set(None);
    show_playlist.set(false);

    let tx_clone = tx.clone();
    let url = url_val.clone();

    // Fast-path for thumbnail (single video)
    if let Some(vid) = util::extract_youtube_id(&url) {
        spawn_thumbnail_fetch(tx_clone.clone(), util::thumbnail_url(&vid));
    }

    tokio::spawn(async move {
        match fetch_metadata(&url).await {
            Ok(meta) => {
                let _ = tx_clone.send(AppMessage::MetadataFetched(meta)).await;
            }
            Err(e) => {
                let _ = tx_clone.send(AppMessage::FetchError(e.to_string())).await;
            }
        }
    });
}

fn save_thumbnail(
    thumbnail_bytes: &Option<Vec<u8>>,
    metadata: &Option<VideoMetadata>,
    options: &DownloadOptions,
    mut thumb_saved_to: Signal<Option<String>>,
) {
    let Some(bytes) = thumbnail_bytes else { return };
    let title = metadata
        .as_ref()
        .map(|m| m.title.clone())
        .unwrap_or_else(|| "thumbnail".to_string());
    let path =
        util::thumbnail_save_path(&options.output_dir, &title, |p| std::path::Path::new(p).exists());
    if std::fs::write(&path, bytes).is_ok() {
        thumb_saved_to.set(Some(path));
    }
}

fn start_download_task(
    url_val: String,
    options_val: DownloadOptions,
    tx: mpsc::Sender<AppMessage>,
    cancel_flag: Arc<AtomicBool>,
    status: &mut Signal<AppStatus>,
    download: &mut Signal<DownloadState>,
) {
    status.set(AppStatus::Downloading);
    download.set(DownloadState {
        percent: 0.0,
        status: "Starting...".to_string(),
        ..Default::default()
    });
    cancel_flag.store(false, Ordering::Relaxed);
    
    let tx_clone = tx.clone();
    
    tokio::spawn(async move {
        let (progress_tx, mut progress_rx) = mpsc::channel(32);

        let tx_inner = tx_clone.clone();
        tokio::spawn(async move {
            while let Some(prog) = progress_rx.recv().await {
                let _ = tx_inner.send(AppMessage::DownloadProgress(prog)).await;
            }
        });

        match start_download(url_val, options_val, progress_tx, cancel_flag).await {
            Ok(_) => {
                let _ = tx_clone.send(AppMessage::DownloadComplete).await;
            }
            Err(e) => {
                let _ = tx_clone.send(AppMessage::DownloadError(e.to_string())).await;
            }
        }
    });
}

fn start_ytdlp_update(tx: mpsc::Sender<AppMessage>, mut ytdlp_update: Signal<UpdateState>) {
    ytdlp_update.set(UpdateState::Working);
    let tx_clone = tx.clone();
    tokio::spawn(async move {
        let result = crate::core::update::update_yt_dlp()
            .await
            .map_err(|e| e.to_string());
        let _ = tx_clone.send(AppMessage::YtDlpUpdated(result)).await;
    });
}

fn start_app_update_check(tx: mpsc::Sender<AppMessage>, mut app_update: Signal<UpdateState>) {
    app_update.set(UpdateState::Checking);
    let tx_clone = tx.clone();
    tokio::spawn(async move {
        let result = crate::core::update::check_for_updates()
            .await
            .map_err(|e| e.to_string());
        let _ = tx_clone.send(AppMessage::AppUpdateChecked(result)).await;
    });
}

fn start_app_install(tx: mpsc::Sender<AppMessage>, mut app_update: Signal<UpdateState>, version: String) {
    app_update.set(UpdateState::Working);
    let tx_clone = tx.clone();
    tokio::spawn(async move {
        if let Err(e) = crate::core::update::run_self_update(&version).await {
            let _ = tx_clone.send(AppMessage::AppUpdateChecked(Err(e.to_string()))).await;
        }
    });
}

fn change_download_mode(mut options: Signal<DownloadOptions>, mode: DownloadMode) {
    let mut opts = options.write();
    opts.mode = mode.clone();
    match mode {
        DownloadMode::AudioOnly => {
            if opts.format != "mp3" && opts.format != "m4a" && opts.format != "wav" {
                opts.format = "mp3".to_string();
            }
        }
        _ => {
            if opts.format == "mp3" || opts.format == "m4a" || opts.format == "wav" {
                opts.format = "mp4".to_string();
            }
        }
    }
}

#[component]
pub fn App(initial_url: String, initial_output_dir: String) -> Element {
    let mut url = use_signal(String::new);
    let mut status = use_signal(|| AppStatus::Idle);
    let mut download = use_signal(DownloadState::default);
    let mut metadata = use_signal(|| None::<VideoMetadata>);
    let mut thumbnail_base64 = use_signal(|| None::<String>);
    let mut thumbnail_bytes = use_signal(|| None::<Vec<u8>>);
    let mut thumb_saved_to = use_signal(|| None::<String>);
    let mut show_playlist = use_signal(|| false);
    let mut options = use_signal(DownloadOptions::default);
    let mut show_settings = use_signal(|| false);
    let mut dark_mode = use_signal(|| true);
    let mut app_update = use_signal(|| UpdateState::Idle);
    let mut ytdlp_update = use_signal(|| UpdateState::Idle);
    let mut focused = use_signal(|| true);
    let mut registered = use_signal(|| {
        #[cfg(windows)]
        {
            crate::windows::context_menu::is_registered()
        }
        #[cfg(not(windows))]
        {
            false
        }
    });

    let cancel_flag = use_hook(|| Arc::new(AtomicBool::new(false)));

    // Channel for background task communication
    let (tx, rx) = use_hook(|| {
        let (tx, rx) = mpsc::channel::<AppMessage>(32);
        (tx, std::rc::Rc::new(std::cell::RefCell::new(Some(rx))))
    });

    // Initialize initial values once
    let mut initialized = use_signal(|| false);
    let tx_for_effect = tx.clone();
    use_effect(move || {
        if !*initialized.read() {
            initialized.set(true);
            if !initial_output_dir.is_empty() {
                options.write().output_dir = initial_output_dir.clone();
            }
            if !initial_url.is_empty() {
                url.set(initial_url.clone());
                trigger_fetch(
                    initial_url.clone(),
                    tx_for_effect.clone(),
                    &mut status,
                    &mut metadata,
                    &mut thumbnail_base64,
                    &mut thumbnail_bytes,
                    &mut thumb_saved_to,
                    &mut show_playlist,
                );
            }
        }
    });

    // Handle root theme updating
    use_effect(move || {
        let mode = if *dark_mode.read() { "dark" } else { "light" };
        let js = format!("document.documentElement.className = '{}';", mode);
        dioxus::document::eval(&js);
    });

    // Disable right-click context menu
    use_effect(move || {
        dioxus::document::eval("document.addEventListener('contextmenu', event => event.preventDefault());");
    });

    // Main event loop to receive background messages
    let tx_clone = tx.clone();
    use_future(move || {
        let tx = tx_clone.clone();
        let rx = rx.clone();
        async move {
            let rx = rx.borrow_mut().take();
            if let Some(mut rx) = rx {
                while let Some(msg) = rx.recv().await {
                    match msg {
                        AppMessage::MetadataFetched(meta) => {
                            let is_playlist = meta.entries.as_ref().map_or(false, |e| !e.is_empty());
                            if is_playlist && thumbnail_base64.read().is_none() {
                                fetch_playlist_thumbnail(tx.clone(), &meta).await;
                            }
                            metadata.set(Some(meta));
                            status.set(AppStatus::Ready);
                        }
                        AppMessage::FetchError(err) => {
                            status.set(AppStatus::Error(err));
                        }
                        AppMessage::ThumbnailFetched(bytes) => {
                            let base64_str = base64::engine::general_purpose::STANDARD.encode(&bytes);
                            thumbnail_base64.set(Some(format!("data:image/jpeg;base64,{}", base64_str)));
                            thumbnail_bytes.set(Some(bytes));
                        }
                        AppMessage::DownloadProgress(prog) => {
                            download.set(DownloadState {
                                percent: prog.percent,
                                status: prog.status,
                                speed: prog.speed,
                                eta: prog.eta,
                                size: prog.size_str,
                            });
                        }
                        AppMessage::DownloadComplete => {
                            status.set(AppStatus::Done);
                        }
                        AppMessage::DownloadError(err) => {
                            status.set(AppStatus::Error(err));
                        }
                        AppMessage::AppUpdateChecked(res) => {
                            app_update.set(match res {
                                Ok(Some(ver)) => UpdateState::Available(ver),
                                Ok(None) => UpdateState::UpToDate,
                                Err(e) => UpdateState::Error(e),
                            });
                        }
                        AppMessage::YtDlpUpdated(res) => {
                            ytdlp_update.set(match res {
                                Ok(()) => UpdateState::UpToDate,
                                Err(e) => UpdateState::Error(e),
                            });
                        }
                    }
                }
            }
        }
    });

    // Windows OS Paste Watcher polling
    let tx_paste = tx.clone();
    use_future(move || {
        let tx = tx_paste.clone();
        async move {
            let mut watcher = crate::windows::paste_watcher::PasteWatcher::default();
            loop {
                tokio::time::sleep(Duration::from_millis(60)).await;
                if *focused.read() && watcher.just_triggered() {
                    if let Some(text) = read_clipboard() {
                        if util::is_valid_youtube_url(&text) {
                            url.set(text.clone());
                            trigger_fetch(
                                text,
                                tx.clone(),
                                &mut status,
                                &mut metadata,
                                &mut thumbnail_base64,
                                &mut thumbnail_bytes,
                                &mut thumb_saved_to,
                                &mut show_playlist,
                            );
                        }
                    }
                }
            }
        }
    });

    // Helper functions inside components to avoid verbose calls
    let is_fetching = matches!(*status.read(), AppStatus::Fetching);
    let is_downloading = matches!(*status.read(), AppStatus::Downloading);

    let on_toggle_context_menu = move |_| {
        #[cfg(windows)]
        {
            if crate::windows::context_menu::is_registered() {
                if crate::windows::context_menu::unregister_context_menu().is_ok() {
                    registered.set(false);
                }
            } else {
                if crate::windows::context_menu::register_context_menu().is_ok() {
                    registered.set(true);
                }
            }
        }
    };

    let on_paste_btn_click = {
        let tx = tx.clone();
        move |_| {
            if let Some(text) = read_clipboard() {
                if util::is_valid_youtube_url(&text) {
                    url.set(text.clone());
                    trigger_fetch(
                        text,
                        tx.clone(),
                        &mut status,
                        &mut metadata,
                        &mut thumbnail_base64,
                        &mut thumbnail_bytes,
                        &mut thumb_saved_to,
                        &mut show_playlist,
                    );
                } else {
                    status.set(AppStatus::Error(
                        "Clipboard does not contain a valid YouTube link.".to_string(),
                    ));
                }
            }
        }
    };

    let on_download_click = {
        let tx = tx.clone();
        let cancel_flag = cancel_flag.clone();
        move |_| {
            start_download_task(
                url.read().clone(),
                options.read().clone(),
                tx.clone(),
                cancel_flag.clone(),
                &mut status,
                &mut download,
            );
        }
    };

    let on_cancel_click = {
        let cancel_flag = cancel_flag.clone();
        move |_| {
            cancel_flag.store(true, Ordering::Relaxed);
            download.write().status = "Cancelling…".to_string();
        }
    };

    let on_dismiss_click = move |_| {
        status.set(if metadata.read().is_some() {
            AppStatus::Ready
        } else {
            AppStatus::Idle
        });
    };

    let on_reset_click = move |_| {
        status.set(AppStatus::Idle);
        url.set(String::new());
        metadata.set(None);
        thumbnail_base64.set(None);
        thumbnail_bytes.set(None);
        thumb_saved_to.set(None);
    };

    let current_link = {
        let url_val = url.read().clone();
        let meta = metadata.read().clone();
        move || {
            if let Some(m) = &meta {
                if let Some(id) = &m.id {
                    return util::watch_url(id);
                }
            }
            if let Some(id) = util::extract_youtube_id(&url_val) {
                return util::watch_url(&id);
            }
            url_val.clone()
        }
    };

    let on_title_click = {
        let current_link = current_link.clone();
        move |_| {
            let _ = open::that(&current_link());
        }
    };

    let on_thumb_click = move |_| {
        let saved_path = thumb_saved_to.read().clone();
        if let Some(saved) = saved_path {
            let _ = open::that(saved);
        } else {
            save_thumbnail(
                &thumbnail_bytes.read(),
                &metadata.read(),
                &options.read(),
                thumb_saved_to,
            );
        }
    };

    // Modal action handlers
    let on_ytdlp_check = {
        let tx = tx.clone();
        move |_| {
            start_ytdlp_update(tx.clone(), ytdlp_update);
        }
    };

    let on_app_check = {
        let tx = tx.clone();
        move |_| {
            start_app_update_check(tx.clone(), app_update);
        }
    };

    let on_app_install = {
        let tx = tx.clone();
        move |version: String| {
            start_app_install(tx.clone(), app_update, version);
        }
    };

    // Mode changer helper is defined outside App component

    rsx! {
        // Embed the CSS stylesheet
        style { {include_str!("style.css")} }

        div {
            class: "app-container",
            tabindex: 0,
            onfocusin: move |_| focused.set(true),
            onfocusout: move |_| focused.set(false),
            onkeydown: move |evt| {
                if evt.key() == Key::Escape {
                    if *show_settings.read() {
                        show_settings.set(false);
                    } else {
                        dioxus::desktop::use_window().close();
                    }
                }
            },

            // Header bar
            header {
                class: "header",
                div {
                    class: "logo-container",
                    span { class: "logo-icon", "▶" }
                    span { class: "logo-text", "Rubix" }
                    span { class: "logo-version", "{env!(\"CARGO_PKG_VERSION\")}" }
                }
                button {
                    class: if *show_settings.read() { "settings-trigger active" } else { "settings-trigger" },
                    title: "Settings (Esc to close)",
                    onclick: move |_| {
                        let next_val = !*show_settings.read();
                        show_settings.set(next_val);
                    },
                    "⛭"
                }
            }

            // Main UI Panel
            main {
                class: "main-content",

                // URL Bar
                div {
                    class: "input-bar",
                    input {
                        class: "url-input",
                        r#type: "text",
                        value: "{url}",
                        placeholder: "Paste a YouTube link…",
                        disabled: is_downloading,
                        oninput: move |evt| url.set(evt.value()),
                        onkeydown: {
                            let tx = tx.clone();
                            move |evt: KeyboardEvent| {
                                if evt.key() == Key::Enter && !url.read().is_empty() && !is_fetching && !is_downloading {
                                    trigger_fetch(
                                        url.read().clone(),
                                        tx.clone(),
                                        &mut status,
                                        &mut metadata,
                                        &mut thumbnail_base64,
                                        &mut thumbnail_bytes,
                                        &mut thumb_saved_to,
                                        &mut show_playlist,
                                    );
                                }
                            }
                        }
                    }
                    button {
                        class: "btn",
                        disabled: is_downloading,
                        title: "Paste a YouTube link from the clipboard",
                        onclick: on_paste_btn_click,
                        "Paste"
                    }
                }

                // Inner pages based on state
                {
                    match &*status.read() {
                    AppStatus::Idle => rsx! {
                        div {
                            class: "idle-state",
                            div { class: "idle-title", "Ready to download" }
                            div { class: "idle-subtitle", "Paste a YouTube video or playlist link above" }
                            div {
                                class: "shortcut-hints",
                                div {
                                    class: "shortcut-row",
                                    span { class: "kbd", "Ctrl+V" }
                                    span { class: "shortcut-desc", "Paste & fetch" }
                                }
                                div {
                                    class: "shortcut-row",
                                    span { class: "kbd", "Paste" }
                                    span { class: "shortcut-desc", "Paste & fetch" }
                                }
                                div {
                                    class: "shortcut-row",
                                    span { class: "kbd", "Enter" }
                                    span { class: "shortcut-desc", "Fetch after typing" }
                                }
                            }
                        }
                    },
                    AppStatus::Fetching => rsx! {
                        div {
                            class: "spinner-container",
                            div { class: "spinner" }
                            div { class: "fetching-title", "Fetching metadata…" }
                            div { class: "fetching-url", "{util::clamp_title(&url.read(), 48)}" }
                        }
                    },
                    AppStatus::Ready => {
                        let meta_ref = metadata.read();
                        let meta = meta_ref.as_ref().unwrap();
                        let is_playlist = meta.entries.as_ref().map_or(false, |e| !e.is_empty());
                        let count = meta.entries.as_ref().map(|e| e.len()).unwrap_or(0);
                        
                        let uploader_name = meta.uploader.clone();
                        let duration_str = meta.duration.map(|dur| util::format_duration(dur));
                        let is_show_playlist = *show_playlist.read();
                        let playlist_toggle_text = if is_show_playlist { "▾  Hide videos" } else { "▸  Show videos" };
                        
                        let playlist_rows = if is_show_playlist && meta.entries.is_some() {
                            meta.entries.as_ref().unwrap().iter().enumerate().map(|(idx, entry)| {
                                let entry_link = entry.url.clone().unwrap_or_else(|| util::watch_url(&entry.id));
                                let title = util::clamp_title(&entry.title, 44);
                                let duration_str = entry.duration.map(|d| util::format_duration(d));
                                (idx + 1, title, entry_link, duration_str)
                            }).collect::<Vec<_>>()
                        } else {
                            Vec::new()
                        };
                        
                        let thumb_src = thumbnail_base64.read().clone();
                        let thumb_saved = thumb_saved_to.read().is_some();
                        let thumb_badge_text = if thumb_saved { "✓  Saved — click to open" } else { "⬇  Click to save preview" };
                        
                        let current_link_val = {
                            if let Some(id) = &meta.id {
                                util::watch_url(id)
                            } else {
                                url.read().clone()
                            }
                        };
                        
                        let opts_read = options.read();
                        let mode = opts_read.mode.clone();
                        let is_video_and_audio = mode == DownloadMode::VideoAndAudio;
                        let is_audio_only = mode == DownloadMode::AudioOnly;
                        let is_video_only = mode == DownloadMode::VideoOnly;
                        let is_not_audio_only = mode != DownloadMode::AudioOnly;
                        let is_not_video_only = mode != DownloadMode::VideoOnly;
                        
                        let video_quality = opts_read.video_quality.clone();
                        let audio_quality = opts_read.audio_quality.clone();
                        let format_val = opts_read.format.clone();
                        let is_download_subtitles = opts_read.download_subtitles;
                        let output_dir_str = opts_read.output_dir.clone();
                        drop(opts_read); // Drop the guard before we render or call setters

                        rsx! {
                            div {
                                class: "ready-container",
                                // Metadata Card
                                div {
                                    class: "card metadata-hero",
                                    div {
                                        class: "thumbnail-container",
                                        title: "Click to save the preview image",
                                        onclick: on_thumb_click,
                                        
                                        if let Some(src) = thumb_src {
                                            {rsx! {
                                                img {
                                                    class: "thumbnail-img",
                                                    src: "{src}"
                                                }
                                                div {
                                                    class: "thumbnail-overlay",
                                                    "{thumb_badge_text}"
                                                }
                                                if thumb_saved {
                                                    div { class: "thumbnail-badge", "Saved ✓" }
                                                }
                                            }}
                                        } else {
                                            div { class: "spinner" }
                                        }
                                    }
                                    div {
                                        class: "meta-info-container",
                                        div {
                                            class: "meta-title-row",
                                            if is_playlist {
                                                span { class: "tag tag-playlist", "PLAYLIST" }
                                            } else {
                                                span { class: "tag tag-video", "VIDEO" }
                                            }
                                            span {
                                                class: "meta-title",
                                                onclick: on_title_click,
                                                title: "{current_link_val}",
                                                "{meta.title}"
                                            }
                                        }
                                        div {
                                            class: "chips-row",
                                            if let Some(uploader) = uploader_name {
                                                span { class: "chip", "{uploader}" }
                                            }
                                            if is_playlist {
                                                span { class: "chip", "{count} videos" }
                                            }
                                            if let Some(dur_str) = duration_str {
                                                span { class: "chip", "{dur_str}" }
                                            }
                                        }
                                        if is_playlist {
                                            div {
                                                class: "playlist-section",
                                                button {
                                                    class: "playlist-toggle",
                                                    onclick: move |_| {
                                                        let next_val = !*show_playlist.read();
                                                        show_playlist.set(next_val);
                                                    },
                                                    "{playlist_toggle_text}"
                                                }
                                                if is_show_playlist && !playlist_rows.is_empty() {
                                                    div {
                                                        class: "playlist-entries",
                                                        {
                                                            playlist_rows.iter().map(|row| {
                                                                let idx = row.0;
                                                                let title = row.1.clone();
                                                                let link = row.2.clone();
                                                                let duration = row.3.clone();
                                                                rsx! {
                                                                    div {
                                                                        key: "{idx}",
                                                                        class: "playlist-row",
                                                                        onclick: move |_| {
                                                                             let _ = open::that(&link);
                                                                         },
                                                                        span { class: "playlist-idx", "{idx:>2}" }
                                                                        span { class: "playlist-title", "{title}" }
                                                                        if let Some(dur_str) = duration {
                                                                            span { class: "playlist-duration", "{dur_str}" }
                                                                        }
                                                                    }
                                                                }
                                                            })
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }

                                // Download Options Card
                                div {
                                    class: "card",
                                    div {
                                        class: "options-section",
                                        div { class: "section-title", "Mode" }
                                        div {
                                            class: "radio-group",
                                            label {
                                                class: "radio-label",
                                                input {
                                                    class: "radio-input",
                                                    r#type: "radio",
                                                    name: "mode",
                                                    checked: is_video_and_audio,
                                                    onchange: move |_| change_download_mode(options, DownloadMode::VideoAndAudio)
                                                }
                                                "Video + Audio"
                                            }
                                            label {
                                                class: "radio-label",
                                                input {
                                                    class: "radio-input",
                                                    r#type: "radio",
                                                    name: "mode",
                                                    checked: is_audio_only,
                                                    onchange: move |_| change_download_mode(options, DownloadMode::AudioOnly)
                                                }
                                                "Audio only"
                                            }
                                            label {
                                                class: "radio-label",
                                                input {
                                                    class: "radio-input",
                                                    r#type: "radio",
                                                    name: "mode",
                                                    checked: is_video_only,
                                                    onchange: move |_| change_download_mode(options, DownloadMode::VideoOnly)
                                                }
                                                "Video only"
                                            }
                                        }
                                    }
                                    div {
                                        class: "options-section",
                                        div { class: "section-title", "Quality & Format" }
                                        div {
                                            class: "combobox-row",
                                            if is_not_audio_only {
                                                select {
                                                    class: "select-dropdown",
                                                    value: "{video_quality}",
                                                    onchange: move |evt| options.write().video_quality = evt.value(),
                                                    option { value: "best", "📺 Best" }
                                                    option { value: "2160", "📺 2160p" }
                                                    option { value: "1440", "📺 1440p" }
                                                    option { value: "1080", "📺 1080p" }
                                                    option { value: "720", "📺 720p" }
                                                }
                                            }
                                            if is_not_video_only {
                                                select {
                                                    class: "select-dropdown",
                                                    value: "{audio_quality}",
                                                    onchange: move |evt| options.write().audio_quality = evt.value(),
                                                    option { value: "best", "🎵 Best" }
                                                    option { value: "320K", "🎵 320 kbps" }
                                                    option { value: "192K", "🎵 192 kbps" }
                                                    option { value: "128K", "🎵 128 kbps" }
                                                }
                                            }
                                            select {
                                                class: "select-dropdown",
                                                value: "{format_val}",
                                                onchange: move |evt| options.write().format = evt.value(),
                                                if is_audio_only {
                                                    {rsx! {
                                                        option { value: "mp3", "📦 mp3" }
                                                        option { value: "m4a", "📦 m4a" }
                                                        option { value: "wav", "📦 wav" }
                                                    }}
                                                } else {
                                                    {rsx! {
                                                        option { value: "mp4", "📦 mp4" }
                                                        option { value: "mkv", "📦 mkv" }
                                                        option { value: "webm", "📦 webm" }
                                                    }}
                                                }
                                            }
                                            
                                            // Subtitles toggle
                                            span { style: "flex-grow: 1;" }
                                            div {
                                                class: "toggle-container",
                                                title: "Download subtitles: fetch and embed all available subtitle tracks",
                                                onclick: move |_| {
                                                    let val = options.read().download_subtitles;
                                                    options.write().download_subtitles = !val;
                                                },
                                                span { class: "toggle-label", "Sub" }
                                                div {
                                                    class: if is_download_subtitles { "toggle-switch active" } else { "toggle-switch" },
                                                    div { class: "toggle-knob" }
                                                }
                                            }
                                        }
                                    }
                                    div {
                                        class: "options-section",
                                        div { class: "section-title", "Save to" }
                                        div {
                                            class: "input-bar",
                                            input {
                                                class: "url-input",
                                                r#type: "text",
                                                value: "{output_dir_str}",
                                                oninput: move |evt| options.write().output_dir = evt.value()
                                            }
                                            button {
                                                class: "btn",
                                                onclick: move |_| {
                                                    if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                                        options.write().output_dir = folder.to_string_lossy().to_string();
                                                    }
                                                },
                                                "Browse…"
                                            }
                                        }
                                    }
                                }
                                
                                // Download Trigger Button
                                button {
                                    class: "btn btn-primary btn-large",
                                    onclick: on_download_click,
                                    "⬇  Download"
                                }
                            }
                        }
                    },
                    AppStatus::Downloading => {
                        let d = download.read().clone();
                        let is_preparing = d.percent <= 0.0;
                        rsx! {
                            div {
                                class: "card downloading-state",
                                div {
                                    class: "progress-header",
                                    div { class: "spinner" }
                                    div { class: "progress-title", "{util::capitalize(&d.status)}" }
                                }
                                div {
                                    class: "progress-bar-container",
                                    div {
                                        class: if is_preparing { "progress-bar-fill animated" } else { "progress-bar-fill" },
                                        style: "width: {d.percent}%"
                                    }
                                    div {
                                        class: "progress-text",
                                        if is_preparing { "Preparing…" } else { "{d.percent:.1}%" }
                                    }
                                }
                                if !is_preparing && (!d.speed.is_empty() || !d.eta.is_empty() || !d.size.is_empty()) {
                                    div {
                                        class: "stats-grid",
                                        if !d.speed.is_empty() {
                                            div {
                                                class: "stat-item",
                                                span { class: "stat-label", "Speed" }
                                                span { class: "stat-value", "{d.speed}" }
                                            }
                                        }
                                        if !d.eta.is_empty() {
                                            div {
                                                class: "stat-item",
                                                span { class: "stat-label", "ETA" }
                                                span { class: "stat-value", "{d.eta}" }
                                            }
                                        }
                                        if !d.size.is_empty() {
                                            div {
                                                class: "stat-item",
                                                span { class: "stat-label", "Size" }
                                                span { class: "stat-value", "{d.size}" }
                                            }
                                        }
                                    }
                                }
                            }
                            button {
                                class: "btn btn-danger btn-large",
                                onclick: on_cancel_click,
                                "Cancel"
                            }
                        }
                    },
                    AppStatus::Done => rsx! {
                        div {
                            class: "done-state",
                            div { class: "done-icon", "✔" }
                            div { class: "done-title", "Download complete!" }
                            button {
                                class: "btn btn-primary btn-large",
                                style: "width: 220px",
                                onclick: move |_| { let _ = open::that(&options.read().output_dir); },
                                "📂  Open Folder"
                            }
                            button {
                                class: "btn",
                                style: "width: 160px; margin-top: 8px;",
                                onclick: on_reset_click,
                                "Download another"
                            }
                        }
                    },
                    AppStatus::Error(err_msg) => rsx! {
                        div {
                            class: "error-state",
                            div { class: "error-icon", "⚠" }
                            div { class: "error-title", "Something went wrong" }
                            div { class: "error-msg", "{err_msg}" }
                            button {
                                class: "btn btn-large",
                                style: "width: 160px; margin-top: 8px;",
                                onclick: on_dismiss_click,
                                "Dismiss"
                            }
                        }
                    }
                }
                }
            }

            // Settings Modal Modal
            div {
                class: if *show_settings.read() { "modal-backdrop open" } else { "modal-backdrop" },
                onclick: move |_| show_settings.set(false),
                div {
                    class: "modal-window",
                    onclick: move |evt| evt.stop_propagation(), // prevent closing click
                    
                    // Modal Header
                    div {
                        class: "modal-header",
                        span { "⚙  Settings" }
                        button {
                            class: "modal-close",
                            onclick: move |_| show_settings.set(false),
                            "×"
                        }
                    }
                    
                    // Modal Body
                    div {
                        class: "modal-body",
                        
                        // Appearance
                        div { class: "section-title", "🎨  Appearance" }
                        div {
                            class: "settings-row",
                            span { class: "settings-label", "Theme" }
                            div {
                                class: "theme-buttons",
                                button {
                                    class: if !*dark_mode.read() { "theme-btn active" } else { "theme-btn" },
                                    onclick: move |_| dark_mode.set(false),
                                    "☀  Light"
                                }
                                button {
                                    class: if *dark_mode.read() { "theme-btn active" } else { "theme-btn" },
                                    onclick: move |_| dark_mode.set(true),
                                    "🌙  Dark"
                                }
                            }
                        }
                        
                        div { class: "settings-divider" }

                        // Downloads Settings
                        div { class: "section-title", "⬇  Downloads" }
                        div {
                            class: "settings-row",
                            div {
                                class: "settings-info",
                                span { class: "settings-label", "Embed metadata" }
                                span { class: "settings-desc", "Write title, artist, and other tags into the file" }
                            }
                            div {
                                class: "toggle-container",
                                onclick: move |_| {
                                    let val = options.read().embed_metadata;
                                    options.write().embed_metadata = !val;
                                },
                                div {
                                    class: if options.read().embed_metadata { "toggle-switch active" } else { "toggle-switch" },
                                    div { class: "toggle-knob" }
                                }
                            }
                        }
                        div {
                            class: "settings-row",
                            div {
                                class: "settings-info",
                                span { class: "settings-label", "Embed thumbnail" }
                                span { class: "settings-desc", "Use the video thumbnail as cover art" }
                            }
                            div {
                                class: "toggle-container",
                                onclick: move |_| {
                                    let val = options.read().embed_thumbnail;
                                    options.write().embed_thumbnail = !val;
                                },
                                div {
                                    class: if options.read().embed_thumbnail { "toggle-switch active" } else { "toggle-switch" },
                                    div { class: "toggle-knob" }
                                }
                            }
                        }
                        
                        div { class: "settings-divider" }

                        // System
                        div { class: "section-title", "🖥  System" }
                        if cfg!(windows) {
                            div {
                                class: "settings-row",
                                div {
                                    class: "settings-info",
                                    span { class: "settings-label", "Windows context menu" }
                                    span { class: "settings-desc", "Add \"Download with Rubix\" to the right-click menu" }
                                }
                                div {
                                    class: "toggle-container",
                                    onclick: on_toggle_context_menu,
                                    div {
                                        class: if *registered.read() { "toggle-switch active" } else { "toggle-switch" },
                                        div { class: "toggle-knob" }
                                    }
                                }
                            }
                        }
                        
                        // yt-dlp updater
                        div {
                            class: "settings-row",
                            span { class: "settings-label", "yt-dlp" }
                            div {
                                class: "system-status",
                                {
                                    match &*ytdlp_update.read() {
                                        UpdateState::UpToDate => rsx! {
                                            span { class: "status-badge status-success", "Done ✓" }
                                        },
                                        UpdateState::Error(e) => rsx! {
                                            span { class: "status-badge status-danger", title: "{e}", "Failed" }
                                        },
                                        UpdateState::Working => rsx! {
                                            div { class: "spinner", style: "width: 14px; height: 14px;" }
                                        },
                                        _ => rsx! {}
                                    }
                                }
                                button {
                                    class: "btn",
                                    disabled: *ytdlp_update.read() == UpdateState::Working,
                                    onclick: on_ytdlp_check,
                                    "Check for updates"
                                }
                            }
                        }

                        div { class: "settings-divider" }

                        // App update
                        div { class: "section-title", "🚀  App update" }
                        div {
                            class: "settings-row",
                            span { class: "settings-label", "Rubix v{env!(\"CARGO_PKG_VERSION\")}" }
                            div {
                                class: "system-status",
                                {
                                    match &*app_update.read() {
                                        UpdateState::Checking | UpdateState::Working => rsx! {
                                            div { class: "spinner", style: "width: 14px; height: 14px;" }
                                        },
                                        UpdateState::Available(version) => {
                                            let ver = version.clone();
                                            rsx! {
                                                button {
                                                    class: "btn btn-primary",
                                                    onclick: move |_| on_app_install(ver.clone()),
                                                    "Install v{version}"
                                                }
                                            }
                                        },
                                        _ => rsx! {
                                            button {
                                                class: "btn",
                                                onclick: on_app_check,
                                                "Check for updates"
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        {
                            match &*app_update.read() {
                                UpdateState::UpToDate => rsx! {
                                    div { class: "settings-desc", "You're on the latest version." }
                                },
                                UpdateState::Error(e) => rsx! {
                                    div { class: "status-badge status-danger", "{e}" }
                                },
                                _ => rsx! {}
                            }
                        }

                        div { class: "settings-divider" }

                        // About
                        div { class: "section-title", "ℹ  About" }
                        div {
                            class: "settings-row",
                            span { class: "settings-label", "Author" }
                            a {
                                href: "https://github.com/adxptived",
                                target: "_blank",
                                style: "color: var(--accent); font-size: 13px; text-decoration: none;",
                                "adxptived"
                            }
                        }
                    }
                }
            }
        }
    }
}
