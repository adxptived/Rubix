#![windows_subsystem = "windows"]

mod app;
mod clipboard;
mod core;
mod theme;
mod ui;
mod util;
mod windows;

use app::YtDownloaderApp;
use eframe::egui;

/// Load system fonts that cover CJK scripts and symbols so video titles in
/// Chinese / Japanese / Korean (and icon glyphs) render instead of showing
/// tofu boxes. Missing files are skipped silently, so this is safe on any
/// machine; egui's built-in fonts remain the fallback.
fn setup_fonts(ctx: &egui::Context) {
    use egui::{FontData, FontDefinitions, FontFamily};

    let mut fonts = FontDefinitions::default();

    // System fonts, in fallback priority order. Appended after egui's defaults
    // so Latin/Cyrillic keep their primary glyphs and these only fill in
    // scripts the defaults lack (CJK) plus extra icon glyphs.
    const SYSTEM_FONTS: &[(&str, &str)] = &[
        ("ms_yahei", "C:/Windows/Fonts/msyh.ttc"),       // Microsoft YaHei (CJK + symbols)
        ("yu_gothic", "C:/Windows/Fonts/yugothm.ttc"),   // Yu Gothic (Japanese)
        ("malgun", "C:/Windows/Fonts/malgun.ttf"),       // Malgun Gothic (Korean)
        ("segoe_symbol", "C:/Windows/Fonts/seguisym.ttf"), // Segoe UI Symbol (icons)
    ];

    for (key, path) in SYSTEM_FONTS {
        let Ok(bytes) = std::fs::read(path) else { continue };
        fonts
            .font_data
            .insert((*key).to_owned(), FontData::from_owned(bytes));

        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            if let Some(list) = fonts.families.get_mut(&family) {
                list.push((*key).to_owned());
            }
        }
    }

    ctx.set_fonts(fonts);
}

#[tokio::main]
async fn main() -> Result<(), eframe::Error> {
    // Initialize logging
    let file_appender = tracing_appender::rolling::daily("logs", "yt-downloader.log");
    let (non_blocking, _guard) = tracing_appender::non_blocking(file_appender);
    tracing_subscriber::fmt()
        .with_writer(non_blocking)
        .with_ansi(false)
        .init();

    tracing::info!("Starting YT Downloader");

    // parse args for --from-context
    let args: Vec<String> = std::env::args().collect();
    let mut initial_url = String::new();
    let mut output_dir = String::new();

    if args.len() >= 3 && args[1] == "--from-context" {
        output_dir = args[2].clone();
        if let Some(clip) = clipboard::read_clipboard() {
            if clip.starts_with("http") {
                initial_url = clip.trim().to_string();
            }
        }
    }

    // Fixed window: cannot be resized or minimised below the set size.
    const W: f32 = 480.0;
    const H: f32 = 780.0;

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([W, H])
            .with_min_inner_size([W, H])
            .with_max_inner_size([W, H])
            .with_resizable(false),
        ..Default::default()
    };

    eframe::run_native(
        "Rubix",
        options,
        Box::new(move |cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            // Load CJK + symbol fonts before anything renders.
            setup_fonts(&cc.egui_ctx);
            // Apply the Rubix design system (dark by default).
            theme::apply_visuals(&cc.egui_ctx, true);
            let mut app = YtDownloaderApp::new(cc);
            if !output_dir.is_empty() {
                app.set_output_dir(output_dir);
            }
            if !initial_url.is_empty() {
                app.set_initial_url(initial_url);
            }
            Box::new(app)
        }),
    )
}
