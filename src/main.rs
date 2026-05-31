#![windows_subsystem = "windows"]

mod app;
mod clipboard;
mod core;
mod ui;
mod windows;

use app::YtDownloaderApp;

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

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([720.0, 640.0])
            .with_min_inner_size([560.0, 560.0])
            .with_resizable(true),
        ..Default::default()
    };

    eframe::run_native(
        "Rubix",
        options,
        Box::new(move |cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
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
