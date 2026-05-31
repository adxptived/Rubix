# Rubix — YT Downloader (agents.md)

## Суть программы

**Rubix** — настольный GUI-загрузчик видео/аудио с YouTube на Rust (`egui` / `eframe` + `yt-dlp` / `ffmpeg`).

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
├── app.rs               — вся UI-логика (YtDownloaderApp, eframe::App)
├── clipboard.rs         — чтение буфера обмена (arboard)
├── theme.rs             — дизайн-токены (светлая/тёмная тема)
├── util.rs              — хелперы: URL, форматирование, thumbnail path (покрыты тестами)
├── core/
│   ├── download.rs      — запуск yt-dlp, парсинг прогресса, cancel_rx
│   ├── metadata.rs      — fetch_metadata (--dump-single-json --flat-playlist)
│   ├── update.rs        — self-update приложения (GitHub Releases API)
│   └── ffmpeg.rs        — (placeholder)
├── ui/
│   └── options.rs       — DownloadOptions, DownloadMode
└── windows/
    └── context_menu.rs  — регистрация/снятие пункта контекстного меню Windows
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
