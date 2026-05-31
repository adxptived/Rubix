# Rubix — YT Downloader (agents.md)

## Суть программы

**Rubix** — настольный GUI-загрузчик видео/аудио с YouTube, написанный на Rust
с использованием фреймворка `egui` / `eframe`. Оболочка над `yt-dlp` + `ffmpeg`.

### Основной сценарий
1. Пользователь вставляет ссылку YouTube (авто-вставка / Paste / Ctrl+V / Find).
2. При вставке нового URL — старая ссылка и метаданные автоматически очищаются.
3. Приложение параллельно получает метаданные (через yt-dlp) и превью (через YouTube CDN).
4. Показывает тег `[VIDEO]` или `[PLAYLIST] • N videos` с раскрывающимся списком видео.
5. Для плейлистов: превью берётся из `meta.thumbnail` или из первого видео в списке.
6. Пользователь выбирает режим, качество, формат, папку сохранения.
7. Можно скачать превью кнопкой "Save thumbnail".
8. Нажимает "Download" — прогресс в реальном времени через `mpsc` канал.
9. По завершении — "Open Folder".

---

## Архитектура

```
src/
├── main.rs              — точка входа, tokio runtime; окно 520×760
├── app.rs               — вся UI-логика (YtDownloaderApp, eframe::App)
├── clipboard.rs         — чтение буфера обмена (arboard)
├── theme.rs             — дизайн-токены + apply_visuals (egui 0.27)
├── util.rs              — чистые хелперы: URL, форматирование, thumbnail path (покрыты тестами)
├── core/
│   ├── download.rs      — запуск yt-dlp, парсинг прогресса, cancel_rx
│   ├── metadata.rs      — fetch_metadata (--dump-single-json --flat-playlist), fetch_thumbnail
│   ├── update.rs        — check_for_updates / run_self_update (GitHub Releases API)
│   └── ffmpeg.rs        — (placeholder)
├── ui/
│   └── options.rs       — DownloadOptions, DownloadMode
└── windows/
    └── context_menu.rs  — регистрация/снятие пункта контекстного меню Windows
```

### Асинхронность
- Весь I/O в `tokio::spawn`.
- Связь UI ↔ задачи через `mpsc::Sender<AppMessage>` + `ctx.request_repaint()`.
- Отмена загрузки: `tokio::sync::oneshot` (cancel_rx).

---

## Шрифты (CJK поддержка)

В `main.rs::setup_fonts()` загружаются системные шрифты Windows:

| Приоритет | Путь | Покрытие |
|-----------|------|----------|
| 1 | `C:/Windows/Fonts/msyh.ttc` | Microsoft YaHei — CJK + символы |
| 2 | `C:/Windows/Fonts/yugothm.ttc` | Yu Gothic (японский) |
| 3 | `C:/Windows/Fonts/malgun.ttf` | Malgun Gothic (корейский) |
| Symbol | `C:/Windows/Fonts/seguisym.ttf` | Segoe UI Symbol — иконки |

---

## Настройки (Settings)

Модальный оверлей с затемнением фона. Закрывается по клику на фон / кнопке X / Escape.
Двойное нажатие ⛭ не ломает меню (флаг `settings_toggled_this_frame`).

### Секции

#### Appearance
- Тема (Dark / Light)
- Язык субтитров (ComboBox — 12 языков с CJK именами)

#### Downloads
- Embed metadata — `.on_hover_text` с описанием
- Embed thumbnail — `.on_hover_text`
- Max concurrent (Slider 1–8) — `.on_hover_text`

#### Advanced
| Поле | Описание | Tooltip |
|------|----------|---------|
| Filename template | yt-dlp -o шаблон | Примеры: `%(title)s.%(ext)s`, `%(uploader)s - %(title)s.%(ext)s`, `%(upload_date)s %(title)s.%(ext)s`, `%(playlist_index)02d - %(title)s.%(ext)s` |
| Speed limit | Ограничение скорости | Формат: `500K`, `2M`, `1G`. Пусто = без ограничений |
| Proxy | Прокси-сервер | Пример: `socks5://127.0.0.1:1080` |

#### System
- Windows Context Menu (reg/unreg)
- Update yt-dlp

#### App Update
- Кнопка "Check for updates" → вызывает `core::update::check_for_updates()` (GitHub Releases API)
- Если новая версия: кнопка "Download & install" → `run_self_update()` → `.bat` + exit
- Состояния: Idle / Checking / Available(v) / UpToDate / Downloading / Done / Error

---

## Главный экран (Ready state)

### Тег типа контента
```
[VIDEO]               — одиночное видео
[PLAYLIST] • N videos — плейлист
```

### Превью
- Для видео: URL строится из ID (`i.ytimg.com/vi/{id}/maxresdefault.jpg`) — параллельно до метаданных
- Для плейлистов: берётся `meta.thumbnail` или thumbnail первого видео в entries
- Кнопка **"Save thumbnail"** сохраняет JPEG в output_dir

### Список видео плейлиста
`CollapsingHeader` с `ScrollArea` — показывает нумерованный список с длительностями

### Контролы
- Режим: Video+Audio / Audio only / Video only
- Video quality: Best / 4K / 1440p / 1080p / 720p / 480p
- Audio quality: Best / 320 / 192 / 128 / 96 kbps
- Format: mp4/mkv/webm или mp3/m4a/wav/opus/flac
- Subtitles checkbox (язык из Settings)
- Output folder + Browse...
- Кнопка **Download** (200×40)

### Поведение при вставке URL
- Paste / Ctrl+V / авто-вставка: **всегда заменяет** старый URL + очищает метаданные + авто-запускает Fetch
- Кнопка Paste: заменяет URL без авто-фетча (нужно нажать Find или Enter)

---

## DownloadOptions (src/ui/options.rs)

| Поле | Тип | Дефолт |
|------|-----|--------|
| mode | DownloadMode | VideoAndAudio |
| format | String | "mp4" |
| video_quality | String | "best" |
| audio_quality | String | "best" |
| codec | String | "best" |
| output_dir | String | current_dir |
| embed_metadata | bool | true |
| embed_thumbnail | bool | true |
| download_subtitles | bool | false |
| limit_rate | Option\<String\> | None |
| proxy | Option\<String\> | None |
| filename_template | String | "%(title)s.%(ext)s" |
| download_sections | Option\<String\> | None |
| language | String | "en" |
| max_concurrent | u8 | 2 |

---

## AppMessage (src/app.rs)

| Вариант | Откуда | Описание |
|---------|--------|----------|
| MetadataFetched(VideoMetadata) | metadata::fetch_metadata | Успешные метаданные |
| FetchError(String) | metadata::fetch_metadata | Ошибка |
| ThumbnailFetched(ColorImage, Vec\<u8\>) | spawn_thumbnail_fetch | Текстура + сырые байты |
| DownloadProgress(ProgressUpdate) | download::start_download | % загрузки |
| DownloadComplete | download::start_download | Успех |
| DownloadError(String) | download::start_download | Ошибка |
| UpdateCheckResult(Result\<Option\<String\>, String\>) | update::check_for_updates | Результат проверки |
| UpdateApplyResult(Result\<(), String\>) | update::run_self_update | Результат обновления |

---

## Ускорение получения метаданных

`yt-dlp` вызывается с:
```
--dump-single-json --flat-playlist --socket-timeout 15 --no-warnings
```
Thumbnail-fast-path: сразу строит URL через YouTube CDN без ожидания yt-dlp.

---

## Тесты

### Запуск
```bash
# Все e2e + unit тесты (рекомендуется):
cargo test --test e2e_logic

# Только unit-тесты внутри src/util.rs:
cargo test --test e2e_logic util::tests
```

### Список (tests/e2e_logic.rs + src/util.rs)
| Тест | Что проверяет |
|------|---------------|
| e2e_url_to_watch_and_thumbnail | Полный путь: URL → id → watch_url + thumbnail_url |
| e2e_rejects_non_youtube | Отклонение невалидных URL |
| e2e_playlist_entry_links | Построение ссылок для каждого видео плейлиста |
| e2e_long_title_never_overflows | clamp_title: длинный заголовок не вылезает за карточку |
| e2e_thumbnail_filename_is_safe_and_unique | sanitize_filename + thumbnail_save_path без коллизий |
| e2e_duration_formatting_matches_ui | format_duration совпадает с тем, что видит пользователь |
| e2e_quality_labels | pretty_video / pretty_audio |
| e2e_ctrl_v_works_on_any_keyboard_layout | Ctrl+V на любой раскладке (RU/EN) через is_paste_shortcut |
| util::tests::* | 13 unit-тестов всех хелперов в src/util.rs |

**Раскладко-независимая вставка:** `util::is_paste_shortcut` принимает Ctrl/Cmd+V
по логической ИЛИ физической клавише V. На русской раскладке логическая клавиша —
«м», но физическая остаётся V, поэтому Ctrl+V работает. `clipboard::read_clipboard`
сам обрезает пробелы/переводы строк — call sites не дублируют `.trim()`.

---

## Сборка

```bash
cargo build           # debug
cargo build --release # → target/release/yt-downloader.exe (~12.5 MB)
```

### Runtime зависимости (рядом с .exe)
- `bin/yt-dlp.exe`
- `bin/ffmpeg.exe` (опционально)
