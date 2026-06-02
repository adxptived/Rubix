use dioxus::prelude::*;
use crate::app_state::UpdateState;
use crate::config::AppConfig;
use crate::queue::BinaryHealth;
use crate::ui::options::DownloadOptions;

#[allow(non_snake_case)]
pub fn SettingsModal(
    mut show_settings: Signal<bool>,
    mut dark_mode: Signal<bool>,
    mut options: Signal<DownloadOptions>,
    mut config: Signal<AppConfig>,
    registered: Signal<bool>,
    mut show_advanced_settings: Signal<bool>,
    mut preset_name: Signal<String>,
    binary_health: Signal<BinaryHealth>,
    ytdlp_update: Signal<UpdateState>,
    app_update: Signal<UpdateState>,
    mut lang_version: Signal<u32>,
    on_toggle_context_menu: impl FnMut(MouseEvent) + 'static,
    on_ytdlp_check: impl FnMut(MouseEvent) + 'static,
    mut on_app_check: impl FnMut(MouseEvent) + 'static,
    mut on_app_install: impl FnMut(String) + 'static,
    on_refresh_tools: impl FnMut(MouseEvent) + 'static,
) -> Element {
    let _lv = *lang_version.read();
    let i = crate::i18n::t;
    let opt = options.read();
    let proxy_val = opt.proxy.clone().unwrap_or_default();
    let limit_rate_val = opt.limit_rate.clone().unwrap_or_default();
    let filename_template_val = opt.filename_template.clone();
    let download_sections_val = opt.download_sections.clone().unwrap_or_default();
    let subtitle_languages_val = opt.subtitle_languages.clone();
    drop(opt);

    // Pre-computed i18n strings
    let s_header     = format!("⚙  {}", i("settings"));
    let s_appear     = format!("🎨  {}", i("appearance"));
    let s_downloads  = format!("⬇  {}", i("downloads"));
    let s_presets    = format!("⚡  {}", i("format_presets"));
    let s_advanced   = format!("⚙️  {}", i("advanced"));
    let s_system     = format!("🖥  {}", i("system"));
    let s_app_upd    = format!("🚀  {}", i("app_update"));
    let s_about_sec  = format!("ℹ  {}", i("about"));
    let s_light      = format!("☀  {}", i("light"));
    let s_dark       = format!("🌙  {}", i("dark"));
    let s_save_pre   = format!("💾 {}", i("save_preset_btn"));
    let s_theme      = i("theme");
    let s_language   = i("language");
    let s_embed_meta = i("embed_metadata");
    let s_embed_meta_d = i("embed_metadata_desc");
    let s_embed_thumb = i("embed_thumbnail");
    let s_embed_thumb_d = i("embed_thumbnail_desc");
    let s_after_dl   = i("after_download");
    let s_after_dl_d = i("after_download_desc");
    let s_do_nothing = i("do_nothing");
    let s_open_file  = i("open_file");
    let s_open_folder = i("open_folder_option");
    let s_auto_cont  = i("auto_continue");
    let s_auto_cont_d = i("auto_continue_desc");
    let s_concurrent = i("concurrent_downloads");
    let s_concurrent_d = i("concurrent_desc");
    let s_retries    = i("max_retries");
    let s_retries_d  = i("retries_desc");
    let s_retries_dis = i("retries_disabled");
    let _s_no_presets = i("no_presets");
    let s_save_as    = i("save_as_preset");
    let _s_preset_name = i("preset_name");
    let _s_adv_desc   = i("advanced_desc");
    let s_proxy      = i("proxy");
    let _s_proxy_d    = i("proxy_desc");
    let s_speed      = i("speed_limit");
    let _s_speed_d    = i("speed_limit_desc");
    let s_fname      = i("filename_template");
    let _s_fname_d    = i("filename_template_desc");
    let s_timerange  = i("time_range");
    let _s_timerange_d = i("time_range_desc");
    let s_sublangs   = i("subtitle_langs");
    let _s_sublangs_d = i("subtitle_langs_desc");
    let s_auto_upd   = i("auto_update");
    let s_auto_upd_d = i("auto_update_desc");
    let s_ctx_menu   = i("context_menu");
    let s_ctx_menu_d = i("context_menu_desc");
    let s_check_upd  = i("check_updates");
    let s_done_check = i("done_check");
    let s_failed     = i("failed");
    let s_refresh    = i("refresh_tools");
    let s_bin_status = i("binaries_status");
    let s_ready      = i("ready");
    let s_missing    = i("missing");
    let _s_latest     = i("latest_release");
    let s_author     = i("author");

    rsx! {
        div {
            class: if *show_settings.read() { "modal-backdrop open" } else { "modal-backdrop" },
            onclick: move |_| show_settings.set(false),
            div {
                class: "modal-window",
                onclick: move |evt| evt.stop_propagation(),

                div {
                    class: "modal-header",
                    span { "{s_header}" }
                    button {
                        class: "modal-close",
                        onclick: move |_| show_settings.set(false),
                        "×"
                    }
                }

                div {
                    class: "modal-body",

                    // Appearance
                    div { class: "section-title", "{s_appear}" }
                    div {
                        class: "settings-row",
                        span { class: "settings-label", "{s_theme}" }
                        div {
                            class: "theme-buttons",
                            button {
                                class: if !*dark_mode.read() { "theme-btn active" } else { "theme-btn" },
                                title: "Switch to light theme",
                                onclick: move |_| {
                                    dark_mode.set(false);
                                    let mut c = config.write();
                                    c.dark_mode = false;
                                    let _ = c.save();
                                },
                                "{s_light}"
                            }
                            button {
                                class: if *dark_mode.read() { "theme-btn active" } else { "theme-btn" },
                                title: "Switch to dark theme",
                                onclick: move |_| {
                                    dark_mode.set(true);
                                    let mut c = config.write();
                                    c.dark_mode = true;
                                    let _ = c.save();
                                },
                                "{s_dark}"
                            }
                        }
                    }
                    div {
                        class: "settings-row",
                        span { class: "settings-label", "{s_language}" }
                        select {
                            class: "select-dropdown",
                            onchange: move |evt| {
                                let lang = evt.value();
                                crate::i18n::init(Some(lang));
                                lang_version.set(crate::i18n::version());
                            },
                            option { value: "en", selected: crate::i18n::current() == crate::i18n::Language::En, "English" }
                            option { value: "ru", selected: crate::i18n::current() == crate::i18n::Language::Ru, "Русский" }
                        }
                    }

                    div { class: "settings-divider" }

                    // Downloads
                    div { class: "section-title", "{s_downloads}" }
                    div {
                        class: "settings-row",
                        div {
                            class: "settings-info",
                            span { class: "settings-label", "{s_embed_meta}" }
                            span { class: "settings-desc", "{s_embed_meta_d}" }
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
                            span { class: "settings-label", "{s_embed_thumb}" }
                            span { class: "settings-desc", "{s_embed_thumb_d}" }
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
                                    span { class: "settings-label", "{s_after_dl}" }
                                    span { class: "settings-desc", "{s_after_dl_d}" }
                                }
                                select {
                                    class: "select-dropdown",
                                    title: "Choose what happens when a download finishes: do nothing, open the downloaded file, or open the output folder",
                                    onchange: move |evt| {
                                        config.write().post_download_action = evt.value();
                                    },
                                    option { value: "none", selected: action == "none" || action.is_empty(), "{s_do_nothing}" }
                                    option { value: "open_file", selected: action == "open_file", "{s_open_file}" }
                                    option { value: "open_folder", selected: action == "open_folder", "{s_open_folder}" }
                                }
                            }
                        }
                    }

                    // Auto-continue
                    div {
                        class: "settings-row",
                        div {
                            class: "settings-info",
                            span { class: "settings-label", "{s_auto_cont}" }
                            span { class: "settings-desc", "{s_auto_cont_d}" }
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
                                    span { class: "settings-label", "{s_concurrent}" }
                                    span { class: "settings-desc", "{s_concurrent_d}" }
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
                                    span { class: "settings-label", "{s_retries}" }
                                    span { class: "settings-desc", "{s_retries_d}" }
                                }
                                select {
                                    class: "select-dropdown",
                                    title: "Number of automatic retry attempts when a download fails due to network errors. Set to 0 to disable auto-retry. Manual retries from the queue are always available.",
                                    onchange: move |evt| {
                                        if let Ok(n) = evt.value().parse::<u32>() {
                                            config.write().max_retries = n.clamp(0, 5);
                                        }
                                    },
                                    option { value: "0", selected: retries == 0, "{s_retries_dis}" }
                                    option { value: "1", selected: retries == 1, "1" }
                                    option { value: "2", selected: retries == 2, "2" }
                                    option { value: "3", selected: retries == 3, "3" }
                                    option { value: "4", selected: retries == 4, "4" }
                                    option { value: "5", selected: retries == 5, "5" }
                                }
                            }
                        }
                    }

                    // Format Presets
                    div { class: "settings-divider" }
                    div { class: "section-title", "{s_presets}" }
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
                        span { class: "settings-label", "{s_save_as}" }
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
                                "{s_save_pre}"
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
                            span { class: "settings-label", "{s_advanced}" }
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
                                    span { class: "settings-label", "{s_proxy}" }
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
                                    span { class: "settings-label", "{s_speed}" }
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
                                    span { class: "settings-label", "{s_fname}" }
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
                                    span { class: "settings-label", "{s_timerange}" }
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
                                    span { class: "settings-label", "{s_sublangs}" }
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
                    div { class: "section-title", "{s_system}" }
                    {
                        let auto_update = config.read().auto_update_binaries;
                        rsx! {
                            div {
                                class: "settings-row",
                                div {
                                    class: "settings-info",
                                    span { class: "settings-label", "{s_auto_upd}" }
                                    span { class: "settings-desc", "{s_auto_upd_d}" }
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
                                span { class: "settings-label", "{s_ctx_menu}" }
                                span { class: "settings-desc", "{s_ctx_menu_d}" }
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
                                        span { class: "status-badge status-success", "{s_done_check}" }
                                    },
                                    UpdateState::Error(e) => rsx! {
                                        span { class: "status-badge status-danger", title: "{e}", "{s_failed}" }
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
                                "{s_check_upd}"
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
                                span { class: "settings-label", "{s_bin_status}" }
                                button {
                                    class: "btn",
                                    onclick: on_refresh_tools,
                                    "{s_refresh}"
                                }
                            }
                            div {
                                class: "tool-health-details",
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
                                            if health.yt_dlp.available { "{s_ready}" } else { "{s_missing}" }
                                        }
                                    }
                                }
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
                                            if health.ffmpeg.available { "{s_ready}" } else { "{s_missing}" }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    div { class: "settings-divider" }

                    // App update
                    div { class: "section-title", "{s_app_upd}" }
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
                                            onclick: move |evt| on_app_check(evt),
                                            "{s_check_upd}"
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
                    div { class: "section-title", "{s_about_sec}" }
                    div {
                        class: "settings-row",
                        span { class: "settings-label", "{s_author}" }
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
