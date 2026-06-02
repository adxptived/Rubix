use crate::app_state::{AppMessage, AppStatus, DownloadState, UpdateState};
use crate::clipboard::{read_clipboard, write_clipboard};
use crate::core::download::{start_download_with_title, JobCancellation};
use crate::core::metadata::{fetch_metadata, VideoMetadata};
use crate::queue::{load_history, save_history, BinaryHealth, DownloadJob, JobStatus};
use crate::ui::options::{DownloadMode, DownloadOptions};
use crate::util;
use base64::Engine;
use dioxus::prelude::*;
use std::time::Duration;
use tokio::sync::mpsc;

fn spawn_thumbnail_fetch_candidates(tx: mpsc::Sender<AppMessage>, job_id: u64, urls: Vec<String>) {
    tokio::spawn(async move {
        match crate::core::metadata::fetch_thumbnail_first(urls).await {
            Ok(bytes) => {
                let _ = tx.send(AppMessage::ThumbnailFetched(job_id, bytes)).await;
            }
            Err(e) => {
                let _ = tx
                    .send(AppMessage::ThumbnailError(job_id, e.to_string()))
                    .await;
            }
        }
    });
}

async fn fetch_playlist_thumbnail(tx: mpsc::Sender<AppMessage>, job_id: u64, meta: &VideoMetadata) {
    let mut urls = Vec::new();
    if let Some(direct) = meta.thumbnail.clone() {
        urls.push(direct);
    }
    if let Some(first_id) = meta
        .entries
        .as_ref()
        .and_then(|e| e.first())
        .map(|e| e.id.clone())
    {
        let fake_url = format!("https://www.youtube.com/watch?v={first_id}");
        for c in thumbnail_candidates(&fake_url, None) {
            if !urls.contains(&c) {
                urls.push(c);
            }
        }
    }
    if !urls.is_empty() {
        spawn_thumbnail_fetch_candidates(tx, job_id, urls);
    }
}

fn thumbnail_candidates(url: &str, meta: Option<&VideoMetadata>) -> Vec<String> {
    let mut urls: Vec<String> = Vec::with_capacity(5);
    let push = |u: String, urls: &mut Vec<String>| {
        if !urls.contains(&u) {
            urls.push(u);
        }
    };
    if let Some(meta_url) = meta.and_then(|m| m.thumbnail.as_ref()) {
        push(meta_url.clone(), &mut urls);
    }
    if let Some(video_id) = util::extract_youtube_id(url) {
        for suffix in [
            "maxresdefault.jpg",
            "sddefault.jpg",
            "hqdefault.jpg",
            "mqdefault.jpg",
        ] {
            push(format!("https://i.ytimg.com/vi/{video_id}/{suffix}"), &mut urls);
        }
    }
    urls
}

#[allow(clippy::too_many_arguments)]
fn trigger_fetch(
    job_id: u64,
    url_val: String,
    tx: mpsc::Sender<AppMessage>,
    status: &mut Signal<AppStatus>,
    metadata: &mut Signal<Option<VideoMetadata>>,
    thumbnail_base64: &mut Signal<Option<String>>,
    thumbnail_bytes: &mut Signal<Option<Vec<u8>>>,
    thumb_saved_to: &mut Signal<Option<String>>,
    show_playlist: &mut Signal<bool>,
) {
    if util::parse_video_url(&url_val).is_none() {
        status.set(AppStatus::Error(
            "Please enter a valid YouTube video link.".to_string(),
        ));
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
    let candidates = thumbnail_candidates(&url, None);
    if !candidates.is_empty() {
        spawn_thumbnail_fetch_candidates(tx_clone.clone(), job_id, candidates);
    }

    tokio::spawn(async move {
        match fetch_metadata(&url).await {
            Ok(meta) => {
                let _ = tx_clone
                    .send(AppMessage::MetadataFetched(job_id, meta))
                    .await;
            }
            Err(e) => {
                let _ = tx_clone
                    .send(AppMessage::FetchError(job_id, e.to_string()))
                    .await;
            }
        }
    });
}

fn save_thumbnail(
    thumbnail_bytes: &Option<Vec<u8>>,
    metadata: &Option<VideoMetadata>,
    options: &DownloadOptions,
    mut thumb_saved_to: Signal<Option<String>>,
    mut thumb_save_error: Signal<Option<String>>,
) {
    let Some(bytes) = thumbnail_bytes else { return };
    let title = metadata
        .as_ref()
        .map(|m| m.title.clone())
        .unwrap_or_else(|| "thumbnail".to_string());
    let path = util::thumbnail_save_path(&options.output_dir, &title, |p| {
        std::path::Path::new(p).exists()
    });
    match std::fs::write(&path, bytes) {
        Ok(()) => {
            thumb_save_error.set(None);
            thumb_saved_to.set(Some(path));
        }
        Err(err) => {
            tracing::error!(?err, path = %path, "save_thumbnail failed");
            thumb_save_error.set(Some(format!("Failed to save thumbnail: {err}")));
        }
    }
}

fn start_download_task(
    job_id: u64,
    url_val: String,
    options_val: DownloadOptions,
    tx: mpsc::Sender<AppMessage>,
    cancel: JobCancellation,
    status: &mut Signal<AppStatus>,
    download: &mut Signal<DownloadState>,
    video_title: Option<String>,
) {
    status.set(AppStatus::Downloading);
    download.set(DownloadState {
        percent: 0.0,
        status: "Starting...".to_string(),
        ..Default::default()
    });
    cancel.reset();

    let tx_clone = tx.clone();
    let cancel_for_dl = cancel.clone();

    tokio::spawn(async move {
        let (progress_tx, mut progress_rx) = mpsc::channel(32);

        let tx_inner = tx_clone.clone();
        tokio::spawn(async move {
            while let Some(prog) = progress_rx.recv().await {
                let _ = tx_inner
                    .send(AppMessage::DownloadProgress(job_id, prog))
                    .await;
            }
        });

        match start_download_with_title(url_val, options_val, progress_tx, &cancel_for_dl, video_title).await {
            Ok(_) => {
                let _ = tx_clone.send(AppMessage::DownloadComplete(job_id)).await;
            }
            Err(e) => {
                let _ = tx_clone
                    .send(AppMessage::DownloadError(job_id, e.to_string()))
                    .await;
            }
        }
    });
}

fn begin_job_download(
    job_id: u64,
    mut jobs: Signal<Vec<DownloadJob>>,
    tx: mpsc::Sender<AppMessage>,
    mut status: Signal<AppStatus>,
    mut download: Signal<DownloadState>,
) {
    let Some((job_url, job_options, job_cancel, job_title)) =
        jobs.read().iter().find(|job| job.id == job_id).map(|job| {
            (
                job.url.clone(),
                job.options_for_download(),
                job.cancel.clone(),
                job.metadata.as_ref().map(|m| m.title.clone()),
            )
        })
    else {
        return;
    };
    if let Some(job) = jobs.write().iter_mut().find(|job| job.id == job_id) {
        job.status = JobStatus::Downloading;
        job.error = None;
    }
    start_download_task(
        job_id,
        job_url,
        job_options,
        tx,
        job_cancel,
        &mut status,
        &mut download,
        job_title,
    );
}

/// Start next queued downloads if we have available slots.
///
/// The count of in-flight downloads and the transition of the next
/// job to `Downloading` happen within a single write lock so concurrent
/// callers cannot both see a free slot and overshoot the limit.
fn start_next_if_available(
    mut jobs: Signal<Vec<DownloadJob>>,
    tx: mpsc::Sender<AppMessage>,
    mut status: Signal<AppStatus>,
    mut download: Signal<DownloadState>,
) {
    let cfg = crate::config::AppConfig::load();
    let max_concurrent = cfg.max_concurrent_downloads;
    let auto = cfg.auto_continue;

    loop {
        // Atomically: check capacity, find next job, flip it to Downloading.
        let next = {
            let mut w = jobs.write();
            let currently_downloading = w
                .iter()
                .filter(|job| job.status == crate::queue::JobStatus::Downloading)
                .count();
            if currently_downloading >= max_concurrent {
                break;
            }
            let next_id = crate::queue::next_queued_job(&w, auto);
            if let Some(id) = next_id {
                if let Some(job) = w.iter_mut().find(|j| j.id == id) {
                    job.status = JobStatus::Downloading;
                    job.error = None;
                    Some((
                        id,
                        job.url.clone(),
                        job.options_for_download(),
                        job.cancel.clone(),
                        job.metadata.as_ref().map(|m| m.title.clone()),
                    ))
                } else {
                    None
                }
            } else {
                None
            }
        };

        let Some((job_id, job_url, job_options, job_cancel, job_title)) = next else {
            break;
        };
        start_download_task(
            job_id,
            job_url,
            job_options,
            tx.clone(),
            job_cancel,
            &mut status,
            &mut download,
            job_title,
        );
    }
}

fn refresh_binary_health(tx: mpsc::Sender<AppMessage>) {
    tokio::spawn(async move {
        let health = BinaryHealth::check();
        let _ = tx.send(AppMessage::BinaryHealthChecked(health)).await;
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

fn start_app_install(
    tx: mpsc::Sender<AppMessage>,
    mut app_update: Signal<UpdateState>,
    version: String,
) {
    app_update.set(UpdateState::Working);
    let tx_clone = tx.clone();
    tokio::spawn(async move {
        if let Err(e) = crate::core::update::run_self_update(&version).await {
            let _ = tx_clone
                .send(AppMessage::AppUpdateChecked(Err(e.to_string())))
                .await;
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn queue_and_fetch_url(
    url_val: String,
    tx: mpsc::Sender<AppMessage>,
    mut status: Signal<AppStatus>,
    mut metadata: Signal<Option<VideoMetadata>>,
    mut thumbnail_base64: Signal<Option<String>>,
    mut thumbnail_bytes: Signal<Option<Vec<u8>>>,
    mut thumb_saved_to: Signal<Option<String>>,
    mut show_playlist: Signal<bool>,
    mut jobs: Signal<Vec<DownloadJob>>,
    mut active_job_id: Signal<Option<u64>>,
    mut next_job_id: Signal<u64>,
    mut show_more_actions: Signal<bool>,
    options: Signal<DownloadOptions>,
) {
    // Use parse_batch_input for proper URL validation, deduplication,
    // and comment (#) handling. Falls back to treating the whole string
    // as a single URL if no valid URLs are found.
    let urls = util::parse_batch_input(&url_val, Some(50));
    let urls = if urls.is_empty() {
        if util::parse_video_url(&url_val).is_some() {
            vec![url_val.trim().to_string()]
        } else {
            vec![url_val]
        }
    } else {
        // Check if input was truncated (more URLs than limit)
        let total_valid = url_val
            .lines()
            .filter(|line| {
                let t = line.trim();
                !t.is_empty() && !t.starts_with('#') && util::extract_youtube_id(t).is_some()
            })
            .count();
        if total_valid > urls.len() {
            tracing::warn!(
                total = total_valid,
                loaded = urls.len(),
                "batch input truncated: only first {} of {} URLs loaded",
                urls.len(),
                total_valid
            );
        }
        urls
    };

    let max_retries = crate::config::AppConfig::load().max_retries;
    for candidate in urls {
        let id = *next_job_id.read();
        next_job_id.set(id + 1);
        let mut job = DownloadJob::new(id, candidate.clone(), options.read().clone());
        job.max_retries = max_retries;
        job.status = JobStatus::Fetching;
        jobs.write().push(job);
        active_job_id.set(Some(id));
        show_more_actions.set(false);

        trigger_fetch(
            id,
            candidate,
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

#[allow(clippy::too_many_arguments)]
fn retry_metadata_for_active(
    tx: mpsc::Sender<AppMessage>,
    mut status: Signal<AppStatus>,
    mut metadata: Signal<Option<VideoMetadata>>,
    mut thumbnail_base64: Signal<Option<String>>,
    mut thumbnail_bytes: Signal<Option<Vec<u8>>>,
    mut thumb_saved_to: Signal<Option<String>>,
    mut show_playlist: Signal<bool>,
    mut jobs: Signal<Vec<DownloadJob>>,
    active_job_id: Signal<Option<u64>>,
) {
    let Some(id) = *active_job_id.read() else {
        return;
    };
    let Some(url_val) = jobs
        .read()
        .iter()
        .find(|job| job.id == id)
        .map(|job| job.url.clone())
    else {
        return;
    };
    if let Some(job) = jobs.write().iter_mut().find(|job| job.id == id) {
        job.status = JobStatus::Fetching;
        job.error = None;
    }
    trigger_fetch(
        id,
        url_val,
        tx,
        &mut status,
        &mut metadata,
        &mut thumbnail_base64,
        &mut thumbnail_bytes,
        &mut thumb_saved_to,
        &mut show_playlist,
    );
}

fn retry_thumbnail_for_active(
    tx: mpsc::Sender<AppMessage>,
    jobs: Signal<Vec<DownloadJob>>,
    active_job_id: Signal<Option<u64>>,
) {
    let Some(id) = *active_job_id.read() else {
        return;
    };
    let Some(job) = jobs.read().iter().find(|job| job.id == id).cloned() else {
        return;
    };
    let candidates = thumbnail_candidates(&job.url, job.metadata.as_ref());
    if !candidates.is_empty() {
        spawn_thumbnail_fetch_candidates(tx, id, candidates);
    }
}

fn change_download_mode(mut options: Signal<DownloadOptions>, mode: DownloadMode) {
    let mut opts = options.write();
    opts.mode = mode.clone();
    opts.format = crate::ui::options::next_format_for_mode(&opts.format, mode);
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
    let thumb_save_error = use_signal(|| None::<String>);
    let mut show_playlist = use_signal(|| false);
    let mut options = use_signal(DownloadOptions::default);
    let mut show_settings = use_signal(|| false);
    let mut dark_mode = use_signal(|| true);
    let mut app_update = use_signal(|| UpdateState::Idle);
    let mut ytdlp_update = use_signal(|| UpdateState::Idle);
    let mut focused = use_signal(|| true);
    let mut jobs = use_signal(Vec::<DownloadJob>::new);
    let mut active_job_id = use_signal(|| None::<u64>);
    let mut next_job_id = use_signal(|| 1_u64);
    let mut show_more_actions = use_signal(|| false);
    let mut show_queue = use_signal(|| false);
    let mut show_advanced_settings = use_signal(|| false);
    let mut preset_name = use_signal(String::new);
    let mut binary_health = use_signal(BinaryHealth::default);
    let mut registered = use_signal(|| false);
    let mut config = use_signal(crate::config::AppConfig::load);

    // Debounced config save: track last saved output_dir to avoid
    // redundant writes. A use_effect watches this and saves after 500ms.
    let last_saved_output_dir = use_signal(String::new);

    // Channel for background task communication
    let (tx, rx) = use_hook(|| {
        let (tx, rx) = mpsc::channel::<AppMessage>(32);
        (tx, std::rc::Rc::new(std::cell::RefCell::new(Some(rx))))
    });

    // Initialize initial values once
    let mut initialized = use_signal(|| false);
    let tx_for_effect = tx.clone();
    use_effect(move || {
        if !*initialized.peek() {
            initialized.set(true);
            if !initial_output_dir.is_empty() {
                options.write().output_dir = initial_output_dir.clone();
            }
            if !initial_url.is_empty() {
                url.set(initial_url.clone());
                queue_and_fetch_url(
                    initial_url.clone(),
                    tx_for_effect.clone(),
                    status,
                    metadata,
                    thumbnail_base64,
                    thumbnail_bytes,
                    thumb_saved_to,
                    show_playlist,
                    jobs,
                    active_job_id,
                    next_job_id,
                    show_more_actions,
                    options,
                );
            }
            // Load download history
            let history = load_history();
            if !history.is_empty() {
                let loaded_jobs: Vec<DownloadJob> = history.iter().map(|h| h.to_job()).collect();
                let max_id = loaded_jobs.iter().map(|j| j.id).max().unwrap_or(0);
                next_job_id.set(max_id + 1);
                jobs.set(loaded_jobs);
            }

            refresh_binary_health(tx_for_effect.clone());

            // Check context menu registration asynchronously
            #[cfg(windows)]
            {
                let mut reg_signal = registered;
                spawn(async move {
                    let is_reg = tokio::task::spawn_blocking(|| {
                        crate::windows::context_menu::is_registered()
                    })
                    .await
                    .unwrap_or(false);
                    reg_signal.set(is_reg);
                });
            }

            // Auto-update binaries if enabled
            {
                let tx_upd = tx_for_effect.clone();
                let auto_update = config.read().auto_update_binaries;
                spawn(async move {
                    if !auto_update {
                        return;
                    }
                    match crate::core::update::update_yt_dlp().await {
                        Ok(()) => {
                            tracing::info!("yt-dlp updated successfully");
                        }
                        Err(e) => {
                            tracing::warn!(?e, "yt-dlp auto-update failed");
                        }
                    }
                    // Refresh health regardless of result
                    refresh_binary_health(tx_upd.clone());
                });
            }
        }
    });

    // Debounced config save: persist output_dir after 500ms of inactivity.
    // Uses a generation counter so only the latest spawned task actually writes.
    {
        let mut saved_ref = last_saved_output_dir;
        let mut generation = use_signal(|| 0_u64);
        let mut config_for_save = config;
        use_effect(move || {
            let current_dir = options.read().output_dir.clone();
            let saved = saved_ref.read().clone();
            if current_dir != saved && !current_dir.is_empty() {
                let gen = *generation.peek() + 1;
                generation.set(gen);
                spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                    if *generation.read() != gen {
                        return;
                    }
                    let mut cfg = config_for_save.write();
                    if cfg.output_dir != current_dir {
                        cfg.output_dir = current_dir.clone();
                        if cfg.save().is_ok() {
                            saved_ref.write().clone_from(&current_dir);
                        }
                    }
                });
            }
        });
    }

    // Handle root theme updating
    use_effect(move || {
        let js = if *dark_mode.read() {
            "document.documentElement.className = 'dark';"
        } else {
            "document.documentElement.className = 'light';"
        };
        dioxus::document::eval(js);
    });

    // Disable right-click context menu
    use_effect(move || {
        dioxus::document::eval(
            "document.addEventListener('contextmenu', event => event.preventDefault());",
        );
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
                        AppMessage::MetadataFetched(job_id, meta) => {
                            let is_active = *active_job_id.read() == Some(job_id);
                            let is_playlist = meta.entries.as_ref().is_some_and(|e| !e.is_empty());
                            if let Some(job) = jobs.write().iter_mut().find(|job| job.id == job_id)
                            {
                                job.metadata = Some(meta.clone());
                                job.status = JobStatus::Ready;
                                if is_playlist {
                                    job.select_all_playlist_items();
                                }
                            }
                            if is_playlist && thumbnail_base64.read().is_none() {
                                fetch_playlist_thumbnail(tx.clone(), job_id, &meta).await;
                            }
                            if is_active {
                                show_more_actions.set(false);
                                metadata.set(Some(meta));
                                status.set(AppStatus::Ready);
                            }
                            // Auto-start downloads when auto_continue is enabled
                            // and there are available concurrency slots.
                            start_next_if_available(
                                jobs,
                                tx.clone(),
                                status,
                                download,
                            );
                        }
                        AppMessage::FetchError(job_id, err) => {
                            if let Some(job) = jobs.write().iter_mut().find(|job| job.id == job_id)
                            {
                                job.status = JobStatus::Failed;
                                job.error = Some(err.clone());
                                job.push_diagnostic(err.clone());
                            }
                            if *active_job_id.read() == Some(job_id) {
                                status.set(AppStatus::Error(err));
                            }
                        }
                        AppMessage::ThumbnailFetched(job_id, bytes) => {
                            let base64_str =
                                base64::engine::general_purpose::STANDARD.encode(&bytes);
                            let src = format!("data:image/jpeg;base64,{base64_str}");
                            if let Some(job) = jobs.write().iter_mut().find(|job| job.id == job_id)
                            {
                                job.thumbnail_base64 = Some(src.clone());
                                job.thumbnail_bytes = Some(bytes.clone());
                            }
                            if *active_job_id.read() == Some(job_id) {
                                thumbnail_base64.set(Some(src));
                                thumbnail_bytes.set(Some(bytes));
                            }
                        }
                        AppMessage::ThumbnailError(_job_id, _err) => {
                            // Non-fatal, do not show in user-facing diagnostics UI.
                        }
                        AppMessage::DownloadProgress(job_id, prog) => {
                            if let Some(job) = jobs.write().iter_mut().find(|job| job.id == job_id)
                            {
                                if prog.filepath.is_some() {
                                    job.output_path = prog.filepath.clone();
                                }
                                job.set_progress(prog.clone());
                            }
                            if *active_job_id.read() == Some(job_id) {
                                download.set(DownloadState {
                                    percent: prog.percent,
                                    status: prog.status,
                                    speed: prog.speed,
                                    eta: prog.eta,
                                    size: prog.size_str,
                                });
                            }
                        }
                        AppMessage::DownloadComplete(job_id) => {
                            if let Some(job) = jobs.write().iter_mut().find(|job| job.id == job_id)
                            {
                                job.status = JobStatus::Done;

                                // Execute post-download action
                                let action = config.read().post_download_action.clone();
                                if action == "open_file" || action == "open_folder" {
                                    let output_dir = if job.options.output_dir.is_empty() {
                                        ".".to_string()
                                    } else {
                                        job.options.output_dir.clone()
                                    };

                                    if action == "open_file" {
                                        if let Some(ref path) = job.output_path {
                                            if std::path::Path::new(path).exists() {
                                                let _ = open::that(path);
                                            }
                                        }
                                    } else if action == "open_folder" {
                                        if let Some(ref path) = job.output_path {
                                            if let Some(parent) =
                                                std::path::Path::new(path).parent()
                                            {
                                                let _ = open::that(parent);
                                            }
                                        } else {
                                            let _ = open::that(&output_dir);
                                        }
                                    }
                                }
                            }
                            if *active_job_id.read() == Some(job_id) {
                                status.set(AppStatus::Done);
                            }
                            // Save history after successful download
                            save_history(&jobs.read());
                            // Start next jobs if we have available slots
                            start_next_if_available(jobs, tx.clone(), status, download);
                        }
                        AppMessage::DownloadError(job_id, err) => {
                            let is_cancelled = err.contains("cancelled");
                            let is_paused = err.contains("paused");
                            if let Some(job) = jobs.write().iter_mut().find(|job| job.id == job_id)
                            {
                                job.error = Some(err.clone());
                                for line in err
                                    .lines()
                                    .rev()
                                    .take(20)
                                    .collect::<Vec<_>>()
                                    .into_iter()
                                    .rev()
                                {
                                    job.push_diagnostic(line.to_string());
                                }

                                // Auto-retry on failure (not on user cancellation)
                                if !is_cancelled && !is_paused && job.retry_count < job.max_retries
                                {
                                    job.retry_count += 1;
                                    job.push_diagnostic(format!(
                                        "Auto-retry {} of {}...",
                                        job.retry_count, job.max_retries
                                    ));
                                    job.status = JobStatus::Queued;
                                    let tx_retry = tx.clone();
                                    // Spawn a short delay before retrying (gives network time to recover)
                                    spawn(async move {
                                        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                                        let _ = tx_retry.send(AppMessage::RetryJob(job_id)).await;
                                    });
                                } else {
                                    job.status = if is_cancelled {
                                        JobStatus::Cancelled
                                    } else if is_paused {
                                        JobStatus::Paused
                                    } else {
                                        JobStatus::Failed
                                    };
                                }
                            }
                            if *active_job_id.read() == Some(job_id) {
                                status.set(AppStatus::Error(err));
                            }
                            if is_paused && *active_job_id.read() == Some(job_id) {
                                download.set(DownloadState {
                                    status: "Paused".to_string(),
                                    ..Default::default()
                                });
                            }
                            // Save history after error/pause
                            save_history(&jobs.read());
                            // Free concurrency slot: start next queued download
                            // if the failed job is not being auto-retried.
                            if is_cancelled || is_paused || {
                                jobs.read()
                                    .iter()
                                    .find(|j| j.id == job_id)
                                    .map(|j| j.retry_count >= j.max_retries)
                                    .unwrap_or(true)
                            } {
                                start_next_if_available(
                                    jobs,
                                    tx.clone(),
                                    status,
                                    download,
                                );
                            }
                        }
                        AppMessage::RetryJob(job_id) => {
                            let should_retry = {
                                let mut w = jobs.write();
                                if let Some(job) = w.iter_mut().find(|j| j.id == job_id) {
                                    if job.cancel.is_cancelled() {
                                        job.status = JobStatus::Cancelled;
                                        false
                                    } else {
                                        job.reset_for_retry();
                                        true
                                    }
                                } else {
                                    false
                                }
                            };
                            if should_retry {
                                start_next_if_available(jobs, tx.clone(), status, download);
                            }
                        }
                        AppMessage::PauseJob(job_id) => {
                            if let Some(job) = jobs.read().iter().find(|job| job.id == job_id) {
                                job.cancel.pause();
                                // Save history after pause
                                save_history(&jobs.read());
                            }
                        }
                        AppMessage::ResumeJob(job_id) => {
                            let job_data = jobs.write().iter_mut().find(|job| job.id == job_id).map(|job| {
                                job.cancel = JobCancellation::new();
                                job.status = JobStatus::Downloading;
                                job.push_diagnostic("Download resumed by user".to_string());
                                (job.url.clone(), job.options_for_download(), job.cancel.clone())
                            });
                            if let Some((url, opts, cancel)) = job_data {
                                if *active_job_id.read() == Some(job_id) {
                                    status.set(AppStatus::Downloading);
                                    download.set(DownloadState {
                                        status: "Resuming...".to_string(),
                                        ..Default::default()
                                    });
                                }
                                let title = jobs.read().iter().find(|j| j.id == job_id)
                                    .and_then(|j| j.metadata.as_ref().map(|m| m.title.clone()));
                                start_download_task(
                                    job_id, url, opts, tx.clone(), cancel,
                                    &mut status, &mut download, title,
                                );
                            }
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
                            refresh_binary_health(tx.clone());
                        }
                        AppMessage::BinaryHealthChecked(health) => {
                            binary_health.set(health);
                        }
                    }
                }
            }
        }
    });

    // Windows OS Paste Watcher polling
    // Optimized: 100ms when focused (responsive enough), 500ms when blurred
    // to reduce CPU usage during background operation.
    let tx_paste = tx.clone();
    use_future(move || {
        let tx = tx_paste.clone();
        async move {
            let mut watcher = crate::windows::paste_watcher::PasteWatcher::default();
            loop {
                // Adaptive interval: faster when focused, slower when blurred
                let interval_ms = if *focused.read() { 100 } else { 500 };
                tokio::time::sleep(Duration::from_millis(interval_ms)).await;
                let clipboard_text = read_clipboard();
                if *focused.read() && watcher.just_triggered(clipboard_text.as_deref()) {
                    if let Some(text) = clipboard_text {
                        if util::parse_video_url(&text).is_some() {
                            url.set(text.clone());
                            queue_and_fetch_url(
                                text,
                                tx.clone(),
                                status,
                                metadata,
                                thumbnail_base64,
                                thumbnail_bytes,
                                thumb_saved_to,
                                show_playlist,
                                jobs,
                                active_job_id,
                                next_job_id,
                                show_more_actions,
                                options,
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
            } else if crate::windows::context_menu::register_context_menu().is_ok() {
                registered.set(true);
            }
        }
    };

    let on_paste_btn_click = {
        let tx = tx.clone();
        move |_| {
            if let Some(text) = read_clipboard() {
                if util::parse_video_url(&text).is_some() {
                    url.set(text.clone());
                    queue_and_fetch_url(
                        text,
                        tx.clone(),
                        status,
                        metadata,
                        thumbnail_base64,
                        thumbnail_bytes,
                        thumb_saved_to,
                        show_playlist,
                        jobs,
                        active_job_id,
                        next_job_id,
                        show_more_actions,
                        options,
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
        move |_| {
            let Some(job_id) = *active_job_id.read() else {
                return;
            };
            if let Some(job) = jobs.write().iter_mut().find(|job| job.id == job_id) {
                job.options = options.read().clone();
            }
            show_more_actions.set(false);
            begin_job_download(job_id, jobs, tx.clone(), status, download);
        }
    };

    let on_cancel_click = {
        move |_| {
            if let Some(job_id) = *active_job_id.read() {
                if let Some(job) = jobs.write().iter_mut().find(|job| job.id == job_id) {
                    job.cancel.cancel();
                }
            }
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
        active_job_id.set(None);
        show_more_actions.set(false);
    };

    let on_copy_error_click = move |_| {
        if let AppStatus::Error(err) = &*status.read() {
            let _ = write_clipboard(err);
        }
    };

    let on_edit_url_click = move |_| {
        status.set(AppStatus::Idle);
    };

    let on_retry_click = {
        let tx = tx.clone();
        move |_: MouseEvent| {
            if let Some(job_id) = *active_job_id.read() {
                let tx_clone = tx.clone();
                spawn(async move {
                    let _ = tx_clone.send(AppMessage::RetryJob(job_id)).await;
                });
            }
        }
    };

    let on_title_click = move |_| {
        let _ = open::that(util::current_link_value(
            &url.read(),
            metadata.read().as_ref().and_then(|m| m.id.as_deref()),
        ));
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
                thumb_save_error,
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

    let on_retry_metadata = {
        let tx = tx.clone();
        move |_| {
            retry_metadata_for_active(
                tx.clone(),
                status,
                metadata,
                thumbnail_base64,
                thumbnail_bytes,
                thumb_saved_to,
                show_playlist,
                jobs,
                active_job_id,
            );
        }
    };

    let on_retry_thumbnail = {
        let tx = tx.clone();
        move |_| retry_thumbnail_for_active(tx.clone(), jobs, active_job_id)
    };

    let on_copy_diagnostics = move |_| {
        let Some(id) = *active_job_id.read() else {
            return;
        };
        let Some(text) = jobs
            .read()
            .iter()
            .find(|job| job.id == id)
            .map(DownloadJob::diagnostics_text)
        else {
            return;
        };
        // JSON-encode the payload before handing it to the browser so
        // newlines / quotes / backslashes survive the JS trip. If
        // serialization somehow fails, fall back to a literal `null`
        // rather than an empty string — writing an empty string to
        // the user's clipboard would silently clear it.
        let script = match serde_json::to_string(&text) {
            Ok(encoded) => format!("navigator.clipboard.writeText({encoded});"),
            Err(err) => {
                tracing::error!(?err, "diagnostics copy: serde_json failed");
                return;
            }
        };
        dioxus::document::eval(&script);
    };

    let on_dismiss_diagnostics = move |_| {
        let Some(id) = *active_job_id.read() else {
            return;
        };
        if let Some(job) = jobs.write().iter_mut().find(|job| job.id == id) {
            job.diagnostics.clear();
        }
    };

    let on_refresh_tools = {
        let tx = tx.clone();
        move |_| refresh_binary_health(tx.clone())
    };

    // Mode changer helper is defined outside App component

    // How many dots to light up based on current status:
    // 0 = idle, 1 = fetching, animated by percent during download, 3 = ready/done
    let dots_lit = match &*status.read() {
        AppStatus::Idle => 0u8,
        AppStatus::Fetching => 1,
        AppStatus::Ready => 3,
        AppStatus::Downloading => {
            let pct = download.read().percent;
            if pct < 33.0 { 1 } else if pct < 66.0 { 2 } else { 3 }
        }
        AppStatus::Done => 3,
        AppStatus::Error(_) => 0,
    };
    let is_downloading_state = matches!(&*status.read(), AppStatus::Downloading);

    rsx! {
        // Embed the CSS stylesheet
        style { {include_str!("style.css")} }

        div {
            class: "app-container",
            tabindex: 0,
            onfocusin: move |_| focused.set(true),
            onfocusout: move |_| focused.set(false),
            onclick: move |_| {
                if *show_more_actions.read() {
                    show_more_actions.set(false);
                }
            },
            onkeydown: move |evt| {
                if evt.key() == Key::Escape {
                    if *show_settings.read() {
                        show_settings.set(false);
                    } else {
                        dioxus::desktop::use_window().close();
                    }
                }
            },
            ondragover: move |evt: Event<DragData>| {
                evt.prevent_default();
            },
            ondrop: {
                let tx = tx.clone();
                move |evt: Event<DragData>| {
                    evt.prevent_default();
                    // Read clipboard after drop — WebView2 drag-and-drop of text URLs
                    // doesn't expose the dropped text via DragData, but the URL is
                    // typically in the clipboard after a drag from a browser.
                    if let Some(text) = read_clipboard() {
                        let text = text.trim().to_string();
                        if util::parse_video_url(&text).is_some() {
                            url.set(text.clone());
                            queue_and_fetch_url(
                                text,
                                tx.clone(),
                                status,
                                metadata,
                                thumbnail_base64,
                                thumbnail_bytes,
                                thumb_saved_to,
                                show_playlist,
                                jobs,
                                active_job_id,
                                next_job_id,
                                show_more_actions,
                                options,
                            );
                        }
                    }
                }
            },

            // Header bar
            header {
                class: "header",
                div {
                    class: "logo-container",
                    div {
                        class: if is_downloading_state { "header-dots dots-pulsing" } else { "header-dots" },
                        div { class: if dots_lit >= 1 { "header-dot lit" } else { "header-dot" } }
                        div { class: if dots_lit >= 2 { "header-dot lit" } else { "header-dot" } }
                        div { class: if dots_lit >= 3 { "header-dot lit" } else { "header-dot" } }
                    }
                }
                div {
                    class: "header-actions",
                    button {
                        class: if *show_queue.read() { "settings-trigger active" } else { "settings-trigger" },
                        title: "Queue & history",
                        onclick: move |_| {
                            let next_val = !*show_queue.read();
                            show_queue.set(next_val);
                        },
                        "☰"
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
                                    queue_and_fetch_url(
                                        url.read().clone(),
                                        tx.clone(),
                                        status,
                                        metadata,
                                        thumbnail_base64,
                                        thumbnail_bytes,
                                        thumb_saved_to,
                                        show_playlist,
                                        jobs,
                                        active_job_id,
                                        next_job_id,
                                        show_more_actions,
                                        options,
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

                // Queue & History Modal
                if *show_queue.read() {
                    div {
                        class: "modal-backdrop open",
                        onclick: move |_| show_queue.set(false),
                        div {
                            class: "modal-window queue-modal",
                            onclick: move |evt| evt.stop_propagation(),
                            div {
                                class: "modal-header",
                                span { "☰  Queue & history" }
                                span { class: "queue-count", "{jobs.read().len()} items" }
                                button {
                                    class: "modal-close",
                                    onclick: move |_| show_queue.set(false),
                                    "×"
                                }
                            }
                            div {
                                class: "modal-body queue-list",
                                {
                                    jobs.read().iter().rev().map(|job| {
                                        let job_id = job.id;
                                        let is_active = *active_job_id.read() == Some(job_id);
                                        let status_text = format!("{:?}", job.status);
                                        let status_class = match job.status {
                                            JobStatus::Queued => "queued",
                                            JobStatus::Fetching => "fetching",
                                            JobStatus::Ready => "ready",
                                            JobStatus::Downloading => "downloading",
                                            JobStatus::Paused => "paused",
                                            JobStatus::Done => "done",
                                            JobStatus::Failed => "failed",
                                            JobStatus::Cancelled => "cancelled",
                                        };
                                        let title = job.metadata.as_ref().map(|m| util::clamp_title(&m.title, 36)).unwrap_or_else(|| util::clamp_title(&job.url, 36));
                                        let selected_count = job.selected_or_all_playlist_items().len();
                                        let playlist_count = job.playlist_count();
                                        let tx_for_retry = tx.clone();
                                        let tx_redownload = tx.clone();
                                        rsx! {
                                            div {
                                                key: "{job_id}",
                                                class: if is_active { "queue-row active" } else { "queue-row" },
                                                onclick: move |_| {
                                                    active_job_id.set(Some(job_id));
                                                    show_more_actions.set(false);
                                                    show_queue.set(false);
                                                    if let Some(job) = jobs.read().iter().find(|job| job.id == job_id) {
                                                        url.set(job.url.clone());
                                                        metadata.set(job.metadata.clone());
                                                        thumbnail_base64.set(job.thumbnail_base64.clone());
                                                        thumbnail_bytes.set(job.thumbnail_bytes.clone());
                                                        options.set(job.options.clone());
                                                        download.set(DownloadState {
                                                            percent: job.progress.percent,
                                                            status: if job.status == JobStatus::Paused {
                                                                "Paused".to_string()
                                                            } else {
                                                                job.progress.status.clone()
                                                            },
                                                            speed: job.progress.speed.clone(),
                                                            eta: job.progress.eta.clone(),
                                                            size: job.progress.size_str.clone(),
                                                        });
                                                        status.set(match job.status {
                                                            JobStatus::Queued => AppStatus::Idle,
                                                            JobStatus::Fetching => AppStatus::Fetching,
                                                            JobStatus::Ready => AppStatus::Ready,
                                                            JobStatus::Downloading => AppStatus::Downloading,
                                                            JobStatus::Done => AppStatus::Done,
                                                            JobStatus::Failed => AppStatus::Error(job.error.clone().unwrap_or_else(|| "Download failed".to_string())),
                                                            JobStatus::Cancelled => AppStatus::Error("Download cancelled.".to_string()),
                                                            JobStatus::Paused => AppStatus::Downloading,
                                                        });
                                                    }
                                                },
                                                div { class: format!("queue-status-dot {}", status_class) }
                                                span { class: "queue-name", "{title}" }
                                                if job.status == JobStatus::Downloading && job.progress.percent > 0.0 {
                                                    div {
                                                        class: "queue-progress",
                                                        div {
                                                            class: "queue-progress-bar",
                                                            style: "width: {job.progress.percent:.0}%"
                                                        }
                                                    }
                                                    span { class: "queue-progress-text", "{job.progress.percent:.0}%" }
                                                } else {
                                                    span { class: format!("queue-status-badge {}", status_class), "{status_text}" }
                                                }
                                                if playlist_count > 0 {
                                                    span { class: "queue-count", "{selected_count}/{playlist_count}" }
                                                }
                                                if job.status == JobStatus::Failed || job.status == JobStatus::Cancelled {
                                                    button {
                                                        class: "queue-retry-btn",
                                                        title: "Retry download",
                                                        onclick: move |evt: MouseEvent| {
                                                            evt.stop_propagation();
                                                            let tx_retry = tx_for_retry.clone();
                                                            spawn(async move {
                                                                let _ = tx_retry.send(AppMessage::RetryJob(job_id)).await;
                                                            });
                                                        },
                                                        "↻"
                                                    }
                                                }
                                                if job.status == JobStatus::Done {
                                                    button {
                                                        class: "queue-retry-btn",
                                                        title: "Download again",
                                                        onclick: move |evt: MouseEvent| {
                                                            evt.stop_propagation();
                                                            let job_data = jobs.read().iter().find(|j| j.id == job_id).map(|j| (j.url.clone(), j.options.clone()));
                                                            if let Some((redownload_url, redownload_opts)) = job_data {
                                                                let new_id = *next_job_id.read();
                                                                next_job_id.set(new_id + 1);
                                                                let mut new_job = DownloadJob::new(new_id, redownload_url, redownload_opts);
                                                                new_job.max_retries = crate::config::AppConfig::load().max_retries;
                                                                new_job.status = JobStatus::Queued;
                                                                jobs.write().push(new_job);
                                                                active_job_id.set(Some(new_id));
                                                                show_queue.set(false);
                                                                begin_job_download(new_id, jobs, tx_redownload.clone(), status, download);
                                                            }
                                                        },
                                                        "⬇"
                                                    }
                                                }
                                                button {
                                                    class: "queue-remove-btn",
                                                    onclick: move |evt| {
                                                        evt.stop_propagation();
                                                        let is_active = *active_job_id.read() == Some(job_id);
                                                        if is_active {
                                                            if let Some(job) = jobs.write().iter_mut().find(|j| j.id == job_id) {
                                                                job.cancel.cancel();
                                                            }
                                                            status.set(AppStatus::Idle);
                                                            url.set(String::new());
                                                            metadata.set(None);
                                                            thumbnail_base64.set(None);
                                                            thumbnail_bytes.set(None);
                                                            thumb_saved_to.set(None);
                                                            active_job_id.set(None);
                                                        }

                                                        let mut w = jobs.write();
                                                        if let Some(pos) = w.iter().position(|job| job.id == job_id) {
                                                            w.remove(pos);
                                                        }

                                                        if is_active && !w.is_empty() {
                                                            if let Some(next_job) = w.last() {
                                                                let next_id = next_job.id;
                                                                let url_clone = next_job.url.clone();
                                                                let metadata_clone = next_job.metadata.clone();
                                                                let thumb_b64 = next_job.thumbnail_base64.clone();
                                                                let thumb_bytes = next_job.thumbnail_bytes.clone();
                                                                let options_clone = next_job.options.clone();
                                                                let dl_state = DownloadState {
                                                                    percent: next_job.progress.percent,
                                                                    status: if next_job.status == JobStatus::Paused {
                                                                        "Paused".to_string()
                                                                    } else {
                                                                        next_job.progress.status.clone()
                                                                    },
                                                                    speed: next_job.progress.speed.clone(),
                                                                    eta: next_job.progress.eta.clone(),
                                                                    size: next_job.progress.size_str.clone(),
                                                                };
                                                                let app_status = match next_job.status {
                                                                    JobStatus::Queued => AppStatus::Idle,
                                                                    JobStatus::Fetching => AppStatus::Fetching,
                                                                    JobStatus::Ready => AppStatus::Ready,
                                                                    JobStatus::Downloading => AppStatus::Downloading,
                                                                    JobStatus::Done => AppStatus::Done,
                                                                    JobStatus::Failed => AppStatus::Error(next_job.error.clone().unwrap_or_else(|| "Download failed".to_string())),
                                                                    JobStatus::Cancelled => AppStatus::Error("Download cancelled.".to_string()),
                                                                    JobStatus::Paused => AppStatus::Downloading,
                                                                };

                                                                drop(w);

                                                                active_job_id.set(Some(next_id));
                                                                url.set(url_clone);
                                                                metadata.set(metadata_clone);
                                                                thumbnail_base64.set(thumb_b64);
                                                                thumbnail_bytes.set(thumb_bytes);
                                                                options.set(options_clone);
                                                                download.set(dl_state);
                                                                status.set(app_status);
                                                            }
                                                        }
                                                    },
                                                    "×"
                                                }
                                            }
                                        }
                                    })
                                }
                            }
                        }
                    }
                }

                // Parallel downloads overview (shown when 2+ jobs are downloading)
                {
                    let downloading_jobs: Vec<_> = jobs.read().iter()
                        .filter(|j| j.status == JobStatus::Downloading)
                        .map(|j| (j.id, j.metadata.as_ref().map(|m| util::clamp_title(&m.title, 30)).unwrap_or_else(|| util::clamp_title(&j.url, 30)), j.progress.percent, j.progress.speed.clone(), j.progress.eta.clone()))
                        .collect();
                    if downloading_jobs.len() >= 2 {
                        rsx! {
                            div {
                                class: "parallel-downloads",
                                div { class: "parallel-header", "⬇ {downloading_jobs.len()} active downloads" }
                                {
                                    downloading_jobs.iter().map(|(jid, title, pct, speed, eta)| {
                                        rsx! {
                                            div {
                                                key: "{jid}",
                                                class: "parallel-card",
                                                div { class: "parallel-title", "{title}" }
                                                div {
                                                    class: "parallel-bar-container",
                                                    div { class: "parallel-bar", style: "width: {pct:.0}%" }
                                                }
                                                div {
                                                    class: "parallel-stats",
                                                    span { "{pct:.0}%" }
                                                    if !speed.is_empty() {
                                                        span { "{speed}" }
                                                    }
                                                    if !eta.is_empty() {
                                                        span { "ETA {eta}" }
                                                    }
                                                }
                                            }
                                        }
                                    })
                                }
                            }
                        }
                    } else {
                        rsx! {}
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
                            button {
                                class: "btn",
                                onclick: on_retry_metadata,
                                "Retry metadata"
                            }
                        }
                    },
                    AppStatus::Ready => {
                        let meta_ref = metadata.read();
                        if let Some(meta) = meta_ref.as_ref() {
                        let is_playlist = meta.entries.as_ref().is_some_and(|e| !e.is_empty());
                        let count = meta.entries.as_ref().map(|e| e.len()).unwrap_or(0);

                        let max_height = meta.formats.as_ref()
                            .and_then(|f| f.iter().filter_map(|fmt| fmt.height).max())
                            .unwrap_or(2160); // Default if unknown

                        let channel_url = meta.channel_url.clone();
                        let channel_name = meta.channel.clone().or_else(|| meta.uploader.clone());
                        let duration_str = meta.duration.map(util::format_duration);
                        let is_show_playlist = *show_playlist.read();
                        let playlist_toggle_text = if is_show_playlist { "▾  Hide videos" } else { "▸  Show videos" };

                        let playlist_rows = if is_show_playlist && meta.entries.is_some() {
                            meta.entries.as_ref().unwrap().iter().enumerate().map(|(idx, entry)| {
                                let item_no = idx + 1;
                                let entry_link = entry.url.clone().unwrap_or_else(|| util::watch_url(&entry.id));
                                let title = util::clamp_title(&entry.title, 44);
                                let duration_str = entry.duration.map(util::format_duration);
                                let selected = (*active_job_id
                                    .read())
                                    .and_then(|id| {
                                        jobs.read()
                                            .iter()
                                            .find(|job| job.id == id)
                                            .map(|job| job.selected_playlist_items.contains(&item_no))
                                    })
                                    .unwrap_or(true);
                                (item_no, title, entry_link, duration_str, selected)
                            }).collect::<Vec<_>>()
                        } else {
                            Vec::new()
                        };

                        let thumb_src = thumbnail_base64.read().clone();
                        let thumb_saved = thumb_saved_to.read().is_some();
                        let thumb_badge_text = if thumb_saved { "✓  Saved — click to open" } else { "⬇  Click to save preview" };

                        let current_link_val = util::current_link_value(&url.read(), meta.id.as_deref());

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
                                // Already downloaded banner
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
                                        if let Some(err) = thumb_save_error.read().as_ref() {
                                            div {
                                                class: "thumbnail-error",
                                                "{err}"
                                            }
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
                                            if let Some(name) = channel_name {
                                                if let Some(ch_url) = channel_url {
                                                    a {
                                                        class: "chip chip-link",
                                                        href: "{ch_url}",
                                                        onclick: move |evt| {
                                                            evt.prevent_default();
                                                            let _ = open::that(&ch_url);
                                                        },
                                                        "↗ {name}"
                                                    }
                                                } else {
                                                    span { class: "chip", "{name}" }
                                                }
                                            }
                                            if is_playlist {
                                                span { class: "chip", "{count} videos" }
                                            }
                                            if let Some(dur_str) = duration_str {
                                                span { class: "chip", "{dur_str}" }
                                            }
                                            div {
                                                class: "more-actions-container",
                                                onclick: move |evt| evt.stop_propagation(),
                                                button {
                                                    class: "more-actions-trigger",
                                                    onclick: move |evt| {
                                                        evt.stop_propagation();
                                                        let next = !*show_more_actions.read();
                                                        show_more_actions.set(next);
                                                    },
                                                    "⋮"
                                                }
                                                if *show_more_actions.read() {
                                                    div {
                                                        class: "more-actions-dropdown",
                                                        onclick: move |evt| evt.stop_propagation(),
                                                        div {
                                                            class: "dropdown-item",
                                                            onclick: move |evt| {
                                                                show_more_actions.set(false);
                                                                on_retry_metadata(evt);
                                                            },
                                                            "🔄 Retry metadata"
                                                        }
                                                        div {
                                                            class: "dropdown-item",
                                                            onclick: move |evt| {
                                                                show_more_actions.set(false);
                                                                on_retry_thumbnail(evt);
                                                            },
                                                            "🖼️ Retry thumbnail"
                                                        }
                                                    }
                                                }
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
                                                if is_show_playlist {
                                                    div {
                                                        class: "playlist-actions",
                                                        button {
                                                            class: "btn btn-small",
                                                            onclick: move |_| {
                                                                if let Some(id) = *active_job_id.read() {
                                                                    if let Some(job) = jobs.write().iter_mut().find(|job| job.id == id) {
                                                                        job.select_all_playlist_items();
                                                                    }
                                                                }
                                                            },
                                                            "All"
                                                        }
                                                        button {
                                                            class: "btn btn-small",
                                                            onclick: move |_| {
                                                                if let Some(id) = *active_job_id.read() {
                                                                    if let Some(job) = jobs.write().iter_mut().find(|job| job.id == id) {
                                                                        job.clear_playlist_selection();
                                                                    }
                                                                }
                                                            },
                                                            "None"
                                                        }
                                                    }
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
                                                                let selected = row.4;
                                                                rsx! {
                                                                    div {
                                                                        key: "{idx}",
                                                                        class: "playlist-row",
                                                                        input {
                                                                            r#type: "checkbox",
                                                                            checked: selected,
                                                                            onclick: move |evt| evt.stop_propagation(),
                                                                            onchange: move |_| {
                                                                                if let Some(id) = *active_job_id.read() {
                                                                                    if let Some(job) = jobs.write().iter_mut().find(|job| job.id == id) {
                                                                                        job.toggle_playlist_item(idx);
                                                                                    }
                                                                                }
                                                                            }
                                                                        }
                                                                        span { class: "playlist-idx", "{idx:>2}" }
                                                                        span { class: "playlist-title", "{title}" }
                                                                        if let Some(dur_str) = duration {
                                                                            span { class: "playlist-duration", "{dur_str}" }
                                                                        }
                                                                        button {
                                                                            class: "row-open",
                                                                            onclick: move |_| {
                                                                                let _ = open::that(&link);
                                                                            },
                                                                            "↗"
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

                                if !binary_health.read().ffmpeg.available {
                                    div {
                                        class: "warning-banner",
                                        "ffmpeg not found. Video+Audio mode will produce lower quality output. Install ffmpeg in Settings."
                                    }
                                }

                                // Download Options Card
                                div {
                                    class: "card",
                                    // Format Presets dropdown
                                    {
                                        let presets = config.read().format_presets.clone();
                                        if presets.is_empty() {
                                            rsx! {}
                                        } else {
                                            rsx! {
                                                div {
                                                    class: "options-section presets-section",
                                                    div {
                                                        class: "presets-row",
                                                        span { class: "presets-label", "Preset: " }
                                                        select {
                                                            class: "select-dropdown presets-select",
                                                            onchange: move |evt| {
                                                                let val = evt.value();
                                                                if let Some(idx_str) = val.strip_prefix("p") {
                                                                    if let Ok(idx) = idx_str.parse::<usize>() {
                                                                        config.read().apply_preset(idx, &mut options.write());
                                                                    }
                                                                }
                                                            },
                                                            option { value: "", "— Quick switch —" }
                                                            {
                                                                presets.iter().enumerate().map(|(i, p)| {
                                                                    let val = format!("p{i}");
                                                                    let label = p.name.clone();
                                                                    rsx! {
                                                                        option { value: "{val}", "{label}" }
                                                                    }
                                                                })
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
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
                                                    if max_height >= 2160 { option { value: "2160", "📺 2160p" } }
                                                    if max_height >= 1440 { option { value: "1440", "📺 1440p" } }
                                                    if max_height >= 1080 { option { value: "1080", "📺 1080p" } }
                                                    if max_height >= 720 { option { value: "720", "📺 720p" } }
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
                                                onclick: move |_| async move {
                                                    if let Some(folder) = rfd::AsyncFileDialog::new().pick_folder().await {
                                                        options.write().output_dir = folder.path().to_string_lossy().to_string();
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
                        } else {
                            rsx! {
                                div {
                                    class: "card downloading-state",
                                    div {
                                        class: "progress-header",
                                        div { class: "spinner" }
                                        div { class: "progress-title", "Preparing…" }
                                    }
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
                                "✕ Cancel"
                            }
                            if let Some(job_id) = *active_job_id.read() {
                                {
                                    let is_paused = jobs.read().iter()
                                        .find(|j| j.id == job_id)
                                        .map(|j| j.status == JobStatus::Paused)
                                        .unwrap_or(false);

                                    if is_paused {
                                        let tx_resume = tx.clone();
                                        rsx! {
                                            button {
                                                class: "btn btn-primary btn-large",
                                                onclick: move |_| {
                                                    let _ = tx_resume.send(AppMessage::ResumeJob(job_id));
                                                },
                                                "Resume"
                                            }
                                        }
                                    } else {
                                        let tx_pause = tx.clone();
                                        rsx! {
                                            button {
                                                class: "btn btn-primary btn-large",
                                                onclick: move |_| {
                                                    let _ = tx_pause.send(AppMessage::PauseJob(job_id));
                                                },
                                                "Pause"
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    },
                    AppStatus::Done => {
                        let done_job = active_job_id
                            .read()
                            .and_then(|id| {
                                jobs.read().iter().find(|job| job.id == id).cloned()
                            });
                        let done_title = done_job.as_ref().and_then(|j| j.metadata.as_ref().map(|m| m.title.clone()));
                        let done_channel = done_job.as_ref().and_then(|j| j.metadata.as_ref().and_then(|m| m.channel.clone().or_else(|| m.uploader.clone())));
                        let done_duration = done_job.as_ref().and_then(|j| j.metadata.as_ref().and_then(|m| m.duration.map(util::format_duration)));
                        let done_thumb = done_job.as_ref().and_then(|j| j.thumbnail_base64.clone());
                        let done_quality = done_job.as_ref().and_then(|j| j.actual_height.map(|h| format!("{h}p")));
                        let done_format = done_job.as_ref().map(|j| j.options.format.clone()).unwrap_or_default();
                        let done_size = done_job.as_ref().map(|j| j.progress.size_str.clone()).unwrap_or_default();
                        let done_mode = done_job.as_ref().map(|j| format!("{:?}", j.options.mode)).unwrap_or_default();
                        rsx! {
                            // Already downloaded banner
                            div {
                                class: "already-downloaded-banner",
                                span { "✔  File already downloaded" }
                                button {
                                    class: "banner-btn",
                                    onclick: move |_| { let _ = open::that(&options.read().output_dir); },
                                    "📂 Open folder"
                                }
                            }
                            // Metadata card
                            div {
                                class: "card metadata-hero",
                                div {
                                    class: "thumbnail-container",
                                    if let Some(src) = done_thumb {
                                        img { class: "thumbnail-img", src: "{src}" }
                                    } else {
                                        div { class: "thumbnail-placeholder", "🎬" }
                                    }
                                }
                                div {
                                    class: "meta-info-container",
                                    div {
                                        class: "meta-title-row",
                                        span { class: "tag tag-video", "VIDEO" }
                                        if let Some(title) = done_title {
                                            span { class: "meta-title", "{title}" }
                                        }
                                    }
                                    div {
                                        class: "chips-row",
                                        if let Some(ch) = done_channel {
                                            span { class: "chip", "{ch}" }
                                        }
                                        if let Some(dur) = done_duration {
                                            span { class: "chip", "{dur}" }
                                        }
                                    }
                                    div {
                                        class: "done-meta",
                                        if let Some(q) = done_quality {
                                            span { "📺 {q}" }
                                        }
                                        if !done_format.is_empty() {
                                            span { "📦 {done_format}" }
                                        }
                                        if !done_size.is_empty() {
                                            span { "💾 {done_size}" }
                                        }
                                        if !done_mode.is_empty() {
                                            span { "{done_mode}" }
                                        }
                                    }
                                }
                            }
                            // Download options (compact)
                            div {
                                class: "card",
                                div {
                                    class: "options-section",
                                    div { class: "section-title", "Download again" }
                                    div {
                                        class: "options-row-compact",
                                        select {
                                            class: "select-dropdown",
                                            value: "{options.read().video_quality.clone()}",
                                            onchange: move |evt| options.write().video_quality = evt.value(),
                                            option { value: "best", "📺 Best" }
                                            option { value: "2160", "📺 2160p" }
                                            option { value: "1440", "📺 1440p" }
                                            option { value: "1080", "📺 1080p" }
                                            option { value: "720", "📺 720p" }
                                        }
                                        select {
                                            class: "select-dropdown",
                                            value: "{options.read().format.clone()}",
                                            onchange: move |evt| options.write().format = evt.value(),
                                            option { value: "mp4", "📦 mp4" }
                                            option { value: "mkv", "📦 mkv" }
                                            option { value: "webm", "📦 webm" }
                                        }
                                    }
                                }
                            }
                            button {
                                class: "btn btn-primary btn-large",
                                onclick: on_download_click,
                                "⬇  Download again"
                            }
                            button {
                                class: "btn",
                                style: "margin-top: 6px;",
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
                                onclick: on_retry_click,
                                "Retry"
                            }
                            div {
                                style: "display: flex; gap: 8px; margin-top: 8px;",
                                button {
                                    class: "btn btn-small",
                                    onclick: on_copy_error_click,
                                    "Copy error"
                                }
                                button {
                                    class: "btn btn-small",
                                    onclick: on_edit_url_click,
                                    "Edit URL"
                                }
                                button {
                                    class: "btn btn-small",
                                    onclick: on_dismiss_click,
                                    "Dismiss"
                                }
                            }
                        }
                    }
                }
                }
                {
                    let diagnostics = (*active_job_id.read())
                        .and_then(|id| jobs.read().iter().find(|job| job.id == id).map(DownloadJob::diagnostics_text))
                        .unwrap_or_default();
                    if !diagnostics.is_empty() {
                        rsx! {
                            div {
                                class: "diagnostics-card",
                                div {
                                    class: "queue-title",
                                    span { "yt-dlp diagnostics" }
                                    div {
                                        style: "display: flex; gap: 6px;",
                                        button {
                                            class: "btn btn-small",
                                            onclick: on_copy_diagnostics,
                                            "Copy"
                                        }
                                        button {
                                            class: "btn btn-small",
                                            onclick: on_dismiss_diagnostics,
                                            "Close"
                                        }
                                    }
                                }
                                pre { class: "diagnostics-log", "{diagnostics}" }
                            }
                        }
                    } else {
                        rsx! {}
                    }
                }
            }

            // Settings Modal Modal
            {
                let opt = options.read();
                let proxy_val = opt.proxy.clone().unwrap_or_default();
                let limit_rate_val = opt.limit_rate.clone().unwrap_or_default();
                let filename_template_val = opt.filename_template.clone();
                let download_sections_val = opt.download_sections.clone().unwrap_or_default();
                let subtitle_languages_val = opt.subtitle_languages.clone();
                drop(opt);

                rsx! {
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
                                            title: "Switch to light theme",
                                            onclick: move |_| dark_mode.set(false),
                                            "☀  Light"
                                        }
                                        button {
                                            class: if *dark_mode.read() { "theme-btn active" } else { "theme-btn" },
                                            title: "Switch to dark theme",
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
                                        title: "Embed metadata: writes video title, uploader, date and other tags into the file's metadata (requires ffmpeg)",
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
                                        title: "Embed thumbnail: sets the video's thumbnail as cover art in the file (requires ffmpeg for audio formats)",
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

                                // Post-download action
                                {
                                    let action = config.read().post_download_action.clone();
                                    rsx! {
                                        div {
                                            class: "settings-row",
                                            div {
                                                class: "settings-info",
                                                span { class: "settings-label", "After download" }
                                                span { class: "settings-desc", "Action when download completes" }
                                            }
                                            select {
                                                class: "select-dropdown",
                                                title: "Choose what happens when a download finishes: do nothing, open the downloaded file, or open the output folder",
                                                onchange: move |evt| {
                                                    config.write().post_download_action = evt.value();
                                                },
                                                option { value: "none", selected: action == "none" || action.is_empty(), "Do nothing" }
                                                option { value: "open_file", selected: action == "open_file", "Open file" }
                                                option { value: "open_folder", selected: action == "open_folder", "Open folder" }
                                            }
                                        }
                                    }
                                }

                                // Auto-continue toggle
                                div {
                                    class: "settings-row",
                                    div {
                                        class: "settings-info",
                                        span { class: "settings-label", "Auto-continue" }
                                        span { class: "settings-desc", "Automatically start next queued download" }
                                    }
                                    div {
                                        class: "toggle-container",
                                        title: "Auto-continue: when enabled, queued downloads start automatically after metadata is fetched — no need to click Download for each one",
                                        onclick: move |_| {
                                            let val = config.read().auto_continue;
                                            config.write().auto_continue = !val;
                                        },
                                        div {
                                            class: if config.read().auto_continue { "toggle-switch active" } else { "toggle-switch" },
                                            div { class: "toggle-knob" }
                                        }
                                    }
                                }

                                // Concurrent downloads
                                {
                                    let concurrent = config.read().max_concurrent_downloads;
                                    rsx! {
                                        div {
                                            class: "settings-row",
                                            div {
                                                class: "settings-info",
                                                span { class: "settings-label", "Concurrent downloads" }
                                                span { class: "settings-desc", "Maximum parallel downloads (1-5)" }
                                            }
                                            select {
                                                class: "select-dropdown",
                                                title: "Set how many downloads can run at the same time. Higher values download faster but use more bandwidth. Requires Auto-continue to be enabled for automatic queue processing.",
                                                onchange: move |evt| {
                                                    if let Ok(n) = evt.value().parse::<usize>() {
                                                        config.write().max_concurrent_downloads = n.clamp(1, 5);
                                                    }
                                                },
                                                option { value: "1", selected: concurrent == 1, "1" }
                                                option { value: "2", selected: concurrent == 2, "2" }
                                                option { value: "3", selected: concurrent == 3, "3" }
                                                option { value: "4", selected: concurrent == 4, "4" }
                                                option { value: "5", selected: concurrent == 5, "5" }
                                            }
                                        }
                                    }
                                }

                                // Max retries
                                {
                                    let retries = config.read().max_retries;
                                    rsx! {
                                        div {
                                            class: "settings-row",
                                            div {
                                                class: "settings-info",
                                                span { class: "settings-label", "Max retries" }
                                                span { class: "settings-desc", "Automatic retries on failure (0-5)" }
                                            }
                                            select {
                                                class: "select-dropdown",
                                                title: "Number of automatic retry attempts when a download fails due to network errors. Set to 0 to disable auto-retry. Manual retries from the queue are always available.",
                                                onchange: move |evt| {
                                                    if let Ok(n) = evt.value().parse::<u32>() {
                                                        config.write().max_retries = n.clamp(0, 5);
                                                    }
                                                },
                                                option { value: "0", selected: retries == 0, "0 (disabled)" }
                                                option { value: "1", selected: retries == 1, "1" }
                                                option { value: "2", selected: retries == 2, "2" }
                                                option { value: "3", selected: retries == 3, "3" }
                                                option { value: "4", selected: retries == 4, "4" }
                                                option { value: "5", selected: retries == 5, "5" }
                                            }
                                        }
                                    }
                                }

                                // Format Presets Management
                                div { class: "settings-divider" }
                                div { class: "section-title", "⚡  Format Presets" }
                                {
                                    let presets = config.read().format_presets.clone();
                                    if presets.is_empty() {
                                        rsx! {
                                            div {
                                                class: "settings-row",
                                                span { class: "settings-desc", "No saved presets. Click \"Save as preset\" below to store your current settings." }
                                            }
                                        }
                                    } else {
                                        rsx! {
                                            {
                                                presets.iter().enumerate().map(|(i, p)| {
                                                    let name = p.name.clone();
                                                    rsx! {
                                                        div {
                                                            class: "settings-row",
                                                            span { class: "settings-label", "{name}" }
                                                            span { class: "settings-desc", "{p.mode:?} / {p.format} / v:{p.video_quality} / a:{p.audio_quality}" }
                                                            button {
                                                                class: "btn-icon preset-delete-btn",
                                                                title: "Delete preset",
                                                                onclick: move |_| {
                                                                    let mut c = config.write();
                                                                    c.remove_preset(i);
                                                                    let _ = c.save();
                                                                },
                                                                "🗑"
                                                            }
                                                        }
                                                    }
                                                })
                                            }
                                        }
                                    }
                                }
                                div {
                                    class: "settings-row-vertical",
                                    span { class: "settings-label", "Save current settings as preset" }
                                    div { class: "preset-save-row",
                                        input {
                                            class: "settings-input preset-name-input",
                                            placeholder: "Preset name...",
                                            value: "{preset_name.read().clone()}",
                                            oninput: move |evt| {
                                                preset_name.set(evt.value());
                                            },
                                        }
                                        button {
                                            class: "btn btn-small",
                                            title: "Save the current mode, format, quality, codec and other settings as a named preset for quick switching later",
                                            onclick: move |_| {
                                                let opts = options.read().clone();
                                                let typed = preset_name.read().trim().to_string();
                                                let name = if typed.is_empty() {
                                                    format!("Preset {}", config.read().format_presets.len() + 1)
                                                } else {
                                                    typed
                                                };
                                                {
                                                    let mut c = config.write();
                                                    c.save_preset(name, &opts);
                                                    let _ = c.save();
                                                }
                                                preset_name.set(String::new());
                                            },
                                            "💾 Save as preset"
                                        }
                                    }
                                }

                                 // Advanced Settings
                                 div {
                                     class: "settings-row",
                                     style: "cursor: pointer; user-select: none; margin-bottom: 2px;",
                                     onclick: move |_| {
                                         let next = !*show_advanced_settings.read();
                                         show_advanced_settings.set(next);
                                     },
                                     div {
                                         class: "settings-info",
                                         span { class: "settings-label", "⚙️  Advanced Settings" }
                                         span { class: "settings-desc", "Configure proxy, speed limit, filename template, etc." }
                                     }
                                     span {
                                         style: "font-size: 14px; color: var(--text-sec); font-weight: bold;",
                                         if *show_advanced_settings.read() { "▾" } else { "▸" }
                                     }
                                 }
                                 if *show_advanced_settings.read() {
                                     div {
                                         class: "advanced-settings-group",
                                         div {
                                             class: "settings-row-vertical",
                                             div {
                                                 class: "settings-info",
                                                 span { class: "settings-label", "Proxy Server" }
                                                 span { class: "settings-desc", "Route downloads through a proxy (HTTP/SOCKS5), e.g. socks5://127.0.0.1:1080" }
                                             }
                                             input {
                                                 class: "settings-input",
                                                 r#type: "text",
                                                 title: "Proxy server URL. Supports HTTP and SOCKS5 proxies. Format: protocol://host:port (e.g. socks5://127.0.0.1:1080 or http://proxy.example.com:8080). Leave empty for direct connection.",
                                                 value: "{proxy_val}",
                                                 placeholder: "e.g. socks5://127.0.0.1:1080",
                                                 oninput: move |evt| {
                                                     let value = evt.value();
                                                     options.write().proxy = (!value.trim().is_empty()).then_some(value);
                                                 }
                                             }
                                         }
                                         div {
                                             class: "settings-row-vertical",
                                             div {
                                                 class: "settings-info",
                                                 span { class: "settings-label", "Download speed limit" }
                                                 span { class: "settings-desc", "Limit speed to prevent connection saturation, e.g. 50K or 2M" }
                                             }
                                             input {
                                                 class: "settings-input",
                                                 r#type: "text",
                                                 title: "Maximum download speed. Use K for kilobytes/s or M for megabytes/s (e.g. 500K = 500 KB/s, 2M = 2 MB/s). Leave empty for unlimited speed.",
                                                 value: "{limit_rate_val}",
                                                 placeholder: "e.g. 50K or 2M",
                                                 oninput: move |evt| {
                                                     let value = evt.value();
                                                     options.write().limit_rate = (!value.trim().is_empty()).then_some(value);
                                                 }
                                             }
                                         }
                                         div {
                                             class: "settings-row-vertical",
                                             div {
                                                 class: "settings-info",
                                                 span { class: "settings-label", "Filename template" }
                                                 span { class: "settings-desc", "Naming template for downloaded files using yt-dlp tags" }
                                             }
                                             input {
                                                 class: "settings-input",
                                                 r#type: "text",
                                                 title: "yt-dlp output template. Common tags: %(title)s = video title, %(ext)s = file extension, %(uploader)s = channel name, %(upload_date)s = date, %(resolution)s = resolution. Must end with .%(ext)s",
                                                 value: "{filename_template_val}",
                                                 placeholder: "e.g. %(title)s.%(ext)s",
                                                 oninput: move |evt| {
                                                     options.write().filename_template = evt.value();
                                                 }
                                             }
                                         }
                                         div {
                                             class: "settings-row-vertical",
                                             div {
                                                 class: "settings-info",
                                                 span { class: "settings-label", "Download time range" }
                                                 span { class: "settings-desc", "Download a specific section only, e.g. *00:01:00-00:02:30" }
                                             }
                                             input {
                                                 class: "settings-input",
                                                 r#type: "text",
                                                 value: "{download_sections_val}",
                                                 placeholder: "e.g. *00:01:00-00:02:00",
                                                 oninput: move |evt| {
                                                     let value = evt.value();
                                                     options.write().download_sections = (!value.trim().is_empty()).then_some(value);
                                                 }
                                             }
                                         }
                                         div {
                                             class: "settings-row-vertical",
                                             div {
                                                 class: "settings-info",
                                                 span { class: "settings-label", "Subtitle languages" }
                                                 span { class: "settings-desc", "Comma-separated language codes (e.g. en,ru) or 'all'" }
                                             }
                                             input {
                                                 class: "settings-input",
                                                 r#type: "text",
                                                 value: "{subtitle_languages_val}",
                                                 placeholder: "e.g. en,ru or all",
                                                 oninput: move |evt| {
                                                     options.write().subtitle_languages = evt.value();
                                                 }
                                             }
                                         }
                                     }
                                 }

                                div { class: "settings-divider" }

                                // System
                                div { class: "section-title", "🖥  System" }
                                {
                                    let auto_update = config.read().auto_update_binaries;
                                    rsx! {
                                        div {
                                            class: "settings-row",
                                            div {
                                                class: "settings-info",
                                                span { class: "settings-label", "Auto-update binaries" }
                                                span { class: "settings-desc", "Automatically check for yt-dlp updates on startup" }
                                            }
                                            div {
                                                class: "toggle-container",
                                                title: "When enabled, Rubix checks for yt-dlp updates on startup and downloads the latest version automatically. Keeps your downloads working with the newest YouTube features.",
                                                onclick: move |_| {
                                                    let mut w = config.write();
                                                    w.auto_update_binaries = !w.auto_update_binaries;
                                                    let _ = w.save();
                                                },
                                                div {
                                                    class: if auto_update { "toggle-switch active" } else { "toggle-switch" },
                                                    div { class: "toggle-knob" }
                                                }
                                            }
                                        }
                                    }
                                }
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
                                            title: "Adds a 'Download with Rubix' option to the Windows right-click context menu on files and folders. When enabled, you can right-click any folder and start a download directly.",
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
                                            title: "Check GitHub for the latest yt-dlp release and download it if a newer version is available. This fixes most download issues caused by YouTube changes.",
                                            disabled: *ytdlp_update.read() == UpdateState::Working,
                                            onclick: on_ytdlp_check,
                                            "Check for updates"
                                        }
                                    }
                                }
                                {
                                    let health = binary_health.read().clone();
                                    let yt_path = health.yt_dlp.path.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "PATH fallback or missing".to_string());
                                    let ff_path = health.ffmpeg.path.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "PATH fallback or missing".to_string());
                                    rsx! {
                                        div {
                                            class: "settings-row",
                                            span { class: "settings-label", "Binaries status" }
                                            button {
                                                class: "btn",
                                                onclick: on_refresh_tools,
                                                "Refresh tools"
                                            }
                                        }
                                        div {
                                            class: "tool-health-details",
                                            // yt-dlp details
                                            div {
                                                class: "settings-row",
                                                div {
                                                    class: "settings-info",
                                                    div {
                                                        style: "display: flex; align-items: center;",
                                                        span { class: "settings-label", "{health.yt_dlp.name}" }
                                                        span {
                                                            class: "help-icon",
                                                            "data-tooltip": "{yt_path}",
                                                            "?"
                                                        }
                                                    }
                                                    span { class: "settings-desc", "{health.yt_dlp.note}" }
                                                }
                                                div {
                                                    class: "status-indicator",
                                                    div {
                                                        class: if health.yt_dlp.available { "status-dot success" } else { "status-dot danger" }
                                                    }
                                                    span {
                                                        class: "status-text",
                                                        style: "font-size: 12px; font-weight: 500;",
                                                        if health.yt_dlp.available { "Ready" } else { "Missing" }
                                                    }
                                                }
                                            }

                                            // ffmpeg details
                                            div {
                                                class: "settings-row",
                                                div {
                                                    class: "settings-info",
                                                    div {
                                                        style: "display: flex; align-items: center;",
                                                        span { class: "settings-label", "{health.ffmpeg.name}" }
                                                        span {
                                                            class: "help-icon",
                                                            "data-tooltip": "{ff_path}",
                                                            "?"
                                                        }
                                                    }
                                                    span { class: "settings-desc", "{health.ffmpeg.note}" }
                                                }
                                                div {
                                                    class: "status-indicator",
                                                    div {
                                                        class: if health.ffmpeg.available { "status-dot success" } else { "status-dot danger" }
                                                    }
                                                    span {
                                                        class: "status-text",
                                                        style: "font-size: 12px; font-weight: 500;",
                                                        if health.ffmpeg.available { "Ready" } else { "Missing" }
                                                    }
                                                }
                                            }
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
                                            div { class: "settings-desc", "You're on the latest semver release. Release checksum verification is reported only when upstream publishes a checksum asset." }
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_thumbnail_candidates_dedup() {
        let url = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";
        let c1 = thumbnail_candidates(url, None);
        assert_eq!(c1.len(), 4, "Should have 4 default candidates");

        let meta = VideoMetadata {
            type_name: None,
            id: Some("dQw4w9WgXcQ".to_string()),
            title: "Test".to_string(),
            uploader: None,
            channel_url: None,
            channel: None,
            duration: None,
            // Simulating metadata providing one of the default candidates
            thumbnail: Some("https://i.ytimg.com/vi/dQw4w9WgXcQ/maxresdefault.jpg".to_string()),
            formats: None,
            entries: None,
        };

        let c2 = thumbnail_candidates(url, Some(&meta));
        // The list should still have exactly 4 items, because the meta thumbnail is deduplicated
        assert_eq!(
            c2.len(),
            4,
            "Should deduplicate the meta thumbnail if it's identical"
        );
        assert_eq!(
            c2[0],
            "https://i.ytimg.com/vi/dQw4w9WgXcQ/maxresdefault.jpg"
        );
    }
}
