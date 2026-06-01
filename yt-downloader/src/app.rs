use crate::clipboard::read_clipboard;
use crate::core::download::{start_download, ProgressUpdate};
use crate::core::metadata::{fetch_metadata, VideoMetadata};
use crate::theme::{self, Palette, SP_4, SP_8, SP_12, SP_16, SP_20, SP_24, RADIUS_CARD, RADIUS_CTRL, ACCENT};
use crate::ui::options::{DownloadMode, DownloadOptions};
use eframe::egui;
use tokio::sync::mpsc;

#[derive(Default, PartialEq, Clone)]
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
    pub url_input: String,
    pub active_url: String,
    status: AppStatus,
    metadata: Option<VideoMetadata>,
    thumbnail_texture: Option<egui::TextureHandle>,
    options: DownloadOptions,
    show_settings: bool,
    dark_mode: bool,
    rx: mpsc::Receiver<AppMessage>,
    tx: mpsc::Sender<AppMessage>,
}

fn extract_youtube_id(url: &str) -> Option<String> {
    let re = regex::Regex::new(r#"(?:youtube\.com/(?:[^/]+/.+/|(?:v|e(?:mbed)?)/|.*[?&]v=)|youtu\.be/)([^"&?/ ]{11})"#).ok()?;
    let caps = re.captures(url)?;
    Some(caps.get(1)?.as_str().to_string())
}

impl YtDownloaderApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let (tx, rx) = mpsc::channel(32);
        let dark_mode = cc.egui_ctx.style().visuals.dark_mode;
        Self {
            url_input: String::new(),
            active_url: String::new(),
            status: AppStatus::Idle,
            metadata: None,
            thumbnail_texture: None,
            options: DownloadOptions::default(),
            show_settings: false,
            dark_mode,
            rx,
            tx,
        }
    }

    pub fn set_output_dir(&mut self, dir: String) {
        self.options.output_dir = dir;
    }

    pub fn set_initial_url(&mut self, url: String) {
        self.url_input = url;
    }

    fn trigger_fetch(&mut self, ctx: egui::Context) {
        let u = self.active_url.trim().to_lowercase();
        if !u.starts_with("http") || (!u.contains("youtube.com") && !u.contains("youtu.be")) {
            self.status = AppStatus::Error("Please enter a valid YouTube link.".to_string());
            return;
        }

        self.status = AppStatus::Fetching;
        self.metadata = None;
        self.thumbnail_texture = None;

        let tx = self.tx.clone();
        let url = self.active_url.clone();
        let ctx_clone = ctx.clone();

        let thumb_urls: Vec<String> = if let Some(ref vid) = extract_youtube_id(&url) {
            vec![
                format!("https://i.ytimg.com/vi/{}/maxresdefault.jpg", vid),
                format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", vid),
                format!("https://i.ytimg.com/vi/{}/mqdefault.jpg", vid),
            ]
        } else {
            vec![]
        };

        let tx_thumb = tx.clone();
        let ctx_thumb = ctx.clone();
        tokio::spawn(async move {
            for thumb_url in thumb_urls {
                if let Ok(bytes) = crate::core::metadata::fetch_thumbnail(&thumb_url).await {
                    if let Ok(img) = image::load_from_memory(&bytes) {
                        if img.width() > 120 && img.height() > 90 {
                            let size = [img.width() as _, img.height() as _];
                            let image_buffer = img.to_rgba8();
                            let pixels = image_buffer.as_flat_samples();
                            let color_image = egui::ColorImage::from_rgba_unmultiplied(size, pixels.as_slice());
                            let _ = tx_thumb.send(AppMessage::ThumbnailFetched(color_image)).await;
                            ctx_thumb.request_repaint();
                            break;
                        }
                    }
                }
            }
        });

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

    fn palette(&self) -> Palette {
        theme::palette(self.dark_mode)
    }

    fn apply_theme(&self, ctx: &egui::Context) {
        let pal = self.palette();
        theme::apply_visuals(ctx, &pal);
    }
}

// ── UI Components ───────────────────────────────────────────────────────

fn toggle_switch(ui: &mut egui::Ui, value: &mut bool) -> egui::Response {
    let desired_size = egui::vec2(44.0, 24.0);
    let (resp, painter) = ui.allocate_painter(desired_size, egui::Sense::click());
    let rect = resp.rect;
    let is_on = *value;

    let bg = if is_on { ACCENT } else { ui.visuals().widgets.inactive.weak_bg_fill };
    let stroke = if is_on { ACCENT } else { ui.visuals().widgets.inactive.bg_stroke.color };

    painter.rect_filled(rect, egui::Rounding::same(12.0), bg);
    painter.rect_stroke(rect, egui::Rounding::same(12.0), egui::Stroke::new(1.5, stroke));

    let thumb_radius = 10.0;
    let thumb_x = if is_on {
        rect.right() - thumb_radius - 2.0
    } else {
        rect.left() + thumb_radius + 2.0
    };
    let thumb_center = egui::pos2(thumb_x, rect.center().y);
    let thumb_color = if is_on { egui::Color32::WHITE } else { ui.visuals().text_color() };

    painter.circle_filled(thumb_center, thumb_radius, thumb_color);

    if resp.clicked() {
        *value = !*value;
    }
    resp
}

fn primary_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new(egui::RichText::new(text).size(13.0).strong().color(egui::Color32::WHITE))
            .fill(ACCENT)
            .stroke(egui::Stroke::NONE)
            .corner_radius(egui::CornerRadius::same(RADIUS_CTRL))
            .min_size([80.0, 36.0]),
    )
}

fn secondary_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let stroke_color = ui.visuals().widgets.inactive.bg_stroke.color;
    ui.add(
        egui::Button::new(egui::RichText::new(text).size(13.0))
            .fill(egui::Color32::TRANSPARENT)
            .stroke(egui::Stroke::new(1.0, stroke_color))
            .corner_radius(egui::CornerRadius::same(RADIUS_CTRL))
            .min_size([80.0, 36.0]),
    )
}

fn ghost_button(ui: &mut egui::Ui, icon: &str) -> egui::Response {
    ui.add(
        egui::Button::new(egui::RichText::new(icon).size(16.0))
            .fill(egui::Color32::TRANSPARENT)
            .stroke(egui::Stroke::NONE)
            .corner_radius(egui::CornerRadius::same(6))
            .min_size([36.0, 36.0]),
    )
}

fn settings_row_label(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).size(13.0).color(ui.visuals().text_color()));
}

fn section_header(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text.to_uppercase())
            .size(11.0)
            .strong()
            .color(ui.visuals().weak_text_color()),
    );
    ui.add_space(SP_4);
}

fn card_frame(pal: &Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(pal.surface)
        .corner_radius(egui::CornerRadius::same(RADIUS_CARD))
        .inner_margin(egui::Margin::symmetric(SP_16 as i8, SP_16 as i8))
        .stroke(egui::Stroke::new(1.0, pal.border))
}

// ── Main App ──────────────────────────────────────────────────────────


fn compact_video_card(
    ui: &mut egui::Ui,
    pal: &crate::theme::Palette,
    texture: Option<&egui::TextureHandle>,
    title: &str,
    subtitle: &str,
    tag_text: Option<&str>,
) {
    let card_frame = egui::Frame::new()
        .fill(pal.surface)
        .corner_radius(egui::CornerRadius::same(12))
        .stroke(egui::Stroke::new(1.0, pal.border))
        .inner_margin(egui::Margin::symmetric(14.0, 12.0));

    card_frame.show(ui, |ui| {
        ui.horizontal(|ui| {
            // 1. Thumbnail
            let thumb_size = egui::vec2(136.0, 76.0);
            let (rect, _) = ui.allocate_exact_size(thumb_size, egui::Sense::hover());
            
            if let Some(texture) = texture {
                let mut mesh = egui::epaint::Mesh::with_texture(texture.id());
                let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                mesh.add_rect_with_uv(rect, uv, egui::Color32::WHITE);
                ui.painter().add(egui::Shape::mesh(mesh));
                // Subtle inner border for image
                ui.painter().rect_stroke(rect, egui::CornerRadius::ZERO, egui::Stroke::new(1.0, egui::Color32::from_black_alpha(50)), egui::StrokeKind::Inside);
            } else {
                ui.painter().rect_filled(rect, egui::CornerRadius::same(6), egui::Color32::from_rgb(40, 40, 40));
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "No Image",
                    egui::FontId::proportional(12.0),
                    pal.text_sec,
                );
            }

            ui.add_space(12.0);

            // 2. Text Column (Take remaining space)
            ui.with_layout(egui::Layout::top_down(egui::Align::Min).with_cross_justify(true), |ui| {
                ui.add_space(2.0);
                
                // Let egui handle the truncation perfectly based on available width
                ui.add(egui::Label::new(egui::RichText::new(title).size(15.0).strong().color(pal.text)).truncate());
                
                ui.add_space(2.0);
                ui.add(egui::Label::new(egui::RichText::new(subtitle).size(13.0).color(pal.text_sec)).truncate());
                
                ui.add_space(8.0);
                
                if let Some(tag) = tag_text {
                    ui.horizontal(|ui| {
                        let tag_frame = egui::Frame::new()
                            .fill(egui::Color32::from_rgba_premultiplied(35, 131, 226, 30))
                            .corner_radius(egui::CornerRadius::same(4))
                            .inner_margin(egui::Margin::symmetric(6.0, 4.0));
                            
                        tag_frame.show(ui, |ui| {
                            ui.label(egui::RichText::new(tag).size(10.0).strong().color(ACCENT));
                        });
                    });
                }
            });
        });
    });
}
impl eframe::App for YtDownloaderApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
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
                    self.cancel_download_tx = None;
                }
                AppMessage::DownloadError(err) => {
                    self.status = AppStatus::Error(err);
                    self.cancel_download_tx = None;
                }
                AppMessage::YtDlpUpdateFinished(result) => {
                    self.ytdlp_update_running = false;
                    self.ytdlp_update_status = Some(match result {
                        Ok(output) if output.trim().is_empty() => "yt-dlp is up to date.".to_string(),
                        Ok(output) => hero_line(output.trim(), 120),
                        Err(err) => format!("Update failed: {}", hero_line(&err, 96)),
                    });
                }
            }
        }

        let mut pasted_url = None;
        let mut escape_pressed = false;
        let mut try_paste = false;

        ctx.input(|i| {
            if i.key_pressed(egui::Key::Escape) { escape_pressed = true; }
            for event in &i.events {
                if let egui::Event::Paste(text) = event {
                    let u = text.trim().to_lowercase();
                    if u.starts_with("http") { pasted_url = Some(text.trim().to_string()); }
                }
                if let egui::Event::Key { pressed: true, modifiers, .. } = event {
                    if modifiers.command { try_paste = true; }
                }
            }
        });

        if try_paste {
            if let Some(text) = read_clipboard() {
                let u = text.trim().to_lowercase();
                if u.starts_with("http") && (u.contains("youtube.com") || u.contains("youtu.be")) {
                    if self.active_url != text.trim() { pasted_url = Some(text.trim().to_string()); }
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
                self.url_input = url;
                self.active_url = self.url_input.clone();
                self.trigger_fetch(ctx.clone());
                self.url_input.clear();
            }
        }

        let pal = palette(ctx.style().visuals.dark_mode);

        // 1. Bottom Panel (Floating Input like Notion AI)
        egui::TopBottomPanel::bottom("input_panel")
            .frame(egui::Frame::new().fill(pal.bg).inner_margin(egui::Margin::symmetric(24.0, 16.0)))
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.set_max_width(700.0);
                    
                    // Chips (Format/Quality)
                    ui.horizontal(|ui| {
                        ui.visuals_mut().widgets.inactive.bg_fill = pal.surface; 
                        ui.visuals_mut().widgets.inactive.fg_stroke.color = pal.text_sec;
                        
                        let mode_text = match self.options.mode {
                            DownloadMode::VideoAndAudio => "🎬 Video+Audio",
                            DownloadMode::AudioOnly => "🎵 Audio",
                            DownloadMode::VideoOnly => "📹 Video",
                        };
                        
                        egui::ComboBox::from_id_salt("mode_chip")
                            .selected_text(mode_text)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut self.options.mode, DownloadMode::VideoAndAudio, "🎬 Video+Audio");
                                ui.selectable_value(&mut self.options.mode, DownloadMode::AudioOnly, "🎵 Audio");
                                ui.selectable_value(&mut self.options.mode, DownloadMode::VideoOnly, "📹 Video");
                            });
                        
                        if self.options.mode != DownloadMode::AudioOnly {
                            ui.add_space(SP_8);
                            egui::ComboBox::from_id_salt("q_chip")
                                .selected_text(&self.options.video_quality)
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut self.options.video_quality, "best".to_string(), "Best");
                                    ui.selectable_value(&mut self.options.video_quality, "2160".to_string(), "2160p");
                                    ui.selectable_value(&mut self.options.video_quality, "1440".to_string(), "1440p");
                                    ui.selectable_value(&mut self.options.video_quality, "1080".to_string(), "1080p");
                                });
                        }
                        
                        ui.add_space(SP_8);
                        egui::ComboBox::from_id_salt("fmt_chip")
                            .selected_text(&self.options.format)
                            .show_ui(ui, |ui| {
                                if self.options.mode == DownloadMode::AudioOnly {
                                    ui.selectable_value(&mut self.options.format, "mp3".to_string(), "mp3");
                                    ui.selectable_value(&mut self.options.format, "m4a".to_string(), "m4a");
                                } else {
                                    ui.selectable_value(&mut self.options.format, "mp4".to_string(), "mp4");
                                    ui.selectable_value(&mut self.options.format, "mkv".to_string(), "mkv");
                                }
                            });
                            
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add_sized([28.0, 28.0], ghost_button("⚙", &pal)).on_hover_text("Settings").clicked() {
                                self.show_settings = !self.show_settings;
                            }
                        });
                    });
                    ui.add_space(SP_8);

                    // Input Box
                    let input_frame = egui::Frame::new()
                        .fill(pal.surface)
                        .corner_radius(egui::CornerRadius::same(14))
                        .stroke(egui::Stroke::new(1.0, pal.border))
                        .inner_margin(egui::Margin::symmetric(16.0, 12.0));

                    input_frame.show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("✨").color(pal.text_sec).size(16.0));
                            
                            let text_edit = egui::TextEdit::singleline(&mut self.url_input)
                                .hint_text("Paste YouTube link...")
                                .frame(false)
                                .desired_width(ui.available_width() - 40.0)
                                .font(egui::TextStyle::Body);
                            
                            let response = ui.add(text_edit);
                            
                            if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                if !self.url_input.is_empty() {
                                    self.active_url = self.url_input.clone();
                                    self.trigger_fetch(ctx.clone());
                                    self.url_input.clear();
                                }
                            }

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let is_fetching = matches!(self.status, AppStatus::Fetching);
                                let btn_color = if self.url_input.is_empty() { pal.surface } else { pal.text };
                                let text_color = if self.url_input.is_empty() { pal.text_sec } else { pal.bg };
                                let btn = ui.add_enabled(
                                    !is_fetching && !self.url_input.is_empty(),
                                    egui::Button::new(egui::RichText::new("⬆").color(text_color).strong())
                                        .fill(btn_color)
                                        .stroke(egui::Stroke::NONE)
                                        .corner_radius(egui::CornerRadius::same(8))
                                        .min_size(egui::vec2(28.0, 28.0))
                                );
                                if btn.clicked() {
                                    self.active_url = self.url_input.clone();
                                    self.trigger_fetch(ctx.clone());
                                    self.url_input.clear();
                                }
                            });
                        });
                    });
                });
            });

        // 2. Central Area
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(pal.bg))
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.set_max_width(700.0);
                    ui.add_space(24.0);

                    match self.status.clone() {
                        AppStatus::Idle => {
                            ui.add_space(60.0);
                            let rect = ui.allocate_space(egui::vec2(56.0, 56.0)).1;
                            ui.painter().circle_filled(rect.center(), 28.0, pal.surface);
                            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "R", egui::FontId::proportional(22.0), pal.text);
                            
                            ui.add_space(16.0);
                            ui.label(egui::RichText::new("Rubix Downloader").size(20.0).strong());
                            ui.label(egui::RichText::new("Ready. Paste a link to begin.").color(pal.text_sec));
                        }
                        AppStatus::Fetching => {
                            compact_video_card(
                                ui, &pal, self.thumbnail_texture.as_ref(),
                                "Fetching metadata...", &self.active_url, None
                            );
                            ui.add_space(SP_12);
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(egui::RichText::new("Contacting yt-dlp...").color(pal.text_sec));
                            });
                        }
                        AppStatus::Ready => {
                            if let Some(meta) = &self.metadata {
                                let tag = content_tag(meta);
                                let subtitle = metadata_subtitle(meta);
                                compact_video_card(
                                    ui, &pal, self.thumbnail_texture.as_ref(),
                                    &meta.title, &subtitle, Some(&tag)
                                );

                                ui.add_space(SP_16);
                                
                                card_frame_compact(&pal).show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(egui::RichText::new("Save to:").color(pal.text_sec));
                                        ui.label(&self.options.output_dir);
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if ui.add(ghost_button("Change", &pal)).clicked() {
                                                if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                                    self.options.output_dir = folder.to_string_lossy().to_string();
                                                }
                                            }
                                        });
                                    });
                                });

                                ui.add_space(SP_16);
                                let download_btn = ui.add_sized(
                                    [ui.available_width(), 44.0],
                                    primary_button(egui::RichText::new("Start Download").size(16.0).strong()),
                                );
                                if download_btn.clicked() {
                                    self.status = AppStatus::Downloading(0.0, "Starting download...".to_string());
                                    let (cancel_tx, cancel_rx) = oneshot::channel();
                                    self.cancel_download_tx = Some(cancel_tx);
                                    let tx = self.tx.clone();
                                    let url = self.active_url.clone();
                                    let options = self.options.clone();
                                    let ctx_clone = ctx.clone();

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

                                        match start_download(url, options, progress_tx, cancel_rx).await {
                                            Ok(_) => { let _ = tx.send(AppMessage::DownloadComplete).await; }
                                            Err(e) => { let _ = tx.send(AppMessage::DownloadError(e.to_string())).await; }
                                        }
                                        ctx_clone.request_repaint();
                                    });
                                }
                            }
                        }
                        AppStatus::Downloading(percent, status) => {
                            compact_video_card(
                                ui, &pal, self.thumbnail_texture.as_ref(),
                                "Downloading...", &status, Some("IN PROGRESS")
                            );
                            ui.add_space(SP_16);
                            card_frame_compact(&pal).show(ui, |ui| {
                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(egui::RichText::new(&status).strong());
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            ui.label(egui::RichText::new(format!("{:.1}%", percent)).color(ACCENT).strong());
                                        });
                                    });
                                    ui.add_space(SP_8);
                                    ui.add(egui::ProgressBar::new((percent / 100.0).clamp(0.0, 1.0)).show_percentage());
                                    ui.add_space(SP_8);
                                    if ui.add_sized([ui.available_width(), 32.0], secondary_button("Cancel Download", &pal)).clicked() {
                                        if let Some(cancel_tx) = self.cancel_download_tx.take() {
                                            let _ = cancel_tx.send(());
                                        }
                                        self.status = AppStatus::Error("Cancelled by user".to_string());
                                    }
                                });
                            });
                        }
                        AppStatus::Done => {
                            compact_video_card(
                                ui, &pal, self.thumbnail_texture.as_ref(),
                                "Complete", "Saved successfully", Some("DONE")
                            );
                            ui.add_space(SP_16);
                            ui.horizontal(|ui| {
                                if ui.add_sized([ui.available_width() / 2.0 - 4.0, 40.0], secondary_button("Open Folder", &pal)).clicked() {
                                    let _ = open::that(&self.options.output_dir);
                                }
                                if ui.add_sized([ui.available_width(), 40.0], primary_button("New Download")).clicked() {
                                    self.status = AppStatus::Idle;
                                    self.active_url.clear();
                                    self.metadata = None;
                                    self.thumbnail_texture = None;
                                }
                            });
                        }
                        AppStatus::Error(err) => {
                            compact_video_card(
                                ui, &pal, self.thumbnail_texture.as_ref(),
                                "Error", &err, Some("ERROR")
                            );
                            ui.add_space(SP_16);
                            if ui.add_sized([ui.available_width(), 40.0], secondary_button("Retry", &pal)).clicked() {
                                self.trigger_fetch(ctx.clone());
                            }
                        }
                    }
                });
            });
        if self.show_settings {
                self.show_settings = false;
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }

        if let Some(url) = pasted_url {
            if !matches!(self.status, AppStatus::Fetching) {
                self.url_input = url;
                self.active_url = self.url_input.clone();
                self.trigger_fetch(ctx.clone());
                self.url_input.clear();
            }
        }

        let pal = palette(ctx.style().visuals.dark_mode);

        // 1. Sidebar Panel (Notion style)
        egui::SidePanel::left("sidebar")
            .frame(egui::Frame::new().fill(pal.surface).inner_margin(egui::Margin::symmetric(16.0, 20.0)))
            .exact_width(260.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (id, rect) = ui.allocate_space(egui::vec2(28.0, 28.0));
                    ui.painter().circle_filled(rect.center(), 14.0, pal.bg);
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "R",
                        egui::FontId::proportional(14.0),
                        pal.text,
                    );
                    ui.label(egui::RichText::new("Rubix AI").strong().size(15.0));

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add_sized([28.0, 28.0], ghost_button("⚙", &pal)).clicked() {
                            self.show_settings = !self.show_settings;
                        }
                    });
                });
                ui.add_space(SP_16);

                if ui
                    .add_sized(
                        [ui.available_width(), 36.0],
                        secondary_button("➕ New download", &pal),
                    )
                    .clicked()
                {
                    self.status = AppStatus::Idle;
                    self.metadata = None;
                    self.thumbnail_texture = None;
                    self.active_url.clear();
                    self.url_input.clear();
                }
                ui.add_space(SP_24);

                ui.label(section_label("Today", &pal));
                ui.add_space(SP_4);

                if !self.active_url.is_empty() {
                    let title = self.metadata.as_ref().map(|m| m.title.as_str()).unwrap_or(&self.active_url);
                    let short_title = hero_line(title, 22);
                    
                    let is_fetching = matches!(self.status, AppStatus::Fetching);
                    let icon = if is_fetching { "⏳" } else if matches!(self.status, AppStatus::Done) { "✅" } else { "💬" };
                    
                    let item_rect = ui.available_rect_before_wrap();
                    let response = ui.interact(egui::Rect::from_min_size(item_rect.min, egui::vec2(item_rect.width(), 32.0)), ui.id().with("hist1"), egui::Sense::click());
                    if response.hovered() {
                        ui.painter().rect_filled(response.rect, egui::CornerRadius::same(6), pal.surface_hover);
                    }

                    ui.allocate_ui_at_rect(response.rect, |ui| {
                        ui.horizontal(|ui| {
                            ui.add_space(SP_8);
                            ui.label(egui::RichText::new(icon).size(12.0));
                            ui.label(egui::RichText::new(short_title).size(13.0));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.add_space(SP_8);
                                ui.label(egui::RichText::new("Now").color(pal.text_sec).size(11.0));
                            });
                        });
                    });
                } else {
                    ui.horizontal(|ui| {
                        ui.add_space(SP_8);
                        ui.label(egui::RichText::new("No active tasks").color(pal.text_sec).size(13.0));
                    });
                }
            });

        // 2. Bottom Input Panel
        egui::TopBottomPanel::bottom("input_panel")
            .frame(
                egui::Frame::new()
                    .fill(pal.bg)
                    .inner_margin(egui::Margin::symmetric(24.0, 24.0)),
            )
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.set_max_width(760.0);

                    ui.horizontal(|ui| {
                        ui.visuals_mut().widgets.inactive.bg_fill = pal.surface; // match input frame
                        ui.visuals_mut().widgets.inactive.fg_stroke.color = pal.text_sec;
                        
                        ui.selectable_value(&mut self.options.mode, DownloadMode::VideoAndAudio, "🎬 Video+Audio");
                        ui.selectable_value(&mut self.options.mode, DownloadMode::AudioOnly, "🎵 Audio");
                        
                        if self.options.mode != DownloadMode::AudioOnly {
                            ui.add_space(SP_8);
                            egui::ComboBox::from_id_salt("q_chip")
                                .selected_text(&self.options.video_quality)
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut self.options.video_quality, "best".to_string(), "Best");
                                    ui.selectable_value(&mut self.options.video_quality, "2160".to_string(), "2160p");
                                    ui.selectable_value(&mut self.options.video_quality, "1440".to_string(), "1440p");
                                    ui.selectable_value(&mut self.options.video_quality, "1080".to_string(), "1080p");
                                });
                        }
                        if self.options.mode == DownloadMode::AudioOnly {
                            ui.add_space(SP_8);
                            egui::ComboBox::from_id_salt("fmt_chip")
                                .selected_text(&self.options.format)
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut self.options.format, "mp3".to_string(), "mp3");
                                    ui.selectable_value(&mut self.options.format, "m4a".to_string(), "m4a");
                                });
                        }
                    });
                    ui.add_space(SP_8);

                    let input_frame = egui::Frame::new()
                        .fill(pal.surface)
                        .corner_radius(egui::CornerRadius::same(12))
                        .stroke(egui::Stroke::new(1.0, pal.border))
                        .inner_margin(egui::Margin::symmetric(16.0, 12.0));

                    input_frame.show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("🔗").color(pal.text_sec).size(16.0));
                            
                            let text_edit = egui::TextEdit::singleline(&mut self.url_input)
                                .hint_text("Paste a YouTube link here to download...")
                                .frame(false)
                                .desired_width(ui.available_width() - 48.0)
                                .font(egui::TextStyle::Body);
                            
                            let response = ui.add(text_edit);
                            
                            if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                if !self.url_input.is_empty() {
                                    self.active_url = self.url_input.clone();
                                    self.trigger_fetch(ctx.clone());
                                    self.url_input.clear();
                                }
                            }

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let is_fetching = matches!(self.status, AppStatus::Fetching);
                                let btn_color = if self.url_input.is_empty() { pal.surface_hover } else { ACCENT };
                                let btn = ui.add_enabled(
                                    !is_fetching && !self.url_input.is_empty(),
                                    egui::Button::new(egui::RichText::new("⬆").color(egui::Color32::WHITE))
                                        .fill(btn_color)
                                        .stroke(egui::Stroke::NONE)
                                        .corner_radius(egui::CornerRadius::same(8))
                                        .min_size(egui::vec2(28.0, 28.0))
                                );
                                if btn.clicked() {
                                    self.active_url = self.url_input.clone();
                                    self.trigger_fetch(ctx.clone());
                                    self.url_input.clear();
                                }
                            });
                        });
                    });
                });
            });

        // 3. Central Chat/Content Area
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(pal.bg))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.set_max_width(760.0);
                            ui.add_space(SP_24);

                            match self.status.clone() {
                                AppStatus::Idle => {
                                    ui.add_space(80.0);
                                    let rect = ui.allocate_space(egui::vec2(64.0, 64.0)).1;
                                    ui.painter().rect_filled(rect, egui::CornerRadius::same(16), pal.surface);
                                    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "R", egui::FontId::proportional(24.0), pal.text);
                                    
                                    ui.add_space(SP_24);
                                    ui.label(egui::RichText::new("Ready to download").size(24.0).strong());
                                    ui.label(egui::RichText::new("Paste a YouTube link below to begin.").color(pal.text_sec));
                                }
                                AppStatus::Fetching => {
                                    hero_poster(
                                        ui,
                                        &pal,
                                        self.thumbnail_texture.as_ref(),
                                        "Fetching metadata...",
                                        &self.active_url,
                                        None,
                                    );
                                    ui.add_space(SP_12);
                                    card_frame(&pal).show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spinner();
                                            ui.label(egui::RichText::new("Contacting yt-dlp...").color(pal.text_sec));
                                        });
                                    });
                                }
                                AppStatus::Ready => {
                                    if let Some(meta) = &self.metadata {
                                        let tag = content_tag(meta);
                                        let subtitle = metadata_subtitle(meta);
                                        hero_poster(
                                            ui,
                                            &pal,
                                            self.thumbnail_texture.as_ref(),
                                            &meta.title,
                                            &subtitle,
                                            Some(&tag),
                                        );

                                        ui.add_space(SP_12);
                                        
                                        card_frame_compact(&pal).show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.label("📂");
                                                ui.label(egui::RichText::new(&self.options.output_dir).color(pal.text_sec));
                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                    if ui.button("Change...").clicked() {
                                                        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                                            self.options.output_dir = folder.to_string_lossy().to_string();
                                                        }
                                                    }
                                                });
                                            });
                                        });

                                        ui.add_space(SP_16);
                                        let download_btn = ui.add_sized(
                                            [ui.available_width(), 44.0],
                                            primary_button(egui::RichText::new("Start Download").size(16.0).strong()),
                                        );
                                        if download_btn.clicked() {
                                            self.status = AppStatus::Downloading(
                                                0.0,
                                                "Starting download...".to_string(),
                                            );
                                            let (cancel_tx, cancel_rx) = oneshot::channel();
                                            self.cancel_download_tx = Some(cancel_tx);
                                            let tx = self.tx.clone();
                                            let url = self.active_url.clone();
                                            let options = self.options.clone();
                                            let ctx_clone = ctx.clone();

                                            tokio::spawn(async move {
                                                let (progress_tx, mut progress_rx) = mpsc::channel(32);

                                                let tx_clone = tx.clone();
                                                let ctx_clone2 = ctx_clone.clone();
                                                tokio::spawn(async move {
                                                    while let Some(prog) = progress_rx.recv().await {
                                                        let _ = tx_clone
                                                            .send(AppMessage::DownloadProgress(prog))
                                                            .await;
                                                        ctx_clone2.request_repaint();
                                                    }
                                                });

                                                match start_download(
                                                    url,
                                                    options,
                                                    progress_tx,
                                                    cancel_rx,
                                                )
                                                .await
                                                {
                                                    Ok(_) => {
                                                        let _ =
                                                            tx.send(AppMessage::DownloadComplete).await;
                                                    }
                                                    Err(e) => {
                                                        let _ = tx
                                                            .send(AppMessage::DownloadError(
                                                                e.to_string(),
                                                            ))
                                                            .await;
                                                    }
                                                }
                                                ctx_clone.request_repaint();
                                            });
                                        }
                                    }
                                }
                                AppStatus::Downloading(percent, status) => {
                                    hero_poster(
                                        ui,
                                        &pal,
                                        self.thumbnail_texture.as_ref(),
                                        "Downloading...",
                                        &status,
                                        Some("IN PROGRESS"),
                                    );
                                    ui.add_space(SP_12);
                                    card_frame(&pal).show(ui, |ui| {
                                        ui.label(egui::RichText::new(&status).strong());
                                        ui.add(
                                            egui::ProgressBar::new((percent / 100.0).clamp(0.0, 1.0))
                                                .show_percentage(),
                                        );
                                        ui.horizontal(|ui| {
                                            if ui.add(secondary_button("Cancel", &pal)).clicked() {
                                                if let Some(cancel_tx) = self.cancel_download_tx.take() {
                                                    let _ = cancel_tx.send(());
                                                }
                                                self.status =
                                                    AppStatus::Error("Download cancelled.".to_string());
                                            }
                                            ui.label(
                                                egui::RichText::new("You can minimize this window.")
                                                    .color(pal.text_sec),
                                            );
                                        });
                                    });
                                }
                                AppStatus::Done => {
                                    hero_poster(
                                        ui,
                                        &pal,
                                        self.thumbnail_texture.as_ref(),
                                        "Download complete",
                                        "The file is ready in the selected folder",
                                        Some("DONE"),
                                    );
                                    ui.add_space(SP_12);
                                    status_card(
                                        ui,
                                        &pal,
                                        "Ready",
                                        "Successfully saved.",
                                        |ui| {
                                            if ui.add(secondary_button("Open Folder", &pal)).clicked() {
                                                let _ = open::that(&self.options.output_dir);
                                            }
                                        },
                                    );
                                }
                                AppStatus::Error(err) => {
                                    hero_poster(
                                        ui,
                                        &pal,
                                        self.thumbnail_texture.as_ref(),
                                        "Something went wrong",
                                        &self.active_url,
                                        Some("ERROR"),
                                    );
                                    ui.add_space(SP_12);
                                    status_card(ui, &pal, "Error details", &err, |ui| {
                                        if ui.add(primary_button("Retry")).clicked() {
                                            self.trigger_fetch(ctx.clone());
                                        }
                                    });
                                }
                            }
                        });
                    });
            });

        if self.show_settings { self.show_settings = false; }
            else { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
        }

        // ── Main Window ──
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(pal.bg).inner_margin(egui::Margin::same(0)))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);

                // Header
                ui.horizontal(|ui| {
                    ui.set_height(56.0);
                    ui.add_space(SP_16);
                    ui.label(egui::RichText::new("Rubix").size(18.0).strong().color(pal.text));
                    ui.label(egui::RichText::new("Downloader").size(18.0).color(pal.text_sec));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(SP_16);
                        if ghost_button(ui, "⚙").clicked() {
                            self.show_settings = !self.show_settings;
                        }
                        ui.add_space(SP_8);
                    });
                });

                ui.separator();

                // Content area with padding
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(SP_20 as i8, SP_16 as i8))
                    .show(ui, |ui| {
                        self.render_content(ui, &pal, ctx);
                    });
            });

        // ── Settings Modal ──
        if self.show_settings {
            self.render_settings(ctx, &pal);
        }
    }
}

impl YtDownloaderApp {
    fn render_content(&mut self, ui: &mut egui::Ui, pal: &Palette, ctx: &egui::Context) {
        // URL Bar - always visible
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.url)
                    .desired_width(ui.available_width() - 100.0)
                    .min_size(egui::vec2(0.0, 40.0))
                    .hint_text("Paste a YouTube link...")
                    .margin(egui::vec2(12.0, 10.0)),
            );
            ui.add_space(SP_8);

            let is_fetching = matches!(self.status, AppStatus::Fetching);
            if is_fetching {
                ui.add(egui::Spinner::new().size(28.0));
            } else {
                if primary_button(ui, "Find").clicked() && !self.url.trim().is_empty() {
                    self.trigger_fetch(ctx.clone());
                }
            }
        });

        ui.add_space(SP_20);

        // State rendering
        match &self.status {
            AppStatus::Idle => self.render_empty_state(ui, pal),
            AppStatus::Fetching => self.render_loading(ui, "Fetching video info..."),
            AppStatus::Ready => self.render_metadata(ui, pal, ctx),
            AppStatus::Downloading(pct, status) => self.render_download(ui, pal, *pct, status),
            AppStatus::Done => self.render_done(ui, pal),
            AppStatus::Error(err) => self.render_error(ui, pal, err),
        }
    }

    fn render_empty_state(&self, ui: &mut egui::Ui, pal: &Palette) {
        ui.allocate_ui_with_layout(
            ui.available_size(),
            egui::Layout::centered_and_justified(egui::Direction::TopDown),
            |ui| {
                ui.vertical_centered(|ui| {
                    // Decorative circle
                    let size = 72.0;
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
                    ui.painter().circle_filled(rect.center(), size / 2.0, pal.surface);
                    ui.painter().circle_filled(rect.center(), size / 3.0, egui::Color32::from_rgba_premultiplied(59, 130, 246, 25));
                    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "▶", egui::FontId::proportional(24.0), ACCENT);

                    ui.add_space(SP_16);
                    ui.label(egui::RichText::new("Paste a YouTube link to start").size(15.0).strong().color(pal.text));
                    ui.add_space(SP_4);
                    ui.label(egui::RichText::new("Supports YouTube, YouTube Shorts, and playlists").size(12.0).color(pal.text_sec));
                });
            },
        );
    }

    fn render_loading(&self, ui: &mut egui::Ui, text: &str) {
        ui.allocate_ui_with_layout(
            ui.available_size(),
            egui::Layout::centered_and_justified(egui::Direction::TopDown),
            |ui| {
                ui.vertical_centered(|ui| {
                    ui.add(egui::Spinner::new().size(32.0));
                    ui.add_space(SP_12);
                    ui.label(egui::RichText::new(text).size(13.0).color(ui.visuals().weak_text_color()));
                });
            },
        );
    }

    fn render_metadata(&mut self, ui: &mut egui::Ui, pal: &Palette, ctx: &egui::Context) {
        if let Some(meta) = &self.metadata {
            card_frame(pal).show(ui, |ui| {
                ui.horizontal(|ui| {
                    // Thumbnail
                    if let Some(texture) = &self.thumbnail_texture {
                        ui.add(egui::Image::new(texture).max_width(200.0).corner_radius(egui::CornerRadius::same(6)));
                        ui.add_space(SP_16);
                    }

                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new(&meta.title).size(15.0).strong().color(pal.text));
                        ui.add_space(SP_4);

                        let mut details = Vec::new();
                        if let Some(author) = &meta.author {
                            details.push(author.clone());
                        }
                        if let Some(duration) = meta.duration {
                            let mut s = duration as u64;
                            let h = s / 3600; s %= 3600;
                            let m = s / 60; s %= 60;
                            if h > 0 { details.push(format!("{}:{:02}:{:02}", h, m, s)); }
                            else { details.push(format!("{}:{:02}", m, s)); }
                        }
                        ui.label(egui::RichText::new(details.join("  ·  ")).size(12.0).color(pal.text_sec));

                        ui.add_space(SP_12);

                        // Download button
                        ui.horizontal(|ui| {
                            let is_audio = matches!(self.options.mode, DownloadMode::AudioOnly);
                            let btn_text = if is_audio { "Download Audio" } else { "Download Video" };
                            if primary_button(ui, btn_text).clicked() {
                                let meta = meta.clone();
                                let opts = self.options.clone();
                                let tx = self.tx.clone();
                                let ctx = ctx.clone();
                                tokio::spawn(async move {
                                    match start_download(meta, opts, tx.clone(), ctx).await {
                                        Ok(_) => { let _ = tx.send(AppMessage::DownloadComplete).await; }
                                        Err(e) => { let _ = tx.send(AppMessage::DownloadError(e.to_string())).await; }
                                    }
                                });
                                self.status = AppStatus::Downloading(0.0, "Starting...".to_string());
                            }

                            ui.add_space(SP_8);
                            if secondary_button(ui, "Cancel").clicked() {
                                self.status = AppStatus::Idle;
                                self.metadata = None;
                                self.thumbnail_texture = None;
                            }
                        });
                    });
                });
            });

            ui.add_space(SP_12);

            // Quick options row
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Format:").size(12.0).color(pal.text_sec));
                ui.add_space(SP_4);
                egui::ComboBox::from_id_salt("mode_select")
                    .selected_text(format!("{:?}", self.options.mode))
                    .width(120.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.options.mode, DownloadMode::VideoAudio, "Video + Audio");
                        ui.selectable_value(&mut self.options.mode, DownloadMode::AudioOnly, "Audio Only");
                        ui.selectable_value(&mut self.options.mode, DownloadMode::VideoOnly, "Video Only");
                    });
            });
        }
    }

    fn render_download(&self, ui: &mut egui::Ui, pal: &Palette, percent: f32, status: &str) {
        card_frame(pal).show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(SP_16);
                ui.label(egui::RichText::new("Downloading...").size(14.0).strong().color(pal.text));
                ui.add_space(SP_8);

                let full_width = ui.available_width().min(400.0);
                let bar_height = 6.0;
                let bar_rect = ui.allocate_exact_size(egui::vec2(full_width, bar_height), egui::Sense::hover()).0;

                // Background
                ui.painter().rect_filled(bar_rect, egui::Rounding::same(bar_height / 2.0), pal.surface_hover);
                // Fill
                let fill_width = bar_rect.width() * (percent / 100.0);
                let fill_rect = egui::Rect::from_min_size(bar_rect.min, egui::vec2(fill_width, bar_rect.height()));
                ui.painter().rect_filled(fill_rect, egui::Rounding::same(bar_height / 2.0), ACCENT);

                ui.add_space(SP_8);
                ui.label(egui::RichText::new(format!("{:.0}% · {}", percent, status)).size(12.0).color(pal.text_sec));
                ui.add_space(SP_16);
            });
        });
    }

    fn render_done(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        ui.allocate_ui_with_layout(
            ui.available_size(),
            egui::Layout::centered_and_justified(egui::Direction::TopDown),
            |ui| {
                ui.vertical_centered(|ui| {
                    let size = 56.0;
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
                    ui.painter().circle_filled(rect.center(), size / 2.0, egui::Color32::from_rgba_premultiplied(34, 197, 94, 30));
                    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "✓", egui::FontId::proportional(24.0), egui::Color32::from_rgb(34, 197, 94));

                    ui.add_space(SP_16);
                    ui.label(egui::RichText::new("Download complete!").size(15.0).strong().color(pal.text));
                    ui.add_space(SP_8);

                    ui.horizontal(|ui| {
                        if primary_button(ui, "Open Folder").clicked() {
                            let _ = open::that(&self.options.output_dir);
                        }
                        ui.add_space(SP_8);
                        if secondary_button(ui, "Download Another").clicked() {
                            self.status = AppStatus::Idle;
                            self.url.clear();
                            self.metadata = None;
                            self.thumbnail_texture = None;
                        }
                    });
                });
            },
        );
    }

    fn render_error(&mut self, ui: &mut egui::Ui, pal: &Palette, err: &str) {
        ui.allocate_ui_with_layout(
            ui.available_size(),
            egui::Layout::centered_and_justified(egui::Direction::TopDown),
            |ui| {
                ui.vertical_centered(|ui| {
                    let size = 56.0;
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
                    ui.painter().circle_filled(rect.center(), size / 2.0, egui::Color32::from_rgba_premultiplied(239, 68, 68, 25));
                    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "✕", egui::FontId::proportional(24.0), egui::Color32::from_rgb(239, 68, 68));

                    ui.add_space(SP_16);
                    ui.label(egui::RichText::new("Something went wrong").size(15.0).strong().color(pal.text));
                    ui.add_space(SP_4);
                    ui.label(egui::RichText::new(err).size(12.0).color(pal.text_sec));
                    ui.add_space(SP_16);
                    if secondary_button(ui, "Retry").clicked() {
                        self.status = AppStatus::Idle;
                    }
                });
            },
        );
    }

    fn render_settings(&mut self, ctx: &egui::Context, pal: &Palette) {
        let screen = ctx.screen_rect();
        let modal_width = 420.0;
        let modal_height = (screen.height() * 0.85).min(640.0);
        let modal_rect = egui::Rect::from_center_size(
            screen.center(),
            egui::vec2(modal_width, modal_height),
        );

        // Backdrop
        ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new("settings_backdrop")))
            .rect_filled(screen, egui::CornerRadius::ZERO, egui::Color32::from_black_alpha(140));

        // Click backdrop to close
        let backdrop_resp = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new("settings_backdrop_click")))
            .rect_filled(screen, egui::CornerRadius::ZERO, egui::Color32::from_black_alpha(1));
        // We need a proper interaction area for the backdrop
        let backdrop_id = egui::Area::new(egui::Id::new("settings_backdrop_area"))
            .order(egui::Order::Background)
            .show(ctx, |ui| {
                let resp = ui.allocate_rect(screen, egui::Sense::click());
                if resp.clicked() {
                    self.show_settings = false;
                }
            });

        // Modal content
        egui::Window::new("Settings")
            .id(egui::Id::new("settings_window"))
            .fixed_pos(modal_rect.min)
            .fixed_size(egui::vec2(modal_width, modal_height))
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .frame(
                egui::Frame::new()
                    .fill(pal.surface)
                    .corner_radius(egui::CornerRadius::same(RADIUS_CARD))
                    .stroke(egui::Stroke::new(1.0, pal.border))
                    .inner_margin(egui::Margin::symmetric(SP_20 as i8, SP_20 as i8))
                    .shadow(egui::Shadow {
                        extrusion: 16.0,
                        color: egui::Color32::from_black_alpha(80),
                    }),
            )
            .show(ctx, |ui| {
                // Header
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Settings").size(18.0).strong().color(pal.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ghost_button(ui, "✕").clicked() {
                            self.show_settings = false;
                        }
                    });
                });
                ui.add_space(SP_8);
                ui.separator();
                ui.add_space(SP_8);

                // Scrollable content
                egui::ScrollArea::vertical().show(ui, |ui| {
                    // Appearance
                    section_header(ui, "Appearance");
                    card_frame(pal).show(ui, |ui| {
                        settings_row_label(ui, "Theme");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.horizontal(|ui| {
                                let opts = [(true, "🌙 Dark"), (false, "☀ Light")];
                                for (is_dark, label) in opts {
                                    let active = self.dark_mode == is_dark;
                                    let (fill, text_color) = if active {
                                        (ACCENT, egui::Color32::WHITE)
                                    } else {
                                        (egui::Color32::TRANSPARENT, pal.text)
                                    };
                                    if ui.add(
                                        egui::Button::new(egui::RichText::new(label).size(12.0).color(text_color))
                                            .fill(fill)
                                            .stroke(if active { egui::Stroke::NONE } else { egui::Stroke::new(1.0, pal.border) })
                                            .corner_radius(egui::CornerRadius::same(6))
                                            .min_size([80.0, 32.0]),
                                    ).clicked() {
                                        self.dark_mode = is_dark;
                                    }
                                }
                            });
                        });
                    });
                    ui.add_space(SP_16);

                    // Download Preferences
                    section_header(ui, "Download Preferences");
                    card_frame(pal).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            settings_row_label(ui, "Format");
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                egui::ComboBox::from_id_salt("settings_mode")
                                    .selected_text(format!("{:?}", self.options.mode))
                                    .width(140.0)
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(&mut self.options.mode, DownloadMode::VideoAudio, "Video + Audio");
                                        ui.selectable_value(&mut self.options.mode, DownloadMode::AudioOnly, "Audio Only");
                                        ui.selectable_value(&mut self.options.mode, DownloadMode::VideoOnly, "Video Only");
                                    });
                            });
                        });
                        ui.add_space(SP_12);
                        ui.horizontal(|ui| {
                            settings_row_label(ui, "Quality");
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                egui::ComboBox::from_id_salt("settings_quality")
                                    .selected_text(&self.options.quality)
                                    .width(140.0)
                                    .show_ui(ui, |ui| {
                                        for q in &["best", "1080p", "720p", "480p", "360p"] {
                                            ui.selectable_value(&mut self.options.quality, q.to_string(), *q);
                                        }
                                    });
                            });
                        });
                        ui.add_space(SP_12);
                        ui.horizontal(|ui| {
                            settings_row_label(ui, "Subtitles");
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                toggle_switch(ui, &mut self.options.subtitles);
                            });
                        });
                        if self.options.subtitles {
                            ui.add_space(SP_8);
                            ui.horizontal(|ui| {
                                settings_row_label(ui, "Language");
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    egui::ComboBox::from_id_salt("settings_lang")
                                        .selected_text(&self.options.language)
                                        .width(100.0)
                                        .show_ui(ui, |ui| {
                                            for lang in &["en", "es", "fr", "de", "ja", "ko", "zh", "ru"] {
                                                ui.selectable_value(&mut self.options.language, lang.to_string(), *lang);
                                            }
                                        });
                                });
                            });
                        }
                    });
                    ui.add_space(SP_16);

                    // System
                    section_header(ui, "System");
                    card_frame(pal).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            settings_row_label(ui, "Auto-paste from clipboard");
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                toggle_switch(ui, &mut self.options.auto_paste);
                            });
                        });
                        ui.add_space(SP_12);
                        ui.horizontal(|ui| {
                            settings_row_label(ui, "Concurrent downloads");
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.add(egui::DragValue::new(&mut self.options.max_concurrent).range(1..=8).speed(0.5));
                            });
                        });
                        ui.add_space(SP_12);
                        ui.horizontal(|ui| {
                            settings_row_label(ui, "Output folder");
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.options.output_dir)
                                        .desired_width(180.0)
                                        .min_size(egui::vec2(0.0, 28.0)),
                                );
                                if secondary_button(ui, "Browse").clicked() {
                                    if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                        self.options.output_dir = folder.to_string_lossy().to_string();
                                    }
                                }
                            });
                        });
                    });
                    ui.add_space(SP_16);

                    // About
                    section_header(ui, "About");
                    card_frame(pal).show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.label(egui::RichText::new("Rubix Downloader").size(14.0).strong().color(pal.text));
                            ui.add_space(SP_4);
                            ui.label(egui::RichText::new(format!("v{}", env!("CARGO_PKG_VERSION"))).size(12.0).color(pal.text_sec));
                            ui.add_space(SP_8);
                            ui.hyperlink_to("GitHub", "https://github.com/adxptived/Rubix");
                        });
                    });
                });
            });
    }
}
