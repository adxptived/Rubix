# Rubix — YT Downloader (agents.md)

## Суть программы

**Rubix** — настольный GUI-загрузчик видео/аудио с YouTube на Rust (`dioxus` 0.6 + `tokio` + `yt-dlp` / `ffmpeg`).

### Основной сценарий
1. Вставка ссылки YouTube (авто-вставка / Paste / Ctrl+V / Find).
2. Параллельное получение метаданных (`yt-dlp`) и превью (YouTube CDN).
3. Выбор режима (Video+Audio / Audio / Video), качества, формата, папки сохранения.
4. Кнопка **Download** (прогресс через `mpsc`).
5. Возможность скачать превью отдельно ("Save thumbnail").

---

## Архитектура

```
src/
├── main.rs              — точка входа, tokio runtime, системные CJK шрифты
├── app.rs               — корневой `#[component]` Dioxus, вся UI-логика (signals, use_future, use_effect)
├── clipboard.rs         — чтение буфера обмена (arboard)
├── util.rs              — хелперы: URL, форматирование, thumbnail path (покрыты тестами)
├── queue.rs             — состояние очереди загрузок (DownloadJob, JobStatus, BinaryHealth)
├── core/
│   ├── download.rs      — запуск yt-dlp, парсинг прогресса, cancel_flag
│   ├── metadata.rs      — fetch_metadata (--dump-single-json --flat-playlist)
│   ├── binaries.rs      — поиск yt-dlp / ffmpeg, arch probe
│   └── update.rs        — self-update приложения (GitHub Releases API)
├── ui/
│   ├── options.rs       — DownloadOptions, DownloadMode
│   └── preview.rs       — модальное превью метаданных
└── windows/
    ├── context_menu.rs  — регистрация/снятие пункта контекстного меню Windows
    └── paste_watcher.rs — Win32-хук Ctrl+V (различает AltGr / раскладки)
```

---

## Тесты и сборка

### Тесты
```bash
cargo test
```

### Сборка
```bash
cargo build --release
```
Для работы собранного приложения рядом с исполняемым файлом в `bin/` должны находиться `yt-dlp.exe` и `ffmpeg.exe`.

---

## Важные замечания

- **Кодировка файлов:** Файл `src/app.rs` использует окончания строк **CRLF** и содержит UTF-8 эмодзи и CJK-символы (например, `⚙`). Любые правки необходимо сохранять исключительно в кодировке **UTF-8 без BOM** (UTF-8 without BOM), иначе не-ASCII символы превратятся в *mojibake*.
