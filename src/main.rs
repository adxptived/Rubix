#![cfg_attr(not(test), windows_subsystem = "windows")]

mod app;
mod clipboard;
mod config;
mod core;
// mod history; // Not currently used - download history feature is planned but not integrated
mod queue;
mod ui;
mod util;
mod windows;

use dioxus::prelude::*;
use std::sync::OnceLock;

static INITIAL_URL: OnceLock<String> = OnceLock::new();
static INITIAL_OUTPUT_DIR: OnceLock<String> = OnceLock::new();

fn main() {
    // Initialize logging
    let file_appender = tracing_appender::rolling::daily("logs", "yt-downloader.log");
    let (non_blocking, _guard) = tracing_appender::non_blocking(file_appender);
    tracing_subscriber::fmt()
        .with_writer(non_blocking)
        .with_ansi(false)
        .init();

    tracing::info!("Starting YT Downloader on Dioxus");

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

    // Fall back to the user's persisted `output_dir` from
    // `%APPDATA%/Rubix/config.toml` so cold launches remember where
    // the last download went. CLI / context-menu args still win.
    if output_dir.is_empty() {
        let saved = config::AppConfig::load().output_dir;
        if !saved.is_empty() {
            output_dir = saved;
        }
    }

    let _ = INITIAL_URL.set(initial_url);
    let _ = INITIAL_OUTPUT_DIR.set(output_dir);

    let custom_html = r#"
        <!DOCTYPE html>
        <html style="background-color: #181a1b;">
        <head>
            <title>Rubix</title>
            <style>
                html, body {
                    background-color: #181a1b !important;
                    margin: 0;
                    padding: 0;
                }
            </style>
        </head>
        <body style="background-color: #181a1b;">
            <div id="main"></div>
        </body>
        </html>
    "#;

    let config = dioxus::desktop::Config::new()
        .with_window(
            dioxus::desktop::WindowBuilder::new()
                .with_title("Rubix")
                .with_inner_size(dioxus::desktop::tao::dpi::LogicalSize::new(480.0, 695.0))
                .with_resizable(false),
        )
        .with_menu(None)
        .with_background_color((24, 26, 27, 255))
        .with_custom_index(custom_html.to_string());

    dioxus::LaunchBuilder::desktop()
        .with_cfg(config)
        .launch(app);

    std::process::exit(0);
}

fn app() -> Element {
    let initial_url = INITIAL_URL.get().cloned().unwrap_or_default();
    let initial_output_dir = INITIAL_OUTPUT_DIR.get().cloned().unwrap_or_default();
    rsx! {
        app::App {
            initial_url: initial_url,
            initial_output_dir: initial_output_dir,
        }
    }
}
