#![cfg_attr(not(test), windows_subsystem = "windows")]

mod app;
mod app_state;
mod clipboard;
mod config;
mod core;
mod queue;
mod ui;
mod util;
mod windows;

use clap::Parser;
use dioxus::prelude::*;
use std::sync::OnceLock;

static INITIAL_URL: OnceLock<String> = OnceLock::new();
static INITIAL_OUTPUT_DIR: OnceLock<String> = OnceLock::new();

/// Rubix — YouTube video/audio downloader.
///
/// `ignore_errors = true` lets clap coexist with Dioxus, which may inject
/// its own command-line flags that we don't recognise.
#[derive(Parser, Debug, Default)]
#[command(author, version, about, ignore_errors = true)]
struct Cli {
    /// Directory supplied by the Windows Explorer "Download here" context-menu entry.
    #[arg(long = "from-context", value_name = "DIRECTORY")]
    from_context: Option<String>,
}

fn main() {
    // Resolve logs directory relative to the executable so context-menu
    // launches don't pollute the user's current folder.
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_default();
    let log_dir = exe_dir.join("logs");
    let _ = std::fs::create_dir_all(&log_dir);
    let file_appender = tracing_appender::rolling::daily(&log_dir, "rubix.log");
    let (non_blocking_file, guard) = tracing_appender::non_blocking(file_appender);
    // Keep the guard alive for the lifetime of the application.
    // Dioxus takes over the main thread, so we can't rely on main() returning
    // to flush logs. mem::forget prevents the guard's Drop from running early.
    std::mem::forget(guard);

    #[cfg(debug_assertions)]
    {
        use tracing_subscriber::fmt::writer::MakeWriterExt;
        let (non_blocking_stderr, _stderr_guard) =
            tracing_appender::non_blocking(std::io::stderr());
        let combined = non_blocking_file.and(non_blocking_stderr);
        tracing_subscriber::fmt()
            .with_writer(combined)
            .with_ansi(true)
            .with_env_filter(
                tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
                    tracing_subscriber::EnvFilter::new("info,dioxus_signals=warn")
                }),
            )
            .init();
    }

    #[cfg(not(debug_assertions))]
    {
        tracing_subscriber::fmt()
            .with_writer(non_blocking_file)
            .with_ansi(false)
            .init();
    }

    tracing::info!("Starting Rubix on Dioxus");

    // Parse CLI arguments (clap ignores unknown flags from Dioxus).
    let cli = Cli::parse();
    let mut initial_url = String::new();
    let mut output_dir = String::new();

    if let Some(ref dir) = cli.from_context {
        output_dir = dir.clone();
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

    let icon = {
        let bytes = include_bytes!("../assets/icon32.png");
        let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
            .expect("failed to decode embedded icon");
        let rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();
        dioxus::desktop::tao::window::Icon::from_rgba(rgba.into_raw(), w, h)
            .expect("failed to create window icon")
    };

    let config = dioxus::desktop::Config::new()
        .with_window(
            dioxus::desktop::WindowBuilder::new()
                .with_title("Rubix")
                .with_inner_size(dioxus::desktop::tao::dpi::LogicalSize::new(480.0, 695.0))
                .with_min_inner_size(dioxus::desktop::tao::dpi::LogicalSize::new(400.0, 500.0))
                .with_resizable(true)
                .with_window_icon(Some(icon)),
        )
        .with_menu(None)
        .with_background_color((24, 26, 27, 255))
        .with_custom_index(custom_html.to_string());

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        dioxus::LaunchBuilder::desktop()
            .with_cfg(config)
            .launch(app);
    }));

    if let Err(e) = result {
        let msg = if let Some(s) = e.downcast_ref::<String>() {
            s.as_str()
        } else if let Some(s) = e.downcast_ref::<&str>() {
            s
        } else {
            "Unknown error"
        };

        #[cfg(windows)]
        {
            use std::ffi::OsStr;
            use std::os::windows::ffi::OsStrExt;
            extern "system" {
                fn MessageBoxW(
                    hwnd: isize,
                    text: *const u16,
                    caption: *const u16,
                    flags: u32,
                ) -> i32;
            }
            let text: Vec<u16> = OsStr::new(&format!(
                "Failed to initialize WebView2.\n\n{msg}\n\nMake sure Microsoft Edge WebView2 Runtime is installed."
            ))
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
            let caption: Vec<u16> = OsStr::new("Rubix")
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            unsafe {
                MessageBoxW(0, text.as_ptr(), caption.as_ptr(), 0x10);
            }
        }

        eprintln!("Rubix fatal error: {msg}");
        std::process::exit(1);
    }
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
