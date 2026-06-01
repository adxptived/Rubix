<p align="center">
  <img src="assets/icon.png" alt="Rubix" width="256" />
</p>

<h1 align="center">Rubix</h1>

<p align="center">
  Desktop YouTube downloader built with Rust, Dioxus & yt-dlp
</p>

## Features

- **Video & Audio** — download as Video+Audio, Audio-only, or Video-only
- **Playlist support** — fetch metadata and select individual items
- **Quality selection** — choose resolution (up to best available) and audio bitrate
- **Format presets** — save and switch between download configurations
- **Concurrent downloads** — configurable parallel download queue
- **Auto-paste** — Ctrl+V global hotkey and Windows context menu integration
- **Post-download actions** — automatically open file or folder after download
- **Self-update** — app and yt-dlp auto-update from GitHub Releases (SHA256 verified)
- **Thumbnail preview** — fetch and save video thumbnails before downloading
- **Dark/Light theme** — toggle between dark and light modes

## Requirements

- Windows 10/11
- `yt-dlp.exe` and `ffmpeg.exe` in the `bin/` folder next to the executable (managed via Settings)

## Build from source

```bash
# Prerequisites: Rust toolchain (rustup)
git clone https://github.com/adxptived/Rubix.git
cd Rubix

# Debug build
cargo build

# Release build (optimized)
cargo build --release
```

The compiled binary is at `target/release/yt-downloader.exe`. Place `yt-dlp.exe` and `ffmpeg.exe` in a `bin/` folder next to it.

## Usage

1. Paste a YouTube URL into the input field (or press Ctrl+V)
2. Wait for metadata to load — thumbnail and video info appear
3. Choose download mode, quality, and format
4. Select output directory
5. Click **Download**

### Context menu

Register the Windows right-click context menu in **Settings** → toggle **Context menu**. Once registered, right-click any folder → *Rubix* to launch with that folder as the output directory and the clipboard URL pre-filled.

### Keyboard shortcuts

| Key | Action |
|-----|--------|
| `Ctrl+V` | Paste URL and fetch metadata |
| `Enter` | Fetch metadata after typing |
| `Escape` | Close settings / exit app |

## Architecture

```
src/
├── main.rs              — entry point, tokio runtime, window setup
├── app.rs               — root Dioxus component, all UI logic
├── clipboard.rs         — clipboard reading (arboard)
├── config.rs            — persistent config (%APPDATA%/Rubix/config.toml)
├── queue.rs             — download queue state (DownloadJob, JobStatus)
├── util.rs              — URL parsing, formatting, thumbnail paths
├── core/
│   ├── download.rs      — yt-dlp process, progress parsing, cancellation
│   ├── metadata.rs      — fetch video/playlist metadata (--dump-single-json)
│   ├── binaries.rs      — locate yt-dlp/ffmpeg, architecture detection
│   └── update.rs        — self-update (GitHub Releases + SHA256)
├── ui/
│   ├── options.rs       — DownloadOptions, DownloadMode
│   └── preview.rs       — metadata preview modal
└── windows/
    ├── context_menu.rs  — Windows shell context menu registration
    └── paste_watcher.rs — global Ctrl+V hook (Win32 API)
```

## Testing

```bash
cargo test
```

## License

[MIT](LICENSE)
