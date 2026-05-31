use crate::clipboard::read_clipboard;
use crate::core::download::{start_download, ProgressUpdate};
use crate::core::metadata::{fetch_metadata, VideoMetadata};
use crate::ui::options::{DownloadMode, DownloadOptions};
use eframe::egui;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::mpsc;

/// Returns true if the given text looks like a valid YouTube URL.
fn is_valid_youtube_url(text: &str) -> bool {
    let u = text.trim().to_lowercase();
    u.starts_with("http") && (u.contains("youtube.com") || u.contains("youtu.be"))
}

#[derive(Default, PartialEq)]
pub enum AppStatus {
    #[default]
    Idle,
    Fetching,
    Ready,
    Downloading(f32, String),
    Done,
    Error(String),
}

pub enum AppMessage {
    MetadataFetched(VideoMetadata),
    FetchError(String),
    ThumbnailFetched(egui::ColorImage),
    DownloadProgress(ProgressUpdate),
    DownloadComplete,
    DownloadError(String),
}

pub struct YtDownloaderApp {
    url: String,
    status: AppStatus,
    metadata: Option<VideoMetadata>,
    thumbnail_texture: Option<egui::TextureHandle>,
    options: DownloadOptions,
    show_settings: bool,
    cancel_flag: Arc<AtomicBool>,
    rx: mpsc::Receiver<AppMessage>,
    tx: mpsc::Sender<AppMessage>,
}

fn extract_youtube_id(url: &str) -> Option<String> {
    let re = regex::Regex::new(r#"(?:youtube\.com/(?:[^/]+/.+/|(?:v|e(?:mbed)?)/|.*[?&]v=)|youtu\.be/)([^"&?/ ]{11})"#).ok()?;
    let caps = re.captures(url)?;
    Some(caps.get(1)?.as_str().to_string())
}

impl YtDownloaderApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let (tx, rx) = mpsc::channel(32);
        Self {
            url: String::new(),
            status: AppStatus::Idle,
            metadata: None,
            thumbnail_texture: None,
            options: DownloadOptions::default(),
            show_settings: false,
            cancel_flag: Arc::new(AtomicBool::new(false)),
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

    fn trigger_fetch(&mut self, ctx: egui::Context) {
        let u = self.url.trim().to_lowercase();
        if !u.starts_with("http") || (!u.contains("youtube.com") && !u.contains("youtu.be")) {
            self.status = AppStatus::Error("Please enter a valid YouTube link.".to_string());
            return;
        }

        self.status = AppStatus::Fetching;
        self.metadata = None;
        self.thumbnail_texture = None;

        let tx = self.tx.clone();
        let url = self.url.clone();
        let ctx_clone = ctx.clone();

        // Fast-path for thumbnail
        if let Some(vid) = extract_youtube_id(&url) {
            let tx_thumb = tx.clone();
            let ctx_thumb = ctx.clone();
            tokio::spawn(async move {
                let thumb_url = format!("https://i.ytimg.com/vi/{}/maxresdefault.jpg", vid);
                if let Ok(bytes) = crate::core::metadata::fetch_thumbnail(&thumb_url).await {
                    if let Ok(img) = image::load_from_memory(&bytes) {
                        let size = [img.width() as _, img.height() as _];
                        let image_buffer = img.to_rgba8();
                        let pixels = image_buffer.as_flat_samples();
                        let color_image = egui::ColorImage::from_rgba_unmultiplied(
                            size,
                            pixels.as_slice(),
                        );
                        let _ = tx_thumb.send(AppMessage::ThumbnailFetched(color_image)).await;
                        ctx_thumb.request_repaint();
                    }
                }
            });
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
}

fn format_duration(seconds: f64) -> String {
    let s = seconds as u64;
    let days = s / 86400;
    let hours = (s % 86400) / 3600;
    let mins = (s % 3600) / 60;
    let secs = s % 60;
    
    let mut parts = Vec::new();
    if days > 0 { parts.push(format!("{}d", days)); }
    if hours > 0 { parts.push(format!("{}h", hours)); }
    if mins > 0 { parts.push(format!("{}m", mins)); }
    if secs > 0 || parts.is_empty() { parts.push(format!("{}s", secs)); }
    
    parts.join(" ")
}

impl eframe::App for YtDownloaderApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Handle background messages
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                AppMessage::MetadataFetched(meta) => {
                    self.metadata = Some(meta);
                    self.status = AppStatus::Ready;
                }
                AppMessage::FetchError(err) => {
                    self.status = AppStatus::Error(err);
                }
                AppMessage::ThumbnailFetched(color_image) => {
                    self.thumbnail_texture = Some(ctx.load_texture(
                        "thumbnail",
                        color_image,
                        egui::TextureOptions::LINEAR,
                    ));
                }
                AppMessage::DownloadProgress(prog) => {
                    self.status = AppStatus::Downloading(prog.percent, prog.status);
                }
                AppMessage::DownloadComplete => {
                    self.status = AppStatus::Done;
                }
                AppMessage::DownloadError(err) => {
                    // A user-initiated cancellation is not a failure: go back to
                    // the Ready screen if we still have metadata, otherwise Idle.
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
                if let egui::Event::Paste(text) = event {
                    if is_valid_youtube_url(text) {
                        pasted_url = Some(text.trim().to_string());
                    }
                }
                // Only react to the actual paste shortcut (Ctrl/Cmd+V),
                // not to every modifier combination (Ctrl+C, Ctrl+A, ...).
                if let egui::Event::Key {
                    key: egui::Key::V,
                    pressed: true,
                    modifiers,
                    ..
                } = event
                {
                    if modifiers.command || modifiers.ctrl {
                        try_paste = true;
                    }
                }
            }
        });

        if try_paste {
            if let Some(text) = read_clipboard() {
                if is_valid_youtube_url(&text) && self.url != text.trim() {
                    pasted_url = Some(text.trim().to_string());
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
            egui::Area::new(egui::Id::new("settings_overlay"))
                .order(egui::Order::Middle)
                .fixed_pos(egui::Pos2::ZERO)
                .show(ctx, |ui| {
                    let screen_rect = ctx.screen_rect();
                    ui.painter().rect_filled(screen_rect, 0.0, egui::Color32::from_black_alpha(180));
                    
                    let response = ui.allocate_response(screen_rect.size(), egui::Sense::click());
                    if response.clicked() {
                        self.show_settings = false;
                    }
                });

            let mut is_open = self.show_settings;
            egui::Window::new("⚙ Settings")
                .collapsible(false)
                .resizable(false)
                .min_width(320.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut is_open)
                .show(ctx, |ui| {
                    ui.add_space(8.0);
                    
                    ui.heading("Appearance");
                    ui.horizontal(|ui| {
                        ui.label("Theme:");
                        egui::widgets::global_dark_light_mode_buttons(ui);
                    });
                    ui.add_space(12.0);

                    ui.heading("Download Preferences");
                    ui.checkbox(&mut self.options.embed_metadata, "Embed Metadata");
                    ui.checkbox(&mut self.options.download_subtitles, "Download Subtitles (All)");
                    ui.add_space(12.0);
                    
                    ui.heading("System");
                    #[cfg(windows)]
                    {
                        let mut registered = crate::windows::context_menu::is_registered();
                        if ui.checkbox(&mut registered, "Windows Context Menu").clicked() {
                            if registered {
                                let _ = crate::windows::context_menu::register_context_menu();
                            } else {
                                let _ = crate::windows::context_menu::unregister_context_menu();
                            }
                        }
                    }

                    ui.add_space(8.0);
                    ui.add_enabled(false, egui::Button::new("Update yt-dlp"))
                        .on_disabled_hover_text("Coming soon");
                    ui.add_space(12.0);

                    ui.separator();
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label("Author:");
                        ui.hyperlink_to("adxptived", "https://github.com/adxptived");
                    });
                });
            self.show_settings = is_open;
        }

        egui::TopBottomPanel::top("top_panel").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.heading(egui::RichText::new("Rubix").strong().size(20.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("⛭").on_hover_text("Settings").clicked() {
                        self.show_settings = !self.show_settings;
                    }
                });
            });
            ui.add_space(4.0);
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(8.0);

            // URL bar is rendered in EVERY state so the input never disappears.
            let is_fetching = matches!(self.status, AppStatus::Fetching);
            let is_downloading = matches!(self.status, AppStatus::Downloading(_, _));
            ui.horizontal(|ui| {
                ui.label("URL:");
                ui.add_enabled(
                    !is_downloading,
                    egui::TextEdit::singleline(&mut self.url)
                        .desired_width(ui.available_width() - 110.0)
                        .margin(egui::vec2(8.0, 6.0)),
                );

                if ui
                    .add_enabled(!is_downloading, egui::Button::new("Paste"))
                    .on_hover_text("Paste a YouTube link from the clipboard")
                    .clicked()
                {
                    if let Some(text) = read_clipboard() {
                        if is_valid_youtube_url(&text) {
                            self.url = text.trim().to_string();
                        } else {
                            self.status = AppStatus::Error(
                                "Clipboard does not contain a valid YouTube link.".to_string(),
                            );
                        }
                    }
                }

                if ui
                    .add_enabled(!is_fetching && !is_downloading, egui::Button::new("Find"))
                    .on_hover_text("Fetch video info")
                    .clicked()
                    && !self.url.is_empty()
                {
                    self.trigger_fetch(ctx.clone());
                }
            });

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(8.0);

            match &self.status {
                AppStatus::Idle => {
                    ui.centered_and_justified(|ui| {
                        ui.label(egui::RichText::new("Paste a link to start.").size(16.0).color(egui::Color32::GRAY));
                    });
                }
                AppStatus::Fetching => {
                    ui.centered_and_justified(|ui| {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(egui::RichText::new("Fetching metadata...").size(16.0));
                        });
                    });
                }
                AppStatus::Ready => {
                    if let Some(meta) = &self.metadata {
                        ui.horizontal(|ui| {
                            // Left side: Thumbnail
                            ui.allocate_ui(egui::vec2(240.0, 135.0), |ui| {
                                if let Some(texture) = &self.thumbnail_texture {
                                    ui.add(egui::Image::new(texture).max_width(240.0).rounding(8.0));
                                } else {
                                    ui.centered_and_justified(|ui| {
                                        ui.label(egui::RichText::new("Loading...").color(egui::Color32::GRAY));
                                    });
                                }
                            });
                            
                            ui.add_space(12.0);

                            // Right side: Metadata
                            ui.vertical(|ui| {
                                ui.heading(egui::RichText::new(&meta.title).size(16.0).strong());
                                ui.add_space(8.0);
                                if let Some(uploader) = &meta.uploader {
                                    ui.label(egui::RichText::new(format!("Channel: {}", uploader)).color(egui::Color32::GRAY));
                                }
                                if let Some(duration) = meta.duration {
                                    ui.label(egui::RichText::new(format!("Duration: {}", format_duration(duration))).color(egui::Color32::GRAY));
                                }
                            });
                        });

                        ui.add_space(12.0);
                        ui.separator();
                        ui.add_space(12.0);

                        ui.horizontal(|ui| {
                            ui.radio_value(
                                &mut self.options.mode,
                                DownloadMode::VideoAndAudio,
                                "Video + Audio",
                            );
                            ui.add_space(12.0);
                            ui.radio_value(
                                &mut self.options.mode,
                                DownloadMode::AudioOnly,
                                "Audio only",
                            );
                            ui.add_space(12.0);
                            ui.radio_value(
                                &mut self.options.mode,
                                DownloadMode::VideoOnly,
                                "Video only",
                            );
                        });
                        
                        ui.add_space(12.0);

                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 24.0;
                            
                            if self.options.mode != DownloadMode::AudioOnly {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new("Video Quality:").color(egui::Color32::GRAY))
                                        .on_hover_text("Maximum video resolution to download");
                                    egui::ComboBox::from_id_source("video_quality")
                                        .selected_text(&self.options.video_quality)
                                        .width(80.0)
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(&mut self.options.video_quality, "best".to_string(), "Best");
                                            ui.selectable_value(&mut self.options.video_quality, "2160".to_string(), "2160p");
                                            ui.selectable_value(&mut self.options.video_quality, "1440".to_string(), "1440p");
                                            ui.selectable_value(&mut self.options.video_quality, "1080".to_string(), "1080p");
                                            ui.selectable_value(&mut self.options.video_quality, "720".to_string(), "720p");
                                        });
                                });
                            }

                            if self.options.mode != DownloadMode::VideoOnly {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new("Audio Quality:").color(egui::Color32::GRAY))
                                        .on_hover_text("Target audio bitrate");
                                    egui::ComboBox::from_id_source("audio_quality")
                                        .selected_text(&self.options.audio_quality)
                                        .width(90.0)
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(&mut self.options.audio_quality, "best".to_string(), "Best");
                                            ui.selectable_value(&mut self.options.audio_quality, "320K".to_string(), "320 kbps");
                                            ui.selectable_value(&mut self.options.audio_quality, "192K".to_string(), "192 kbps");
                                            ui.selectable_value(&mut self.options.audio_quality, "128K".to_string(), "128 kbps");
                                        });
                                });
                            }

                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("Format:").color(egui::Color32::GRAY))
                                    .on_hover_text("Output container / file format");
                                egui::ComboBox::from_id_source("format")
                                    .selected_text(&self.options.format)
                                    .width(70.0)
                                    .show_ui(ui, |ui| {
                                        if self.options.mode == DownloadMode::AudioOnly {
                                            ui.selectable_value(&mut self.options.format, "mp3".to_string(), "mp3");
                                            ui.selectable_value(&mut self.options.format, "m4a".to_string(), "m4a");
                                            ui.selectable_value(&mut self.options.format, "wav".to_string(), "wav");
                                        } else {
                                            ui.selectable_value(&mut self.options.format, "mp4".to_string(), "mp4");
                                            ui.selectable_value(&mut self.options.format, "mkv".to_string(), "mkv");
                                            ui.selectable_value(&mut self.options.format, "webm".to_string(), "webm");
                                        }
                                    });
                            });
                        });

                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label("Output folder:");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.options.output_dir)
                                    .desired_width(ui.available_width() - 80.0)
                            );
                            if ui.button("Browse...").clicked() {
                                if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                    self.options.output_dir = folder.to_string_lossy().to_string();
                                }
                            }
                        });

                        ui.add_space(24.0);
                        ui.vertical_centered(|ui| {
                            let download_btn = ui.add_sized(
                                [200.0, 40.0],
                                egui::Button::new(egui::RichText::new("Download").size(18.0).strong())
                            ).on_hover_text("Start downloading with the selected options");
                            if download_btn.clicked() {
                                self.status = AppStatus::Downloading(0.0, "Starting...".to_string());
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
                        });
                        ui.add_space(20.0);
                    }
                }
                AppStatus::Downloading(percent, status) => {
                    let mut cancel_requested = false;
                    let indeterminate = *percent <= 0.0;
                    ui.vertical_centered(|ui| {
                        ui.add_space(24.0);
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.add_space(4.0);
                            ui.label(egui::RichText::new(status).size(15.0));
                        });
                        ui.add_space(12.0);

                        let bar = if indeterminate {
                            // Indeterminate: animated pulse so it never looks frozen at 0%.
                            egui::ProgressBar::new(0.0)
                                .animate(true)
                                .desired_width(320.0)
                                .text("Preparing...")
                        } else {
                            egui::ProgressBar::new(*percent / 100.0)
                                .desired_width(320.0)
                                .show_percentage()
                        };
                        ui.add(bar);
                        ctx.request_repaint(); // keep the pulse/percent animating

                        ui.add_space(16.0);
                        if ui
                            .add_sized([120.0, 32.0], egui::Button::new("Cancel"))
                            .on_hover_text("Stop the current download")
                            .clicked()
                        {
                            cancel_requested = true;
                        }
                    });
                    if cancel_requested {
                        self.cancel_flag.store(true, Ordering::Relaxed);
                        self.status = AppStatus::Downloading(*percent, "Cancelling...".to_string());
                    }
                }
                AppStatus::Done => {
                    ui.vertical_centered(|ui| {
                        ui.add_space(24.0);
                        ui.label(egui::RichText::new("\u{2714} Download complete!").size(18.0).strong());
                        ui.add_space(16.0);
                        // Primary CTA
                        if ui
                            .add_sized([200.0, 40.0], egui::Button::new(egui::RichText::new("Open Folder").size(16.0).strong()))
                            .on_hover_text("Open the output folder")
                            .clicked()
                        {
                            let _ = open::that(&self.options.output_dir);
                        }
                        ui.add_space(8.0);
                        // Secondary action
                        if ui.button("Back").clicked() {
                            self.status = AppStatus::Idle;
                            self.url.clear();
                            self.metadata = None;
                            self.thumbnail_texture = None;
                        }
                    });
                }
                AppStatus::Error(err) => {
                    let err = err.clone();
                    ui.vertical_centered(|ui| {
                        ui.add_space(24.0);
                        ui.label(egui::RichText::new("Something went wrong").size(18.0).strong());
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new(&err).color(egui::Color32::GRAY));
                        ui.add_space(16.0);
                        if ui
                            .add_sized([160.0, 36.0], egui::Button::new(egui::RichText::new("Retry").strong()))
                            .clicked()
                        {
                            self.status = AppStatus::Idle;
                        }
                    });
                }
            }
        });
    }
}
