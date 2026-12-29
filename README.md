# AVGet (Audio & Video Get)

A lightweight, cross-platform desktop GUI for [`yt-dlp`](https://github.com/yt-dlp/yt-dlp) to download audio and video from YouTube, TikTok, Instagram, X, SoundCloud, and 1,000+ other sites—built with **Rust** and the **Iced** GUI framework.

> **Current Release:** `v0.4.0` — Pre-built binaries are available on [GitHub Releases](https://github.com/RaihanDaiva/yt-downloader-gui/releases).

![AVGet Desktop](docs/screenshots/download-view.jpg)

---

## Features

- **Universal URL Input & Validation** — Paste or enter video or playlist URLs from YouTube, TikTok, Instagram, X, SoundCloud, and other `yt-dlp`-supported platforms with upfront validation before fetching.
- **Metadata & Thumbnail Preview** — Retrieves video title, channel, duration, thumbnail, and available resolutions via `yt-dlp --dump-json`, revealing download options once metadata is ready.
- **Flexible Formats & Resolutions** — Download Video + Audio (`MP4`, `MKV` from 360p up to 4K) or Audio Only (`MP3`, `M4A`, `Opus`).
- **Native Folder Picker** — Choose your output directory through the OS native folder dialog.
- **Async Downloads & Clean Cancellation** — Streams real-time progress (percentage, speed, file size, and ETA) without freezing the UI, and terminates `yt-dlp`/`ffmpeg` cleanly on cancel without leaving orphan processes.
- **Download Queue** — Manage multiple downloads concurrently with configurable parallel slots (1–5), per-item **Pause / Resume** and **Pause All / Resume All**, and a **Recent Queue** feed on the Download screen.
- **Persistent History & Quick Actions** — Stores download history locally (`history.json` with relative timestamps and cached thumbnails), with live search filtering and one-click **Open File** and **Open Folder** actions.
- **Settings & Themes** — Toggle between Dark and Light themes, set a default download folder, adjust parallel download limits, and cap download speed (rate limit).
- **In-App Dependency Management** — Detects `yt-dlp` and `ffmpeg` across managed, bundled, and system `PATH` locations, with one-click **Install / Update yt-dlp** and **Install ffmpeg** actions directly inside the app.
- **In-App Self-Updater** — Checks GitHub Releases and updates the application in place on Linux (`.AppImage`) and Windows (silent Setup upgrade).

### Planned

- **Playlist & Subtitle Support (`FR-09`)** — Selective playlist item downloads along with subtitle and thumbnail downloading/embedding.

---

## Download & Installation

Pre-built binaries (~15–25 MB) are published automatically on the [GitHub Releases](https://github.com/RaihanDaiva/yt-downloader-gui/releases) page for each `v*` tag:

- **Linux (`yt-downloader-x86_64.AppImage`):**
  ```bash
  chmod +x yt-downloader-x86_64.AppImage
  ./yt-downloader-x86_64.AppImage
  ```
  Supports in-app updates via **Settings → Application Update**, as well as Gear Lever or `AppImageUpdate`.
- **Windows (`yt-downloader-setup-x86_64.exe`):**
  Download and run the Setup installer (per-user install, no Administrator privileges required; automatically creates Start Menu and Desktop shortcuts and registers an uninstaller). If Windows SmartScreen appears on first launch, click **More info → Run anyway**. In-app updates via **Settings → Application Update** upgrade the installation silently.
- **`yt-dlp` & `ffmpeg` Dependencies:**
  If either tool is not already installed on your system, click **Install yt-dlp** or **Install ffmpeg** from the warning banner or **Settings** to install them into the app's local data directory.

---

## Tech Stack & Architecture

The application follows Iced's **MVU (Model–View–Update)** architecture with asynchronous workers:

- **Language:** Rust (edition 2024, stable)
- **GUI:** [`iced`](https://iced.rs/) `0.14` (`tokio`, `image`, `svg`)
- **Async Runtime:** [`tokio`](https://tokio.rs/)
- **Serialization:** `serde` & `serde_json`
- **OS & Networking Utilities:** `rfd` (native file dialogs), `reqwest` (`rustls`, for thumbnails, dependency downloads, and self-updates), `winresource` (Windows `.ico` embedding)
- **Runtime Media Engine:** `yt-dlp`, `ffmpeg`, `ffprobe`

---

## Requirements

### End-User

- **OS:** Windows 10/11 (64-bit), Linux (x86_64 / ARM64, X11 or Wayland), or macOS 12+
- **Hardware:** Dual-core 64-bit CPU, at least 2 GB free RAM, ~150 MB disk space (plus space for downloaded media)
- **Runtime Dependencies:** `yt-dlp` and `ffmpeg` (from system `PATH` or installed in-app)

### Developer

- **Rust Toolchain:** `rustup` & `cargo` (stable)
- **Build Tools:** C linker (MSVC on Windows, `gcc` on Linux, or Xcode Command Line Tools on macOS) and `cmake` (required by `aws-lc-sys` via `reqwest`)
- **Recommended Hardware:** Quad-core+ CPU, 8 GB+ RAM (16 GB recommended), at least 5 GB free disk space for `target/`
- **External Binaries:** `yt-dlp`, `ffmpeg`, and `ffprobe` available in `PATH` (or installed in-app) for testing

---

## Building from Source

```bash
# Clone the repository
git clone https://github.com/RaihanDaiva/yt-downloader-gui.git
cd yt-downloader-gui

# Run in debug mode
cargo run

# Build a release binary
cargo build --release

# Format check, lint, and tests
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

---

## Documentation

The project specification and workflow guides are currently maintained in Indonesian:

- [`docs/01_SRS.md`](docs/01_SRS.md) — System Requirement Specification (functional/non-functional requirements, architecture, and environment specs).
- [`docs/02_Panduan_Git_Workflow.md`](docs/02_Panduan_Git_Workflow.md) — Branching strategy, merge flow, commit conventions, and Document Change Management.
- [`AGENT.md`](AGENT.md) — Architecture guide, security/performance rules, and living-document policy for contributors and AI agents.

---

## Contributing

Contributions and suggestions are welcome. Please keep changes aligned with [`docs/01_SRS.md`](docs/01_SRS.md) and [`AGENT.md`](AGENT.md), and update those documents whenever features or architecture change.

## License

TBD (add a `LICENSE` file when publishing under a chosen license).
