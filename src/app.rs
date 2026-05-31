use crate::clipboard::read_clipboard;
use crate::core::download::{start_download, ProgressUpdate};
use crate::core::metadata::{fetch_metadata, PlaylistEntry, VideoMetadata};
use crate::theme;
use crate::ui::options::{DownloadMode, DownloadOptions};
use crate::util;
use eframe::egui;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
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

#[derive(Default, PartialEq)]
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
    /// Texture-ready image plus the original encoded bytes (for "Save thumbnail").
    ThumbnailFetched(egui::ColorImage, Vec<u8>),
    DownloadProgress(ProgressUpdate),
    DownloadComplete,
    DownloadError(String),
    /// App update check finished: Ok(Some(version)) / Ok(None) / Err(msg).
    AppUpdateChecked(Result<Option<String>, String>),
    /// yt-dlp update finished.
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

pub struct YtDownloaderApp {
    url: String,
    status: AppStatus,
    download: DownloadState,
    metadata: Option<VideoMetadata>,
    thumbnail_texture: Option<egui::TextureHandle>,
    thumbnail_bytes: Option<Vec<u8>>,
    thumb_saved_to: Option<String>,
    show_playlist: bool,
    options: DownloadOptions,
    show_settings: bool,
    dark_mode: bool,
    app_update: UpdateState,
    ytdlp_update: UpdateState,
    cancel_flag: Arc<AtomicBool>,
    paste_watcher: crate::windows::paste_watcher::PasteWatcher,
    rx: mpsc::Receiver<AppMessage>,
    tx: mpsc::Sender<AppMessage>,
}

impl YtDownloaderApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let (tx, rx) = mpsc::channel(32);
        Self {
            url: String::new(),
            status: AppStatus::Idle,
            download: DownloadState::default(),
            metadata: None,
            thumbnail_texture: None,
            thumbnail_bytes: None,
            thumb_saved_to: None,
            show_playlist: false,
            options: DownloadOptions::default(),
            show_settings: false,
            dark_mode: true,
            app_update: UpdateState::default(),
            ytdlp_update: UpdateState::default(),
            cancel_flag: Arc::new(AtomicBool::new(false)),
            paste_watcher: Default::default(),
            rx,
            tx,
        }
    }

    pub fn set_output_dir(&mut self, dir: String) {
        self.options.output_dir = dir;
    }

    pub fn set_initial_url(&mut self, url: String) {
        self.url = url;
    }

    /// Best available URL for the current item (canonical watch URL if we can
    /// derive an id, otherwise the raw input URL).
    fn current_link(&self) -> String {
        if let Some(meta) = &self.metadata {
            if let Some(id) = &meta.id {
                return util::watch_url(id);
            }
        }
        if let Some(id) = util::extract_youtube_id(&self.url) {
            return util::watch_url(&id);
        }
        self.url.clone()
    }

    fn trigger_fetch(&mut self, ctx: egui::Context) {
        if !util::is_valid_youtube_url(&self.url) {
            self.status = AppStatus::Error("Please enter a valid YouTube link.".to_string());
            return;
        }

        self.status = AppStatus::Fetching;
        self.metadata = None;
        self.thumbnail_texture = None;
        self.thumbnail_bytes = None;
        self.thumb_saved_to = None;
        self.show_playlist = false;

        let tx = self.tx.clone();
        let url = self.url.clone();
        let ctx_clone = ctx.clone();

        // Fast-path for thumbnail (single video): build the CDN URL straight
        // from the id and fetch it without waiting for yt-dlp metadata.
        if let Some(vid) = util::extract_youtube_id(&url) {
            spawn_thumbnail_fetch(tx.clone(), ctx.clone(), util::thumbnail_url(&vid));
        }

        tokio::spawn(async move {
            match fetch_metadata(&url).await {
                Ok(meta) => {
                    let _ = tx.send(AppMessage::MetadataFetched(meta)).await;
                }
                Err(e) => {
                    let _ = tx.send(AppMessage::FetchError(e.to_string())).await;
                }
            }
            ctx_clone.request_repaint();
        });
    }

    /// Fetch a thumbnail for a playlist (from meta.thumbnail or first entry id).
    fn fetch_playlist_thumbnail(&self, ctx: &egui::Context, meta: &VideoMetadata) {
        let direct = meta.thumbnail.clone();
        let first_id = meta
            .entries
            .as_ref()
            .and_then(|e| e.first())
            .map(|e| e.id.clone());
        let thumb_url = direct.or_else(|| first_id.map(|id| util::thumbnail_url(&id)));
        let Some(thumb_url) = thumb_url else { return };
        spawn_thumbnail_fetch(self.tx.clone(), ctx.clone(), thumb_url);
    }

    fn save_thumbnail(&mut self) {
        let Some(bytes) = &self.thumbnail_bytes else { return };
        let title = self
            .metadata
            .as_ref()
            .map(|m| m.title.clone())
            .unwrap_or_else(|| "thumbnail".to_string());
        let path =
            util::thumbnail_save_path(&self.options.output_dir, &title, |p| std::path::Path::new(p).exists());
        if std::fs::write(&path, bytes).is_ok() {
            self.thumb_saved_to = Some(path);
        }
    }

    fn start_download_task(&mut self, ctx: &egui::Context) {
        self.status = AppStatus::Downloading;
        self.download = DownloadState {
            percent: 0.0,
            status: "Starting...".to_string(),
            ..Default::default()
        };
        self.cancel_flag.store(false, Ordering::Relaxed);
        let tx = self.tx.clone();
        let url = self.url.clone();
        let options = self.options.clone();
        let ctx_clone = ctx.clone();
        let cancel_flag = self.cancel_flag.clone();

        tokio::spawn(async move {
            let (progress_tx, mut progress_rx) = mpsc::channel(32);

            let tx_clone = tx.clone();
            let ctx_clone2 = ctx_clone.clone();
            tokio::spawn(async move {
                while let Some(prog) = progress_rx.recv().await {
                    let _ = tx_clone.send(AppMessage::DownloadProgress(prog)).await;
                    ctx_clone2.request_repaint();
                }
            });

            match start_download(url, options, progress_tx, cancel_flag).await {
                Ok(_) => {
                    let _ = tx.send(AppMessage::DownloadComplete).await;
                }
                Err(e) => {
                    let _ = tx.send(AppMessage::DownloadError(e.to_string())).await;
                }
            }
            ctx_clone.request_repaint();
        });
    }
}

/// Fetch a thumbnail off the UI thread, decode it to an egui-ready image, and
/// post both the texture data and the raw bytes back to the app. Shared by the
/// single-video fast path and the playlist path so the decode logic lives once.
fn spawn_thumbnail_fetch(tx: mpsc::Sender<AppMessage>, ctx: egui::Context, url: String) {
    tokio::spawn(async move {
        let Ok(bytes) = crate::core::metadata::fetch_thumbnail(&url).await else {
            return;
        };
        let Ok(img) = image::load_from_memory(&bytes) else {
            return;
        };
        let size = [img.width() as _, img.height() as _];
        let rgba = img.to_rgba8();
        let color_image = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_flat_samples().as_slice());
        let _ = tx.send(AppMessage::ThumbnailFetched(color_image, bytes)).await;
        ctx.request_repaint();
    });
}

/// A small pill-style chip used to show secondary metadata.
fn chip(ui: &mut egui::Ui, text: &str, pal: &theme::Palette) {
    egui::Frame::none()
        .fill(pal.surface_hover)
        .rounding(egui::Rounding::same(theme::RADIUS_CTRL))
        .inner_margin(egui::Margin::symmetric(theme::SP_8, 3.0))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).size(12.0).color(pal.text_sec));
        });
}

/// A small uppercase tag (VIDEO / PLAYLIST) — solid pill, white text.
fn tag(ui: &mut egui::Ui, text: &str, color: egui::Color32) {
    egui::Frame::none()
        .fill(color)
        .rounding(egui::Rounding::same(5.0))
        .inner_margin(egui::Margin::symmetric(7.0, 2.0))
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new(text)
                    .size(10.0)
                    .strong()
                    .color(egui::Color32::WHITE),
            );
        });
}

/// A single playlist entry row: index badge, title, duration on the right.
/// The whole row is clickable and highlights on hover.
fn playlist_row(ui: &mut egui::Ui, idx: usize, entry: &PlaylistEntry, pal: &theme::Palette) {
    let entry_link = entry
        .url
        .clone()
        .unwrap_or_else(|| util::watch_url(&entry.id));

    let resp = egui::Frame::none()
        .inner_margin(egui::Margin::symmetric(theme::SP_8, 5.0))
        .rounding(egui::Rounding::same(6.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.set_width(ui.available_width());
                // Index badge.
                ui.label(
                    egui::RichText::new(format!("{:>2}", idx + 1))
                        .size(11.0)
                        .monospace()
                        .color(pal.text_sec),
                );
                ui.add_space(2.0);
                // Title (clipped).
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(util::clamp_title(&entry.title, 44))
                            .size(12.0)
                            .color(pal.text),
                    )
                    .truncate(true),
                );
                // Duration, right-aligned.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(d) = entry.duration {
                        egui::Frame::none()
                            .fill(pal.bg)
                            .rounding(egui::Rounding::same(4.0))
                            .inner_margin(egui::Margin::symmetric(5.0, 1.0))
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new(util::format_duration(d))
                                        .size(10.0)
                                        .color(pal.text_sec),
                                );
                            });
                    }
                });
            });
        })
        .response
        .interact(egui::Sense::click());

    if resp.hovered() {
        ui.painter().rect_filled(
            resp.rect,
            egui::Rounding::same(6.0),
            pal.surface_hover,
        );
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        let _ = open::that(&entry_link);
    }
}

/// An iOS-style on/off toggle switch bound to a bool.
fn toggle_switch(ui: &mut egui::Ui, on: &mut bool, pal: &theme::Palette) -> egui::Response {
    let size = egui::vec2(38.0, 20.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, egui::Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }

    let how_on = ui.ctx().animate_bool(resp.id, *on);
    let track = if *on {
        pal.accent
    } else {
        pal.surface_hover
    };
    let radius = rect.height() / 2.0;
    ui.painter()
        .rect_filled(rect, egui::Rounding::same(radius), track);
    if !*on {
        ui.painter().rect_stroke(
            rect,
            egui::Rounding::same(radius),
            egui::Stroke::new(1.0, pal.border),
        );
    }
    let knob_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
    ui.painter().circle_filled(
        egui::pos2(knob_x, rect.center().y),
        radius - 3.0,
        egui::Color32::WHITE,
    );
    resp
}

/// Fixed logical size of the window — must match main.rs constants.
const WIN_W: f32 = 480.0;
const WIN_H: f32 = 780.0;

impl eframe::App for YtDownloaderApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Poll the OS-level Ctrl+V watcher on a steady cadence even when the
        // window is otherwise idle. egui only calls `update()` when it decides
        // to repaint, so without this the layout-independent paste shortcut
        // (the only path that works on non-Latin layouts like Russian) would
        // never be sampled while the app sits focused and waiting.
        ctx.request_repaint_after(std::time::Duration::from_millis(60));

        // Enforce fixed size every frame so the OS can't sneak a resize in.
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(WIN_W, WIN_H)));
        ctx.send_viewport_cmd(egui::ViewportCommand::MaxInnerSize(egui::vec2(WIN_W, WIN_H)));
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(WIN_W, WIN_H)));

        let pal = theme::palette(self.dark_mode);

        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                AppMessage::MetadataFetched(meta) => {
                    // For playlists we have no fast-path thumbnail yet: fetch one.
                    let is_playlist = meta.entries.as_ref().map_or(false, |e| !e.is_empty());
                    if is_playlist && self.thumbnail_texture.is_none() {
                        self.fetch_playlist_thumbnail(ctx, &meta);
                    }
                    self.metadata = Some(meta);
                    self.status = AppStatus::Ready;
                }
                AppMessage::FetchError(err) => {
                    self.status = AppStatus::Error(err);
                }
                AppMessage::ThumbnailFetched(color_image, bytes) => {
                    self.thumbnail_texture = Some(ctx.load_texture(
                        "thumbnail",
                        color_image,
                        egui::TextureOptions::LINEAR,
                    ));
                    self.thumbnail_bytes = Some(bytes);
                }
                AppMessage::DownloadProgress(prog) => {
                    self.download = DownloadState {
                        percent: prog.percent,
                        status: prog.status,
                        speed: prog.speed,
                        eta: prog.eta,
                        size: prog.size_str,
                    };
                    self.status = AppStatus::Downloading;
                }
                AppMessage::DownloadComplete => {
                    self.status = AppStatus::Done;
                }
                AppMessage::DownloadError(err) => {
                    if err.contains("cancelled") {
                        self.status = if self.metadata.is_some() {
                            AppStatus::Ready
                        } else {
                            AppStatus::Idle
                        };
                    } else {
                        self.status = AppStatus::Error(err);
                    }
                }
                AppMessage::AppUpdateChecked(result) => {
                    self.app_update = match result {
                        Ok(Some(version)) => UpdateState::Available(version),
                        Ok(None) => UpdateState::UpToDate,
                        Err(e) => UpdateState::Error(e),
                    };
                }
                AppMessage::YtDlpUpdated(result) => {
                    self.ytdlp_update = match result {
                        Ok(()) => UpdateState::UpToDate,
                        Err(e) => UpdateState::Error(e),
                    };
                }
            }
        }

        let mut pasted_url = None;
        let mut escape_pressed = false;
        let mut try_paste = false;

        ctx.input(|i| {
            if i.key_pressed(egui::Key::Escape) {
                escape_pressed = true;
            }
            for event in &i.events {
                // egui emits `Event::Paste` for Ctrl+V on Latin layouts.
                if let egui::Event::Paste(text) = event {
                    let text = text.trim();
                    if util::is_valid_youtube_url(text) {
                        pasted_url = Some(text.to_string());
                    }
                }
            }
        });

        // Layout-independent fallback: egui-winit drops the key event entirely
        // when the logical key is non-Latin (e.g. Cyrillic "м" on a RU layout),
        // so Ctrl+V never reaches egui. Poll the physical key at the OS level,
        // but only while our window is focused so we never hijack a paste meant
        // for another application.
        let focused = ctx.input(|i| i.focused);
        if focused && self.paste_watcher.just_triggered() {
            try_paste = true;
        }

        if try_paste {
            // `read_clipboard` already trims, so no extra normalization needed.
            if let Some(text) = read_clipboard() {
                if util::is_valid_youtube_url(&text) && self.url != text {
                    pasted_url = Some(text);
                }
            }
        }

        if escape_pressed {
            if self.show_settings {
                self.show_settings = false;
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }

        if let Some(url) = pasted_url {
            if !matches!(self.status, AppStatus::Fetching) {
                self.url = url;
                self.trigger_fetch(ctx.clone());
            }
        }

        if self.show_settings {
            self.draw_settings(ctx, &pal);
        }

        self.draw_top_bar(ctx, &pal);

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(pal.bg)
                    .inner_margin(egui::Margin::same(theme::SP_16)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    self.draw_url_bar(ui, ctx, &pal);
                    ui.add_space(theme::SP_16);

                    match &self.status {
                        AppStatus::Idle => self.draw_idle(ui, &pal),
                        AppStatus::Fetching => self.draw_fetching(ui),
                        AppStatus::Ready => self.draw_ready(ui, ctx, &pal),
                        AppStatus::Downloading => self.draw_downloading(ui, ctx, &pal),
                        AppStatus::Done => self.draw_done(ui, &pal),
                        AppStatus::Error(_) => self.draw_error(ui, &pal),
                    }
                });
            });
    }
}

impl YtDownloaderApp {
    fn draw_top_bar(&mut self, ctx: &egui::Context, pal: &theme::Palette) {
        egui::TopBottomPanel::top("top_panel")
            .frame(
                egui::Frame::none()
                    .fill(pal.surface)
                    .inner_margin(egui::Margin::symmetric(theme::SP_16, 10.0))
                    .stroke(egui::Stroke::new(1.0, pal.border)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    // Logo mark
                    ui.label(egui::RichText::new("▶").size(18.0).color(pal.accent));
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new("Rubix").strong().size(18.0).color(pal.text));
                    ui.label(
                        egui::RichText::new(env!("CARGO_PKG_VERSION"))
                            .size(11.0)
                            .color(pal.text_sec),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let settings_btn = egui::Button::new(
                            egui::RichText::new("⛭").size(17.0).color(
                                if self.show_settings { pal.accent } else { pal.text_sec },
                            ),
                        )
                        .fill(egui::Color32::TRANSPARENT)
                        .stroke(egui::Stroke::NONE);

                        if ui
                            .add(settings_btn)
                            .on_hover_text("Settings  (Esc to close)")
                            .clicked()
                        {
                            self.show_settings = !self.show_settings;
                        }
                    });
                });
            });
    }

    fn draw_url_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, pal: &theme::Palette) {
        let is_fetching = matches!(self.status, AppStatus::Fetching);
        let is_downloading = matches!(self.status, AppStatus::Downloading);

        ui.horizontal(|ui| {
            let btns_w = 150.0;
            let resp = ui.add_enabled(
                !is_downloading,
                egui::TextEdit::singleline(&mut self.url)
                    .hint_text("Paste a YouTube link…")
                    .desired_width(ui.available_width() - btns_w)
                    .margin(egui::vec2(theme::SP_12, theme::SP_8)),
            );
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

            if ui
                .add_enabled(!is_downloading, egui::Button::new("Paste"))
                .on_hover_text("Paste a YouTube link from the clipboard")
                .clicked()
            {
                if let Some(text) = read_clipboard() {
                    if util::is_valid_youtube_url(&text) {
                        self.url = text;
                    } else {
                        self.status = AppStatus::Error(
                            "Clipboard does not contain a valid YouTube link.".to_string(),
                        );
                    }
                }
            }

            let find = ui
                .add_enabled(
                    !is_fetching && !is_downloading,
                    egui::Button::new(egui::RichText::new("Find").color(pal.on_accent)).fill(pal.accent),
                )
                .on_hover_text("Fetch video info");

            if (find.clicked() || enter) && !self.url.is_empty() {
                self.trigger_fetch(ctx.clone());
            }
        });
    }

    fn draw_idle(&self, ui: &mut egui::Ui, pal: &theme::Palette) {
        ui.add_space(48.0);
        ui.vertical_centered(|ui| {
            // Hero icon in a subtle circle
            egui::Frame::none()
                .fill(pal.surface)
                .rounding(egui::Rounding::same(40.0))
                .inner_margin(egui::Margin::same(20.0))
                .stroke(egui::Stroke::new(1.0, pal.border))
                .show(ui, |ui| {
                    ui.label(egui::RichText::new("▶").size(40.0).color(pal.accent));
                });

            ui.add_space(theme::SP_16);
            ui.label(
                egui::RichText::new("Ready to download")
                    .size(18.0)
                    .strong()
                    .color(pal.text),
            );
            ui.add_space(theme::SP_4);
            ui.label(
                egui::RichText::new("Paste a YouTube video or playlist link above")
                    .size(13.0)
                    .color(pal.text_sec),
            );

            ui.add_space(theme::SP_24);

            // Shortcut hints
            let hints = [
                ("Ctrl+V", "Auto-paste & fetch"),
                ("Paste", "Paste without fetching"),
                ("Enter", "Fetch after typing"),
            ];
            for (key, desc) in hints {
                ui.horizontal(|ui| {
                    // key badge
                    egui::Frame::none()
                        .fill(pal.surface_hover)
                        .rounding(egui::Rounding::same(5.0))
                        .inner_margin(egui::Margin::symmetric(theme::SP_8, 3.0))
                        .stroke(egui::Stroke::new(1.0, pal.border))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(key)
                                    .size(11.0)
                                    .strong()
                                    .color(pal.text),
                            );
                        });
                    ui.label(egui::RichText::new(desc).size(12.0).color(pal.text_sec));
                });
            }
        });
    }

    fn draw_fetching(&self, ui: &mut egui::Ui) {
        ui.add_space(80.0);
        ui.vertical_centered(|ui| {
            ui.spinner();
            ui.add_space(theme::SP_12);
            ui.label(egui::RichText::new("Fetching metadata…").size(15.0));
            ui.add_space(theme::SP_4);
            let short = util::clamp_title(&self.url, 48);
            ui.label(egui::RichText::new(short).size(11.0).color(
                egui::Color32::from_rgb(155, 154, 151),
            ));
        });
    }

    fn draw_ready(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, pal: &theme::Palette) {
        let Some(meta) = self.metadata.clone() else {
            return;
        };
        let is_playlist = meta.entries.as_ref().map_or(false, |e| !e.is_empty());
        let link = self.current_link();
        let full_width = ui.available_width();

        // ── Hero / info card ──────────────────────────────────────────
        theme::card_frame(pal).show(ui, |ui| {
            ui.set_width(full_width - 2.0 * theme::SP_16);

            // Compact thumbnail (clickable -> downloads the preview image).
            let thumb_w = ui.available_width();
            let thumb_h = thumb_w * 9.0 / 16.0;
            let (rect, resp) =
                ui.allocate_exact_size(egui::vec2(thumb_w, thumb_h), egui::Sense::click());

            if let Some(texture) = &self.thumbnail_texture {
                egui::Image::new(texture)
                    .fit_to_exact_size(egui::vec2(thumb_w, thumb_h))
                    .rounding(theme::RADIUS_CTRL)
                    .paint_at(ui, rect);

                let hovered = resp.hovered();
                // Hover overlay with a "download preview" hint.
                if hovered {
                    ui.painter().rect_filled(
                        rect,
                        egui::Rounding::same(theme::RADIUS_CTRL),
                        egui::Color32::from_black_alpha(110),
                    );
                    let label = if self.thumb_saved_to.is_some() {
                        "✓  Saved — click to open"
                    } else {
                        "⬇  Click to save preview"
                    };
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        label,
                        egui::FontId::proportional(14.0),
                        egui::Color32::WHITE,
                    );
                }
                // Small badge bottom-right when already saved.
                if self.thumb_saved_to.is_some() && !hovered {
                    let badge = egui::Rect::from_min_size(
                        rect.right_bottom() - egui::vec2(70.0, 24.0),
                        egui::vec2(62.0, 18.0),
                    );
                    ui.painter().rect_filled(
                        badge,
                        egui::Rounding::same(4.0),
                        theme::SUCCESS,
                    );
                    ui.painter().text(
                        badge.center(),
                        egui::Align2::CENTER_CENTER,
                        "Saved ✓",
                        egui::FontId::proportional(10.0),
                        egui::Color32::WHITE,
                    );
                }

                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    // First click saves; subsequent clicks open the saved file.
                    if let Some(saved) = self.thumb_saved_to.clone() {
                        let _ = open::that(saved);
                    } else {
                        self.save_thumbnail();
                    }
                }
                resp.on_hover_text("Click to save the preview image");
            } else {
                ui.painter().rect_filled(
                    rect,
                    egui::Rounding::same(theme::RADIUS_CTRL),
                    pal.surface_hover,
                );
                ui.put(rect, egui::Spinner::new());
            }

            ui.add_space(theme::SP_8);

            // Tag inline with the title to save vertical space.
            ui.horizontal_top(|ui| {
                if is_playlist {
                    tag(ui, "PLAYLIST", pal.accent);
                } else {
                    tag(ui, "VIDEO", pal.success);
                }
                ui.add_space(2.0);
                let title_resp = ui.add(
                    egui::Label::new(
                        egui::RichText::new(&meta.title)
                            .size(15.0)
                            .strong()
                            .color(pal.accent),
                    )
                    .wrap(true)
                    .sense(egui::Sense::click()),
                );
                if title_resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(link.clone())
                    .clicked()
                {
                    let _ = open::that(&link);
                }
            });

            ui.add_space(theme::SP_4);
            ui.horizontal_wrapped(|ui| {
                if let Some(uploader) = &meta.uploader {
                    chip(ui, uploader, pal);
                }
                if is_playlist {
                    let n = meta.entries.as_ref().map(|e| e.len()).unwrap_or(0);
                    chip(ui, &format!("{} videos", n), pal);
                }
                if let Some(duration) = meta.duration {
                    chip(ui, &util::format_duration(duration), pal);
                }
            });

            // Playlist contents (collapsible, scrollable, each entry clickable).
            if is_playlist {
                ui.add_space(theme::SP_8);
                let label = if self.show_playlist {
                    "▾  Hide videos"
                } else {
                    "▸  Show videos"
                };
                if ui.selectable_label(false, label).clicked() {
                    self.show_playlist = !self.show_playlist;
                }
                if self.show_playlist {
                    if let Some(entries) = &meta.entries {
                        egui::ScrollArea::vertical()
                            .max_height(150.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                for (i, entry) in entries.iter().enumerate() {
                                    playlist_row(ui, i, entry, pal);
                                }
                            });
                    }
                }
            }
        });

        ui.add_space(theme::SP_8);

        // ── Options card ──────────────────────────────────────────────
        theme::card_frame(pal).show(ui, |ui| {
            ui.set_width(full_width - 2.0 * theme::SP_16);

            ui.label(theme::section_label("Mode", pal));
            ui.add_space(theme::SP_4);
            ui.horizontal_wrapped(|ui| {
                ui.radio_value(
                    &mut self.options.mode,
                    DownloadMode::VideoAndAudio,
                    "Video + Audio",
                );
                ui.radio_value(&mut self.options.mode, DownloadMode::AudioOnly, "Audio only");
                ui.radio_value(&mut self.options.mode, DownloadMode::VideoOnly, "Video only");
            });

            ui.add_space(theme::SP_8);
            ui.label(theme::section_label("Quality & Format", pal));
            ui.add_space(theme::SP_4);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = theme::SP_8;

                if self.options.mode != DownloadMode::AudioOnly {
                    egui::ComboBox::from_id_source("video_quality")
                        .selected_text(format!("📺 {}", util::pretty_video(&self.options.video_quality)))
                        .width(104.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.options.video_quality, "best".into(), "Best");
                            ui.selectable_value(&mut self.options.video_quality, "2160".into(), "2160p");
                            ui.selectable_value(&mut self.options.video_quality, "1440".into(), "1440p");
                            ui.selectable_value(&mut self.options.video_quality, "1080".into(), "1080p");
                            ui.selectable_value(&mut self.options.video_quality, "720".into(), "720p");
                        });
                }

                if self.options.mode != DownloadMode::VideoOnly {
                    egui::ComboBox::from_id_source("audio_quality")
                        .selected_text(format!("🎵 {}", util::pretty_audio(&self.options.audio_quality)))
                        .width(116.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.options.audio_quality, "best".into(), "Best");
                            ui.selectable_value(&mut self.options.audio_quality, "320K".into(), "320 kbps");
                            ui.selectable_value(&mut self.options.audio_quality, "192K".into(), "192 kbps");
                            ui.selectable_value(&mut self.options.audio_quality, "128K".into(), "128 kbps");
                        });
                }

                egui::ComboBox::from_id_source("format")
                    .selected_text(format!("📦 {}", self.options.format))
                    .width(86.0)
                    .show_ui(ui, |ui| {
                        if self.options.mode == DownloadMode::AudioOnly {
                            ui.selectable_value(&mut self.options.format, "mp3".into(), "mp3");
                            ui.selectable_value(&mut self.options.format, "m4a".into(), "m4a");
                            ui.selectable_value(&mut self.options.format, "wav".into(), "wav");
                        } else {
                            ui.selectable_value(&mut self.options.format, "mp4".into(), "mp4");
                            ui.selectable_value(&mut self.options.format, "mkv".into(), "mkv");
                            ui.selectable_value(&mut self.options.format, "webm".into(), "webm");
                        }
                    });

                // Subtitles toggle, pushed to the right of the quality/format row.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    toggle_switch(ui, &mut self.options.download_subtitles, pal);
                    ui.label(egui::RichText::new("Sub").size(13.0).color(pal.text))
                        .on_hover_text("Download subtitles: fetch and embed all available subtitle tracks");
                });
            });

            ui.add_space(theme::SP_8);
            ui.label(theme::section_label("Save to", pal));
            ui.add_space(theme::SP_4);
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.options.output_dir)
                        .desired_width(ui.available_width() - 86.0)
                        .margin(egui::vec2(theme::SP_8, 6.0)),
                );
                if ui.button("Browse…").clicked() {
                    if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                        self.options.output_dir = folder.to_string_lossy().to_string();
                    }
                }
            });
        });

        ui.add_space(theme::SP_12);
        ui.vertical_centered(|ui| {
            let btn = ui
                .add_sized(
                    [ui.available_width().min(260.0), 44.0],
                    egui::Button::new(egui::RichText::new("⬇  Download").size(17.0).strong().color(pal.on_accent))
                        .fill(pal.accent),
                )
                .on_hover_text("Start downloading with the selected options");
            if btn.clicked() {
                self.start_download_task(ctx);
            }
        });
        ui.add_space(theme::SP_8);
    }

    fn draw_downloading(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, pal: &theme::Palette) {
        let d = self.download.clone();
        let indeterminate = d.percent <= 0.0;
        let mut cancel_requested = false;
        let full_width = ui.available_width();

        ui.add_space(theme::SP_24);
        theme::card_frame(pal).show(ui, |ui| {
            ui.set_width(full_width - 2.0 * theme::SP_16);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.add_space(theme::SP_4);
                ui.label(
                    egui::RichText::new(util::capitalize(&d.status))
                        .size(15.0)
                        .strong()
                        .color(pal.text),
                );
            });
            ui.add_space(theme::SP_12);

            let bar = if indeterminate {
                egui::ProgressBar::new(0.0)
                    .animate(true)
                    .desired_width(ui.available_width())
                    .rounding(theme::RADIUS_CTRL)
                    .fill(pal.accent)
                    .text("Preparing…")
            } else {
                egui::ProgressBar::new(d.percent / 100.0)
                    .desired_width(ui.available_width())
                    .rounding(theme::RADIUS_CTRL)
                    .fill(pal.accent)
                    .text(format!("{:.1}%", d.percent))
            };
            ui.add(bar);
            ctx.request_repaint();

            if !indeterminate && (!d.speed.is_empty() || !d.eta.is_empty() || !d.size.is_empty()) {
                ui.add_space(theme::SP_12);
                ui.horizontal_wrapped(|ui| {
                    if !d.speed.is_empty() {
                        stat(ui, "Speed", &d.speed, pal);
                    }
                    if !d.eta.is_empty() {
                        stat(ui, "ETA", &d.eta, pal);
                    }
                    if !d.size.is_empty() {
                        stat(ui, "Size", &d.size, pal);
                    }
                });
            }
        });

        ui.add_space(theme::SP_16);
        ui.vertical_centered(|ui| {
            if ui
                .add_sized(
                    [130.0, 36.0],
                    egui::Button::new(egui::RichText::new("Cancel").color(theme::DANGER)),
                )
                .on_hover_text("Stop the current download")
                .clicked()
            {
                cancel_requested = true;
            }
        });

        if cancel_requested {
            self.cancel_flag.store(true, Ordering::Relaxed);
            self.download.status = "Cancelling…".to_string();
        }
    }

    fn draw_done(&mut self, ui: &mut egui::Ui, pal: &theme::Palette) {
        ui.add_space(theme::SP_24);
        ui.vertical_centered(|ui| {
            ui.label(egui::RichText::new("✔").size(48.0).color(theme::SUCCESS));
            ui.add_space(theme::SP_8);
            ui.label(
                egui::RichText::new("Download complete!")
                    .size(18.0)
                    .strong()
                    .color(pal.text),
            );
            ui.add_space(theme::SP_16);
            if ui
                .add_sized(
                    [220.0, 44.0],
                    egui::Button::new(egui::RichText::new("📂  Open Folder").size(16.0).strong().color(pal.on_accent))
                        .fill(pal.accent),
                )
                .on_hover_text("Open the output folder")
                .clicked()
            {
                let _ = open::that(&self.options.output_dir);
            }
            ui.add_space(theme::SP_8);
            if ui.button("Download another").clicked() {
                self.status = AppStatus::Idle;
                self.url.clear();
                self.metadata = None;
                self.thumbnail_texture = None;
                self.thumbnail_bytes = None;
                self.thumb_saved_to = None;
            }
        });
    }

    fn draw_error(&mut self, ui: &mut egui::Ui, pal: &theme::Palette) {
        let err = if let AppStatus::Error(e) = &self.status {
            e.clone()
        } else {
            String::new()
        };
        ui.add_space(theme::SP_24);
        ui.vertical_centered(|ui| {
            ui.label(egui::RichText::new("⚠").size(44.0).color(theme::DANGER));
            ui.add_space(theme::SP_8);
            ui.label(
                egui::RichText::new("Something went wrong")
                    .size(18.0)
                    .strong()
                    .color(pal.text),
            );
            ui.add_space(theme::SP_8);
            ui.add(egui::Label::new(egui::RichText::new(&err).size(13.0).color(pal.text_sec)).wrap(true));
            ui.add_space(theme::SP_16);
            if ui
                .add_sized([160.0, 38.0], egui::Button::new(egui::RichText::new("Dismiss").strong()))
                .clicked()
            {
                self.status = if self.metadata.is_some() {
                    AppStatus::Ready
                } else {
                    AppStatus::Idle
                };
            }
        });
    }

    fn draw_settings(&mut self, ctx: &egui::Context, pal: &theme::Palette) {
        // Dimmed backdrop — click to close.
        egui::Area::new(egui::Id::new("settings_overlay"))
            .order(egui::Order::Middle)
            .fixed_pos(egui::Pos2::ZERO)
            .show(ctx, |ui| {
                let screen_rect = ctx.screen_rect();
                ui.painter()
                    .rect_filled(screen_rect, 0.0, egui::Color32::from_black_alpha(150));
                if ui
                    .allocate_response(screen_rect.size(), egui::Sense::click())
                    .clicked()
                {
                    self.show_settings = false;
                }
            });

        // Deferred actions (set inside the closure, run after it).
        let mut ytdlp_update_requested = false;
        let mut app_check_requested = false;
        let mut app_install_requested: Option<String> = None;

        let mut is_open = self.show_settings;
        let win_resp = egui::Window::new("  ⚙  Settings")
            .collapsible(false)
            .resizable(false)
            .fixed_size([400.0, 0.0]) // width fixed, height auto
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .open(&mut is_open)
            .show(ctx, |ui| {
                ui.add_space(theme::SP_4);

                // ── Appearance ────────────────────────────────────────
                settings_section(ui, "🎨  Appearance", pal);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Theme").size(13.0).color(pal.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let light_active = !self.dark_mode;
                        if ui
                            .add(theme_toggle_btn("☀  Light", light_active, pal))
                            .clicked()
                        {
                            self.dark_mode = false;
                            theme::apply_visuals(ctx, false);
                        }
                        ui.add_space(theme::SP_4);
                        let dark_active = self.dark_mode;
                        if ui
                            .add(theme_toggle_btn("🌙  Dark", dark_active, pal))
                            .clicked()
                        {
                            self.dark_mode = true;
                            theme::apply_visuals(ctx, true);
                        }
                    });
                });

                settings_divider(ui, pal);

                // ── Downloads ─────────────────────────────────────────
                settings_section(ui, "⬇  Downloads", pal);
                settings_checkbox(
                    ui,
                    &mut self.options.embed_metadata,
                    "Embed metadata",
                    "Write title, artist, and other tags into the file",
                    pal,
                );
                settings_checkbox(
                    ui,
                    &mut self.options.embed_thumbnail,
                    "Embed thumbnail",
                    "Use the video thumbnail as cover art",
                    pal,
                );

                settings_divider(ui, pal);

                // ── System ────────────────────────────────────────────
                settings_section(ui, "🖥  System", pal);
                #[cfg(windows)]
                {
                    let mut registered = crate::windows::context_menu::is_registered();
                    if settings_checkbox(
                        ui,
                        &mut registered,
                        "Windows context menu",
                        "Add \"Download with Rubix\" to the right-click menu",
                        pal,
                    )
                    .clicked()
                    {
                        if registered {
                            let _ = crate::windows::context_menu::register_context_menu();
                        } else {
                            let _ = crate::windows::context_menu::unregister_context_menu();
                        }
                    }
                }
                // yt-dlp updater (works: runs `yt-dlp -U` or downloads it).
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("yt-dlp").size(13.0).color(pal.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let busy = self.ytdlp_update == UpdateState::Working;
                        if busy {
                            ui.spinner();
                        } else if ui.button("Check for updates").clicked() {
                            ytdlp_update_requested = true;
                        }
                        match &self.ytdlp_update {
                            UpdateState::UpToDate => {
                                ui.label(egui::RichText::new("Done ✓").size(12.0).color(theme::SUCCESS));
                            }
                            UpdateState::Error(e) => {
                                ui.label(egui::RichText::new("Failed").size(12.0).color(theme::DANGER))
                                    .on_hover_text(e);
                            }
                            _ => {}
                        }
                    });
                });

                settings_divider(ui, pal);

                // ── App update ────────────────────────────────────────
                settings_section(ui, "🚀  App update", pal);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("Rubix v{}", env!("CARGO_PKG_VERSION")))
                            .size(13.0)
                            .color(pal.text),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        match self.app_update.clone() {
                            UpdateState::Checking | UpdateState::Working => {
                                ui.spinner();
                            }
                            UpdateState::Available(version) => {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new(format!("Install v{version}"))
                                                .color(pal.on_accent),
                                        )
                                        .fill(pal.accent),
                                    )
                                    .clicked()
                                {
                                    app_install_requested = Some(version);
                                }
                            }
                            _ => {
                                if ui.button("Check for updates").clicked() {
                                    app_check_requested = true;
                                }
                            }
                        }
                    });
                });
                match &self.app_update {
                    UpdateState::UpToDate => {
                        ui.label(
                            egui::RichText::new("You're on the latest version.")
                                .size(12.0)
                                .color(pal.text_sec),
                        );
                    }
                    UpdateState::Error(e) => {
                        ui.label(egui::RichText::new(e).size(12.0).color(theme::DANGER));
                    }
                    _ => {}
                }

                settings_divider(ui, pal);

                // ── About ─────────────────────────────────────────────
                settings_section(ui, "ℹ  About", pal);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Author").size(13.0).color(pal.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.hyperlink_to(
                            egui::RichText::new("adxptived").size(13.0),
                            "https://github.com/adxptived",
                        );
                    });
                });

                ui.add_space(theme::SP_4);
            });
        self.show_settings = is_open;

        // Keep the settings window strictly above the dimmed backdrop. Both
        // the overlay and the window live in Order::Middle, and repeatedly
        // toggling Settings can reshuffle same-order areas by focus recency,
        // which previously let the backdrop paint over the window and dim the
        // whole app. Pinning the window to the top of its layer every frame
        // makes the stacking deterministic regardless of click history.
        if let Some(win_resp) = win_resp {
            ctx.move_to_top(win_resp.response.layer_id);
        }

        // Execute requested update actions outside the UI closure.
        if ytdlp_update_requested {
            self.start_ytdlp_update(ctx);
        }
        if app_check_requested {
            self.start_app_update_check(ctx);
        }
        if let Some(version) = app_install_requested {
            self.start_app_install(ctx, version);
        }
    }

    fn start_app_update_check(&mut self, ctx: &egui::Context) {
        self.app_update = UpdateState::Checking;
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        tokio::spawn(async move {
            let result = crate::core::update::check_for_updates()
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(AppMessage::AppUpdateChecked(result)).await;
            ctx.request_repaint();
        });
    }

    fn start_app_install(&mut self, ctx: &egui::Context, version: String) {
        self.app_update = UpdateState::Working;
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        tokio::spawn(async move {
            // On success the process exits; only errors come back.
            if let Err(e) = crate::core::update::run_self_update(&version).await {
                let _ = tx.send(AppMessage::AppUpdateChecked(Err(e.to_string()))).await;
                ctx.request_repaint();
            }
        });
    }

    fn start_ytdlp_update(&mut self, ctx: &egui::Context) {
        self.ytdlp_update = UpdateState::Working;
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        tokio::spawn(async move {
            let result = crate::core::update::update_yt_dlp()
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(AppMessage::YtDlpUpdated(result)).await;
            ctx.request_repaint();
        });
    }
}

// ── Settings helpers ──────────────────────────────────────────────────────────

fn settings_section(ui: &mut egui::Ui, title: &str, pal: &theme::Palette) {
    ui.add_space(theme::SP_4);
    ui.label(
        egui::RichText::new(title)
            .size(11.0)
            .strong()
            .color(pal.text_sec),
    );
    ui.add_space(theme::SP_8);
}

fn settings_divider(ui: &mut egui::Ui, _pal: &theme::Palette) {
    ui.add_space(theme::SP_8);
    ui.add(egui::Separator::default().spacing(0.0));
    ui.add_space(theme::SP_8);
}

/// A row checkbox with label on the left and the actual checkbox on the right.
/// Returns the `Response` of the checkbox widget.
fn settings_checkbox<'a>(
    ui: &mut egui::Ui,
    value: &'a mut bool,
    label: &str,
    tooltip: &str,
    pal: &theme::Palette,
) -> egui::Response {
    let mut resp = ui.label(""); // placeholder, replaced below
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).size(13.0).color(pal.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            resp = ui.checkbox(value, "").on_hover_text(tooltip);
        });
    });
    resp
}

fn theme_toggle_btn<'a>(
    label: &'a str,
    active: bool,
    pal: &theme::Palette,
) -> egui::Button<'a> {
    if active {
        egui::Button::new(egui::RichText::new(label).size(12.0).color(pal.on_accent))
            .fill(pal.accent)
            .stroke(egui::Stroke::new(1.0, pal.accent))
    } else {
        egui::Button::new(egui::RichText::new(label).size(12.0).color(pal.text_sec))
            .fill(pal.surface_hover)
            .stroke(egui::Stroke::new(1.0, pal.border))
    }
}

// ── Download stat block ───────────────────────────────────────────────────────

/// A labeled stat block (label on top, value below).
fn stat(ui: &mut egui::Ui, label: &str, value: &str, pal: &theme::Palette) {
    ui.vertical(|ui| {
        ui.label(
            egui::RichText::new(label.to_uppercase())
                .size(10.0)
                .color(pal.text_sec),
        );
        ui.label(egui::RichText::new(value).size(14.0).strong().color(pal.text));
    });
    ui.add_space(theme::SP_24);
}
