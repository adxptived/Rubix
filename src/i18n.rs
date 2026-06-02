use std::sync::OnceLock;

static LANG: OnceLock<Language> = OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Language {
    En,
    Ru,
}

/// Initialize the language from system locale or config.
pub fn init(lang: Option<String>) {
    let language = match lang.as_deref() {
        Some("ru") | Some("ru_RU") => Language::Ru,
        _ => {
            // Try to detect from system locale
            if let Ok(locale) = std::env::var("LANG") {
                if locale.starts_with("ru") {
                    Language::Ru
                } else {
                    Language::En
                }
            } else {
                Language::En
            }
        }
    };
    let _ = LANG.set(language);
}

pub fn current() -> Language {
    *LANG.get().unwrap_or(&Language::En)
}

/// Get a localized string by key.
pub fn t(key: &str) -> &'static str {
    match current() {
        Language::Ru => ru(key),
        Language::En => en(key),
    }
}

fn en(key: &str) -> &'static str {
    match key {
        // URL bar
        "paste" => "Paste",
        "import" => "Import",
        "paste_tooltip" => "Paste a YouTube link from the clipboard",
        "import_tooltip" => "Import URLs from a .txt file (one URL per line)",
        "url_placeholder" => "Paste a YouTube link…",

        // States
        "ready_to_download" => "Ready to download",
        "paste_hint" => "Paste a YouTube video or playlist link above",
        "fetching_metadata" => "Fetching metadata…",
        "download_complete" => "Download complete!",
        "something_went_wrong" => "Something went wrong",
        "download_another" => "Download another",
        "open_folder" => "Open Folder",
        "retry" => "Retry",
        "copy_error" => "Copy error",
        "edit_url" => "Edit URL",
        "dismiss" => "Dismiss",

        // Buttons
        "download" => "Download",
        "cancel" => "Cancel",
        "pause" => "Pause",
        "resume" => "Resume",
        "download_again" => "Download again",

        // Options
        "mode" => "Mode",
        "video_audio" => "Video + Audio",
        "audio_only" => "Audio only",
        "video_only" => "Video only",
        "quality_format" => "Quality & Format",
        "save_to" => "Save to",
        "browse" => "Browse…",
        "subtitles" => "Sub",

        // Playlist
        "show_videos" => "Show videos",
        "hide_videos" => "Hide videos",
        "all" => "All",
        "none" => "None",

        // Queue
        "queue_history" => "Queue & history",
        "items" => "items",

        // Settings
        "settings" => "Settings",
        "appearance" => "Appearance",
        "theme" => "Theme",
        "downloads" => "Downloads",
        "embed_metadata" => "Embed metadata",
        "embed_metadata_desc" => "Write title, artist, and other tags into the file",
        "embed_thumbnail" => "Embed thumbnail",
        "embed_thumbnail_desc" => "Use the video thumbnail as cover art",
        "after_download" => "After download",
        "after_download_desc" => "Action when download completes",
        "do_nothing" => "Do nothing",
        "open_file" => "Open file",
        "auto_continue" => "Auto-continue",
        "auto_continue_desc" => "Automatically start next queued download",
        "concurrent_downloads" => "Concurrent downloads",
        "concurrent_desc" => "Maximum parallel downloads (1-5)",
        "max_retries" => "Max retries",
        "retries_desc" => "Automatic retries on failure (0-5)",
        "format_presets" => "Format Presets",
        "no_presets" => "No saved presets. Click \"Save as preset\" below to store your current settings.",
        "save_as_preset" => "Save current settings as preset",
        "preset_name" => "Preset name…",
        "save_preset_btn" => "Save as preset",
        "advanced" => "Advanced Settings",
        "advanced_desc" => "Configure proxy, speed limit, filename template, etc.",
        "proxy" => "Proxy Server",
        "proxy_desc" => "Route downloads through a proxy (HTTP/SOCKS5)",
        "speed_limit" => "Download speed limit",
        "speed_limit_desc" => "Limit speed to prevent connection saturation, e.g. 50K or 2M",
        "filename_template" => "Filename template",
        "filename_template_desc" => "Naming template for downloaded files using yt-dlp tags",
        "time_range" => "Download time range",
        "time_range_desc" => "Download a specific section only, e.g. *00:01:00-00:02:30",
        "subtitle_langs" => "Subtitle languages",
        "subtitle_langs_desc" => "Comma-separated language codes (e.g. en,ru) or 'all'",
        "system" => "System",
        "auto_update" => "Auto-update binaries",
        "auto_update_desc" => "Automatically check for yt-dlp updates on startup",
        "context_menu" => "Windows context menu",
        "context_menu_desc" => "Add \"Download with Rubix\" to the right-click menu",
        "check_updates" => "Check for updates",
        "refresh_tools" => "Refresh tools",
        "app_update" => "App update",
        "about" => "About",
        "author" => "Author",

        // Errors
        "invalid_url" => "Please enter a valid YouTube video or playlist link.",
        "no_urls_in_file" => "No valid YouTube URLs found in the file.",
        "file_read_error" => "Failed to read file",

        // Notifications
        "notification_complete" => "Download complete",

        // Already downloaded
        "already_downloaded" => "File already downloaded",

        // Misc
        "disabled" => "disabled",

        _ => "???",
    }
}

fn ru(key: &str) -> &'static str {
    match key {
        // URL bar
        "paste" => "Вставить",
        "import" => "Импорт",
        "paste_tooltip" => "Вставить ссылку из буфера обмена",
        "import_tooltip" => "Импорт URL из .txt файла (по одному URL на строку)",
        "url_placeholder" => "Вставьте ссылку YouTube…",

        // States
        "ready_to_download" => "Готов к загрузке",
        "paste_hint" => "Вставьте ссылку на видео или плейлист YouTube выше",
        "fetching_metadata" => "Получение метаданных…",
        "download_complete" => "Загрузка завершена!",
        "something_went_wrong" => "Что-то пошло не так",
        "download_another" => "Скачать другое",
        "open_folder" => "Открыть папку",
        "retry" => "Повторить",
        "copy_error" => "Копировать ошибку",
        "edit_url" => "Изменить URL",
        "dismiss" => "Закрыть",

        // Buttons
        "download" => "Скачать",
        "cancel" => "Отмена",
        "pause" => "Пауза",
        "resume" => "Продолжить",
        "download_again" => "Скачать снова",

        // Options
        "mode" => "Режим",
        "video_audio" => "Видео + Аудио",
        "audio_only" => "Только аудио",
        "video_only" => "Только видео",
        "quality_format" => "Качество и формат",
        "save_to" => "Сохранить в",
        "browse" => "Обзор…",
        "subtitles" => "Суб",

        // Playlist
        "show_videos" => "Показать видео",
        "hide_videos" => "Скрыть видео",
        "all" => "Все",
        "none" => "Ничего",

        // Queue
        "queue_history" => "Очередь и история",
        "items" => "элементов",

        // Settings
        "settings" => "Настройки",
        "appearance" => "Внешний вид",
        "theme" => "Тема",
        "downloads" => "Загрузки",
        "embed_metadata" => "Встроить метаданные",
        "embed_metadata_desc" => "Записать название, исполнителя и другие теги в файл",
        "embed_thumbnail" => "Встроить превью",
        "embed_thumbnail_desc" => "Использовать превью видео как обложку",
        "after_download" => "После загрузки",
        "after_download_desc" => "Действие после завершения загрузки",
        "do_nothing" => "Ничего не делать",
        "open_file" => "Открыть файл",
        "auto_continue" => "Авто-продолжение",
        "auto_continue_desc" => "Автоматически начинать следующую загрузку из очереди",
        "concurrent_downloads" => "Параллельные загрузки",
        "concurrent_desc" => "Максимум одновременных загрузок (1-5)",
        "max_retries" => "Максимум повторов",
        "retries_desc" => "Автоматические повторы при ошибке (0-5)",
        "format_presets" => "Пресеты формата",
        "no_presets" => "Нет сохранённых пресетов. Нажмите \"Сохранить как пресет\" ниже.",
        "save_as_preset" => "Сохранить текущие настройки как пресет",
        "preset_name" => "Название пресета…",
        "save_preset_btn" => "Сохранить пресет",
        "advanced" => "Расширенные настройки",
        "advanced_desc" => "Прокси, ограничение скорости, шаблон имени файла и др.",
        "proxy" => "Прокси-сервер",
        "proxy_desc" => "Маршрутизация загрузок через прокси (HTTP/SOCKS5)",
        "speed_limit" => "Ограничение скорости",
        "speed_limit_desc" => "Ограничение скорости, например 50K или 2M",
        "filename_template" => "Шаблон имени файла",
        "filename_template_desc" => "Шаблон именования файлов с тегами yt-dlp",
        "time_range" => "Диапазон времени",
        "time_range_desc" => "Скачать только часть, например *00:01:00-00:02:30",
        "subtitle_langs" => "Языки субтитров",
        "subtitle_langs_desc" => "Коды языков через запятую (например en,ru) или 'all'",
        "system" => "Система",
        "auto_update" => "Авто-обновление бинарников",
        "auto_update_desc" => "Автоматически проверять обновления yt-dlp при запуске",
        "context_menu" => "Контекстное меню Windows",
        "context_menu_desc" => "Добавить \"Скачать с Rubix\" в контекстное меню",
        "check_updates" => "Проверить обновления",
        "refresh_tools" => "Обновить инструменты",
        "app_update" => "Обновление приложения",
        "about" => "О программе",
        "author" => "Автор",

        // Errors
        "invalid_url" => "Введите корректную ссылку на видео или плейлист YouTube.",
        "no_urls_in_file" => "В файле не найдено корректных URL YouTube.",
        "file_read_error" => "Не удалось прочитать файл",

        // Notifications
        "notification_complete" => "Загрузка завершена",

        // Already downloaded
        "already_downloaded" => "Файл уже скачан",

        // Misc
        "disabled" => "отключено",

        _ => "???",
    }
}
