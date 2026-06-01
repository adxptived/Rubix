# Rubix Bug Audit & Plan

Found during code audit on 2026-06-01. Sorted by priority.

---

## P0 — Fix immediately (broken user-facing behavior)

### 1. Post-download "Open file" fails silently
**File:** `src/app.rs:660-684`
**Problem:** Код собирает имя файла как `{sanitized_title}.{ext}` и проверяет `exists()`. Но yt-dlp применяет свою санитизацию и может добавлять суффиксы (ID видео, формат). Итоговое имя файла не совпадает с ожидаемым — "Open file" не работает.
**Fix:** Парсить stdout yt-dlp для получения реального пути (`--print after_move:filepath`) вместо угадывания имени.

### 2. Self-update: batch script сломан на путях с `!`
**File:** `src/core/update.rs:224-245`
**Problem:** Batch-скрипт использует `%VAR%` внутри `if` блока без `setlocal enabledelayedexpansion`. Переменная `%RETRIES%` не обновляется в цикле. Пути с `!` ломают expansion.
**Fix:** Добавить `setlocal enabledelayedexpansion` и использовать `!VAR!` синтаксис.

### 3. Metadata fetch без общего таймаута
**File:** `src/core/metadata.rs:51-81`
**Problem:** `cmd.output().await` может висеть бесконечно если yt-dlp зависнет. Есть `--socket-timeout 15`, но сам процесс не ограничен.
**Fix:** Обернуть в `tokio::time::timeout(Duration::from_secs(60), cmd.output())`.

---

## P1 — Fix soon (incorrect behavior, edge cases)

### 4. Debounced config save — гонка с самим собой
**File:** `src/app.rs:554-571`
**Problem:** Каждое изменение `output_dir` спавнит новый async task с 500ms задержкой. При быстром изменении (выбор папки) создаются несколько задач, все пишут конфиг — last-write-wins гонка.
**Fix:** Использовать cancellation token (`tokio::select!` + `CancellationToken`) чтобы отменять предыдущий task при новом изменении.

### 5. Self-update cleanup unreachable
**File:** `src/core/update.rs:140-142`
**Problem:** `std::fs::remove_file(&new_exe)` после `swap_and_restart()` никогда не выполняется, т.к. `swap_and_restart` вызывает `process::exit(0)`.
**Fix:** Удалить мёртвый код или переместить очистку в batch-скрипт (уже частично там).

### 6. Тесты модифицируют APPDATA — гонки при параллельном запуске
**File:** `src/config.rs:188`
**Problem:** `std::env::set_var("APPDATA", ...)` влияет на все параллельные тесты, вызывая flaky failures.
**Fix:** Использовать `serial_test` crate или инжектить путь к конфигу через параметр.

### 7. Context menu command не экранирует `%` в пути
**File:** `src/windows/context_menu.rs:10-11`
**Problem:** Если путь к exe содержит `%`, registry-команда сломается (`%V` раскроется неправильно).
**Fix:** Экранировать `%` как `%%` в registry command value.

---

## P2 — Nice to have (minor issues, polish)

### 8. Cancellation latency до 250ms
**File:** `src/core/download.rs:43`
**Problem:** Cancel flag проверяется раз в 250ms. Кнопка Cancel ощущается "ватной".
**Fix:** Уменьшить `POLL_INTERVAL` до 50-100ms или использовать `tokio::select!`.

### 9. Theme JS injection — потенциальная уязвимость
**File:** `src/app.rs:575-579`
**Problem:** `format!("document.documentElement.className = '{}';", mode)` — сейчас безопасно (литералы "dark"/"light"), но паттерн опасный.
**Fix:** Использовать константу вместо интерполяции.

### 10. Redundant `extract_youtube_id` вызов
**File:** `src/util.rs:89-95`
**Problem:** URL парсится дважды — сначала `is_some()` проверка, потом `if let Some(id)`.
**Fix:** Сразу использовать `if let Some(id) = extract_youtube_id(trimmed)`.

### 11. `std::process::exit(0)` после `launch()` — мёртвый код
**File:** `src/main.rs:109`
**Problem:** `launch()` блокирует до закрытия окна и сам обрабатывает выход. Строка `process::exit(0)` не выполняется.
**Fix:** Удалить или оставить как страховку с комментарием.

### 12. Semver парсер принимает мусор
**File:** `src/core/update.rs:54-76`
**Problem:** "1.2.3.4.5" принимается (лишние части игнорируются), "1" → "1.0.0".
**Fix:** Строгая валидация: ровно 3 компонента, каждый — число.

---

## Status

| # | Bug | Priority | Status |
|---|-----|----------|--------|
| 1 | Open file post-download | P0 | done |
| 2 | Batch script delayed expansion | P0 | done |
| 3 | Metadata fetch timeout | P0 | done |
| 4 | Config save race | P1 | done |
| 5 | Unreachable cleanup code | P1 | done |
| 6 | Test APPDATA race | P1 | done |
| 7 | Context menu % escaping | P1 | done |
| 8 | Cancel latency | P2 | done |
| 9 | Theme JS injection | P2 | done |
| 10 | Redundant URL parse | P2 | done |
| 11 | Dead process::exit | P2 | done |
| 12 | Semver parser | P2 | done |
