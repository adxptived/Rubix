use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};

static LANG: AtomicU8 = AtomicU8::new(0);
static VERSION: AtomicU32 = AtomicU32::new(0);

#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(u8)]
pub enum Language {
    En = 0,
    Ru = 1,
}

/// Initialize or switch the language.
///
/// Safe to call multiple times — the last call wins. This lets the
/// settings modal switch language at runtime without restarting.
pub fn init(lang: Option<String>) {
    let language = match lang.as_deref() {
        Some("ru") | Some("ru_RU") => Language::Ru,
        _ => {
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
    LANG.store(language as u8, Ordering::Relaxed);
    VERSION.fetch_add(1, Ordering::Relaxed);
}

pub fn current() -> Language {
    match LANG.load(Ordering::Relaxed) {
        1 => Language::Ru,
        _ => Language::En,
    }
}

/// Monotonically increasing counter bumped on every language change.
///
/// Dioxus components read this via a `Signal<u32>` so the entire UI
/// tree re-renders when the user switches language in settings.
pub fn version() -> u32 {
    VERSION.load(Ordering::Relaxed)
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
        "subtitles_tooltip" => "Download subtitles: fetch and embed all available subtitle tracks",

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
        "settings_esc" => "Settings (Esc to close)",
        "appearance" => "Appearance",
        "theme" => "Theme",
        "light" => "Light",
        "dark" => "Dark",
        "light_theme_tooltip" => "Switch to light theme",
        "dark_theme_tooltip" => "Switch to dark theme",
        "language" => "Language",
        "downloads" => "Downloads",
        "embed_metadata" => "Embed metadata",
        "embed_metadata_desc" => "Write title, artist, and other tags into the file",
        "embed_metadata_tooltip" => "Embed metadata: writes video title, uploader, date and other tags into the file's metadata (requires ffmpeg)",
        "embed_thumbnail" => "Embed thumbnail",
        "embed_thumbnail_desc" => "Use the video thumbnail as cover art",
        "embed_thumbnail_tooltip" => "Embed thumbnail: sets the video's thumbnail as cover art in the file (requires ffmpeg for audio formats)",
        "after_download" => "After download",
        "after_download_desc" => "Action when download completes",
        "after_download_tooltip" => "Choose what happens when a download finishes: do nothing, open the downloaded file, or open the output folder",
        "do_nothing" => "Do nothing",
        "open_file" => "Open file",
        "open_folder_option" => "Open folder",
        "auto_continue" => "Auto-continue",
        "auto_continue_desc" => "Automatically start next queued download",
        "auto_continue_tooltip" => "Auto-continue: when enabled, queued downloads start automatically after metadata is fetched — no need to click Download for each one",
        "concurrent_downloads" => "Concurrent downloads",
        "concurrent_desc" => "Maximum parallel downloads (1-5)",
        "concurrent_tooltip" => "Set how many downloads can run at the same time. Higher values download faster but use more bandwidth. Requires Auto-continue to be enabled for automatic queue processing.",
        "max_retries" => "Max retries",
        "retries_desc" => "Automatic retries on failure (0-5)",
        "retries_tooltip" => "Number of automatic retry attempts when a download fails due to network errors. Set to 0 to disable auto-retry. Manual retries from the queue are always available.",
        "retries_disabled" => "0 (disabled)",
        "format_presets" => "Format Presets",
        "no_presets" => "No saved presets. Click \"Save as preset\" below to store your current settings.",
        "save_as_preset" => "Save current settings as preset",
        "save_preset_tooltip" => "Save the current mode, format, quality, codec and other settings as a named preset for quick switching later",
        "preset_name" => "Preset name…",
        "save_preset_btn" => "Save as preset",
        "delete_preset" => "Delete preset",
        "preset_label" => "Preset:",
        "advanced" => "Advanced Settings",
        "advanced_desc" => "Configure proxy, speed limit, filename template, etc.",
        "proxy" => "Proxy Server",
        "proxy_desc" => "Route downloads through a proxy (HTTP/SOCKS5)",
        "proxy_tooltip" => "Proxy server URL. Supports HTTP and SOCKS5 proxies. Format: protocol://host:port (e.g. socks5://127.0.0.1:1080 or http://proxy.example.com:8080). Leave empty for direct connection.",
        "speed_limit" => "Download speed limit",
        "speed_limit_desc" => "Limit speed to prevent connection saturation, e.g. 50K or 2M",
        "speed_limit_tooltip" => "Maximum download speed. Use K for kilobytes/s or M for megabytes/s (e.g. 500K = 500 KB/s, 2M = 2 MB/s). Leave empty for unlimited speed.",
        "filename_template" => "Filename template",
        "filename_template_desc" => "Naming template for downloaded files using yt-dlp tags",
        "filename_template_tooltip" => "yt-dlp output template. Common tags: %(title)s = video title, %(ext)s = file extension, %(uploader)s = channel name, %(upload_date)s = date, %(resolution)s = resolution. Must end with .%(ext)s",
        "time_range" => "Download time range",
        "time_range_desc" => "Download a specific section only, e.g. *00:01:00-00:02:30",
        "subtitle_langs" => "Subtitle languages",
        "subtitle_langs_desc" => "Comma-separated language codes (e.g. en,ru) or 'all'",
        "system" => "System",
        "auto_update" => "Auto-update binaries",
        "auto_update_desc" => "Automatically check for yt-dlp updates on startup",
        "auto_update_tooltip" => "When enabled, Rubix checks for yt-dlp updates on startup and downloads the latest version automatically. Keeps your downloads working with the newest YouTube features.",
        "context_menu" => "Windows context menu",
        "context_menu_desc" => "Add \"Download with Rubix\" to the right-click menu",
        "context_menu_tooltip" => "Adds a 'Download with Rubix' option to the Windows right-click context menu on files and folders. When enabled, you can right-click any folder and start a download directly.",
        "check_updates" => "Check for updates",
        "check_updates_tooltip" => "Check GitHub for the latest yt-dlp release and download it if a newer version is available. This fixes most download issues caused by YouTube changes.",
        "refresh_tools" => "Refresh tools",
        "binaries_status" => "Binaries status",
        "ready" => "Ready",
        "missing" => "Missing",
        "done_check" => "Done ✓",
        "failed" => "Failed",
        "app_update" => "App update",
        "latest_release" => "You're on the latest semver release. Release checksum verification is reported only when upstream publishes a checksum asset.",
        "about" => "About",
        "author" => "Author",

        // Download progress
        "starting" => "Starting...",
        "cancelling" => "Cancelling…",
        "preparing" => "Preparing…",
        "speed" => "Speed",
        "size" => "Size",
        "paused" => "Paused",
        "resuming" => "Resuming...",
        "resumed_by_user" => "Download resumed by user",

        // History / queue items
        "download_failed" => "Download failed",
        "download_cancelled" => "Download cancelled.",
        "retry_download" => "Retry download",
        "retry_metadata" => "Retry metadata",

        // Keyboard shortcuts
        "paste_fetch" => "Paste & fetch",
        "fetch_after_typing" => "Fetch after typing",

        // Thumbnail
        "save_preview_tooltip" => "Click to save the preview image",
        "saved_check" => "Saved ✓",
        "save_thumbnail" => "Save thumbnail",
        "retry_thumbnail" => "Retry thumbnail",
        "import_urls" => "Import URLs from file",
        "open_in_browser" => "Open in browser",
        "copy_link" => "Copy link",

        // Playlist items
        "preview_video" => "Preview this video",
        "quick_download" => "Quick download with current settings",

        // Done state
        "download_again_section" => "Download again",

        // Diagnostics
        "copy" => "Copy",
        "close" => "Close",
        "diagnostics" => "Diagnostics",

        // Errors
        "invalid_url" => "Please enter a valid YouTube video or playlist link.",
        "clipboard_invalid" => "Clipboard does not contain a valid YouTube link.",
        "no_urls_in_file" => "No valid YouTube URLs found in the file.",
        "file_read_error" => "Failed to read file",
        "import_file_title" => "Import YouTube URLs from file",

        // Notifications
        "notification_complete" => "Download complete",

        // Already downloaded
        "already_downloaded" => "File already downloaded",

        // Misc
        "disabled" => "disabled",
        "video" => "Video",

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
        "subtitles_tooltip" => "Скачать субтитры: загрузить и встроить все доступные дорожки субтитров",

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
        "settings_esc" => "Настройки (Esc для закрытия)",
        "appearance" => "Внешний вид",
        "theme" => "Тема",
        "light" => "Светлая",
        "dark" => "Тёмная",
        "light_theme_tooltip" => "Переключить на светлую тему",
        "dark_theme_tooltip" => "Переключить на тёмную тему",
        "language" => "Язык",
        "downloads" => "Загрузки",
        "embed_metadata" => "Встроить метаданные",
        "embed_metadata_desc" => "Записать название, исполнителя и другие теги в файл",
        "embed_metadata_tooltip" => "Встроить метаданные: записывает название, автора, дату и другие теги в метаданные файла (требует ffmpeg)",
        "embed_thumbnail" => "Встроить превью",
        "embed_thumbnail_desc" => "Использовать превью видео как обложку",
        "embed_thumbnail_tooltip" => "Встроить превью: устанавливает превью видео как обложку файла (требует ffmpeg для аудио-форматов)",
        "after_download" => "После загрузки",
        "after_download_desc" => "Действие после завершения загрузки",
        "after_download_tooltip" => "Выберите действие после завершения загрузки: ничего, открыть файл или открыть папку",
        "do_nothing" => "Ничего не делать",
        "open_file" => "Открыть файл",
        "open_folder_option" => "Открыть папку",
        "auto_continue" => "Авто-продолжение",
        "auto_continue_desc" => "Автоматически начинать следующую загрузку из очереди",
        "auto_continue_tooltip" => "Авто-продолжение: при включении загрузки из очереди начинаются автоматически после получения метаданных — не нужно нажимать «Скачать» для каждой",
        "concurrent_downloads" => "Параллельные загрузки",
        "concurrent_desc" => "Максимум одновременных загрузок (1-5)",
        "concurrent_tooltip" => "Укажите, сколько загрузок может идти одновременно. Большее значение — быстрее, но использует больше трафика. Требуется включённое авто-продолжение.",
        "max_retries" => "Максимум повторов",
        "retries_desc" => "Автоматические повторы при ошибке (0-5)",
        "retries_tooltip" => "Количество автоматических повторов при ошибке из-за сетевых проблем. Установите 0 для отключения. Ручные повторы из очереди доступны всегда.",
        "retries_disabled" => "0 (отключено)",
        "format_presets" => "Пресеты формата",
        "no_presets" => "Нет сохранённых пресетов. Нажмите \"Сохранить как пресет\" ниже.",
        "save_as_preset" => "Сохранить текущие настройки как пресет",
        "save_preset_tooltip" => "Сохранить текущий режим, формат, качество, кодек и другие настройки как именованный пресет для быстрого переключения",
        "preset_name" => "Название пресета…",
        "save_preset_btn" => "Сохранить пресет",
        "delete_preset" => "Удалить пресет",
        "preset_label" => "Пресет:",
        "advanced" => "Расширенные настройки",
        "advanced_desc" => "Прокси, ограничение скорости, шаблон имени файла и др.",
        "proxy" => "Прокси-сервер",
        "proxy_desc" => "Маршрутизация загрузок через прокси (HTTP/SOCKS5)",
        "proxy_tooltip" => "URL прокси-сервера. Поддерживаются HTTP и SOCKS5. Формат: протокол://хост:порт (напр. socks5://127.0.0.1:1080). Оставьте пустым для прямого соединения.",
        "speed_limit" => "Ограничение скорости",
        "speed_limit_desc" => "Ограничение скорости, например 50K или 2M",
        "speed_limit_tooltip" => "Максимальная скорость загрузки. K = КБ/с, M = МБ/с (напр. 500K = 500 КБ/с, 2M = 2 МБ/с). Пустое = без ограничения.",
        "filename_template" => "Шаблон имени файла",
        "filename_template_desc" => "Шаблон именования файлов с тегами yt-dlp",
        "filename_template_tooltip" => "Шаблон вывода yt-dlp. Теги: %(title)s = название, %(ext)s = расширение, %(uploader)s = канал, %(upload_date)s = дата, %(resolution)s = разрешение. Должен заканчиваться на .%(ext)s",
        "time_range" => "Диапазон времени",
        "time_range_desc" => "Скачать только часть, например *00:01:00-00:02:30",
        "subtitle_langs" => "Языки субтитров",
        "subtitle_langs_desc" => "Коды языков через запятую (например en,ru) или 'all'",
        "system" => "Система",
        "auto_update" => "Авто-обновление бинарников",
        "auto_update_desc" => "Автоматически проверять обновления yt-dlp при запуске",
        "auto_update_tooltip" => "При включении Rubix проверяет обновления yt-dlp при запуске и скачивает последнюю версию автоматически.",
        "context_menu" => "Контекстное меню Windows",
        "context_menu_desc" => "Добавить \"Скачать с Rubix\" в контекстное меню",
        "context_menu_tooltip" => "Добавляет «Скачать с Rubix» в контекстное меню Windows. Позволяет начать загрузку прямо из проводника.",
        "check_updates" => "Проверить обновления",
        "check_updates_tooltip" => "Проверить GitHub на наличие новой версии yt-dlp и скачать её, если доступна. Исправляет большинство проблем с загрузкой.",
        "refresh_tools" => "Обновить инструменты",
        "binaries_status" => "Статус бинарников",
        "ready" => "Готов",
        "missing" => "Отсутствует",
        "done_check" => "Готово ✓",
        "failed" => "Ошибка",
        "app_update" => "Обновление приложения",
        "latest_release" => "Установлена последняя версия. Проверка контрольной суммы доступна, если upstream публикует файл с хешем.",
        "about" => "О программе",
        "author" => "Автор",

        // Download progress
        "starting" => "Запуск...",
        "cancelling" => "Отмена…",
        "preparing" => "Подготовка…",
        "speed" => "Скорость",
        "size" => "Размер",
        "paused" => "Приостановлено",
        "resuming" => "Возобновление...",
        "resumed_by_user" => "Загрузка возобновлена пользователем",

        // History / queue items
        "download_failed" => "Загрузка не удалась",
        "download_cancelled" => "Загрузка отменена.",
        "retry_download" => "Повторить загрузку",
        "retry_metadata" => "Повторить метаданные",

        // Keyboard shortcuts
        "paste_fetch" => "Вставить и загрузить",
        "fetch_after_typing" => "Загрузить после ввода",

        // Thumbnail
        "save_preview_tooltip" => "Нажмите для сохранения превью",
        "saved_check" => "Сохранено ✓",
        "save_thumbnail" => "Сохранить превью",
        "retry_thumbnail" => "Повторить превью",
        "import_urls" => "Импорт URL из файла",
        "open_in_browser" => "Открыть в браузере",
        "copy_link" => "Копировать ссылку",

        // Playlist items
        "preview_video" => "Превью этого видео",
        "quick_download" => "Быстрая загрузка с текущими настройками",

        // Done state
        "download_again_section" => "Скачать снова",

        // Diagnostics
        "copy" => "Копировать",
        "close" => "Закрыть",
        "diagnostics" => "Диагностика",

        // Errors
        "invalid_url" => "Введите корректную ссылку на видео или плейлист YouTube.",
        "clipboard_invalid" => "В буфере обмена нет корректной ссылки YouTube.",
        "no_urls_in_file" => "В файле не найдено корректных URL YouTube.",
        "file_read_error" => "Не удалось прочитать файл",
        "import_file_title" => "Импорт URL YouTube из файла",

        // Notifications
        "notification_complete" => "Загрузка завершена",

        // Already downloaded
        "already_downloaded" => "Файл уже скачан",

        // Misc
        "disabled" => "отключено",
        "video" => "Видео",

        _ => "???",
    }
}
