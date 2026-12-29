# AGENT.md

Panduan kerja untuk AI agent dan kontributor pada proyek **AVGet (Audio & Video Get)** (Rust + Iced + `yt-dlp`).

## 1. Gambaran Proyek
Aplikasi desktop lintas platform (*Windows, Linux, macOS*) yang menjadi GUI *wrapper* untuk `yt-dlp`, dibangun dengan **Rust** dan framework GUI **Iced**.

Sumber kebenaran (*source of truth*) untuk kebutuhan fungsional, non-fungsional, dan spesifikasi teknis ada di [`docs/01_SRS.md`](docs/01_SRS.md).

## 2. Kebijakan Living Document (Pembaruan SRS & AGENT.md)
Baik `docs/01_SRS.md` maupun `AGENT.md` adalah **dokumen hidup** yang **wajib diperbarui seiring proses pengembangan**:

- **Perbarui `docs/01_SRS.md`** setiap kali ada perubahan atau penambahan kebutuhan fitur, prioritas fase, keputusan arsitektur, dependensi utama, atau batasan teknis (termasuk pembaruan versi/status dokumen bila relevan).
- **Perbarui `AGENT.md`** setiap kali struktur direktori, modul, perintah *build/test/lint*, konvensi kode, atau alur kerja berubah (misalnya saat `Cargo.toml`, `src/`, dan *test suite* mulai dibuat).
- Jangan biarkan kode menyimpang dari SRS atau panduan ini; jika implementasi menuntut perubahan desain, sinkronkan dokumen pada iterasi yang sama.

## 3. Ruang Lingkup & Prioritas Pengembangan
Ikuti pembagian fase pada `docs/01_SRS.md`—selesaikan **Fase 1 (MVP)** terlebih dahulu kecuali diminta sebaliknya:

- **Fase 1 — MVP (`FR-01`–`FR-07`) — Selesai:**
  1. Input & validasi URL video/playlist (`FR-01`).
  2. Fetch metadata via `yt-dlp --dump-json` (judul, durasi, channel, thumbnail, format/resolusi) (`FR-02`).
  3. Pemilihan format (Video+Audio: MP4/MKV; Audio: MP3/M4A/Opus) dan resolusi (360p–4K) (`FR-03`).
  4. Pemilihan folder tujuan dengan *native file picker* (`FR-04`).
  5. Unduhan asinkron dengan *progress bar*, persentase, kecepatan, ukuran file, dan ETA *real-time* (`FR-05`).
  6. Pembatalan (*cancel*) unduhan yang menghentikan proses `yt-dlp` secara bersih (`FR-06`).
  7. Deteksi binary `yt-dlp` dan `ffmpeg` (*managed* app-data, *bundled*, atau `PATH`), tampilkan versi `yt-dlp`, status *Up to date* / *Install* / *Update* langsung dari GUI (`FR-07`).
  - Bahasa antarmuka GUI: **Bahasa Inggris**.
- **Aktif (v0.2 — `FR-08`, `FR-10`, `FR-11` + Redesign UI & Release CI):**
  - Antrean (*queue*) multi-URL dengan batas unduhan paralel (1–5), kontrol Pause/Resume & Pause All, serta daftar *Recent Queue* (`FR-08`).
  - Riwayat unduhan persisten (`history.json` + timestamp + cache thumbnail), pencarian/filter riwayat, total ukuran, & aksi cepat buka file/folder (`FR-10`).
  - Playlist Picker (`--flat-playlist`, pilih sebagian / *Select All* lalu masukkan ke antrean sekaligus) (`FR-09`).
  - Pengaturan tema (*Dark/Light*), **Desktop Notifications** saat unduhan/antrean selesai, folder default, batas paralel, *rate limit* (`-r`), **Install `ffmpeg`**, serta popup & **In-App Self-Updater** untuk Linux AppImage & Windows Setup Installer (`FR-11`).
  - Desain UI *Top Navigation Bar* responsif (palet karbon gelap + aksen crimson) + aset ikon aplikasi + workflow rilis `.github/workflows/release.yml`.
- **Lanjutan (Ditunda):**
  - Unduh/embed subtitle & cover thumbnail (`FR-09`).

## 4. Arsitektur & Tech Stack
- **Pola Arsitektur:** MVU (*Model–View–Update*) bawaan `iced` dengan *worker* asinkron.
- **Bahasa:** Rust (edisi 2021/2024, kanal *stable*).
- **Crate Utama:**
  - `iced` (fitur `tokio`, `image`, `svg`).
  - `tokio` (`tokio::process::Command`, `tokio::io::BufReader` untuk streaming `stdout`/`stderr` per baris).
  - `serde` & `serde_json` (parsing output JSON `yt-dlp`, simpan konfigurasi & riwayat).
  - `rfd` (*native file dialog* pemilihan folder).
  - `directories` (lokasi config/cache standar OS).
  - `reqwest` (opsional: unduh thumbnail & pembaruan binary `yt-dlp`).
- **Dependensi Runtime Eksternal:** `yt-dlp`, `ffmpeg`, `ffprobe`.

## 5. Aturan Wajib (Non-Functional & Keamanan)
Setiap perubahan kode harus mematuhi batasan berikut:

1. **Jangan Blokir UI:** Seluruh I/O jaringan/disk dan eksekusi *child process* wajib berjalan asinkron di `tokio`. UI Iced harus tetap responsif (target 60 FPS) dan penggunaan RAM *idle* dijaga `< 80 MB`.
2. **Pencegahan Command Injection:** Teruskan semua argumen ke `yt-dlp` / `ffmpeg` secara terpisah melalui `Command::arg` / `Command::args`. **Dilarang** mengeksekusi command string mentah lewat shell (`sh -c`, `cmd /C`, dll.).
3. **Manajemen Child Process Bersih:** Aktifkan `kill_on_drop(true)` dan pastikan aksi *cancel* maupun penutupan aplikasi menghentikan seluruh proses `yt-dlp` dan `ffmpeg` agar tidak meninggalkan *orphan process*.
4. **Penanganan Error yang Jelas:** Tangkap `stderr` dari `yt-dlp`/`ffmpeg` (misalnya koneksi putus, video privat, *geo-blocked*, atau `yt-dlp` kadaluarsa) dan tampilkan pesan yang mudah dipahami pengguna.
5. **Portabilitas Lintas Platform:** Gunakan `std::path::PathBuf` untuk path dan hindari ketergantungan pada perilaku khusus satu OS (target: Windows 10/11, Linux X11/Wayland, macOS 12+).

## 6. Struktur Proyek & Perintah Kerja
Struktur proyek (Rust edisi `2024` + `iced 0.14` + `tokio` + `serde`/`serde_json` + `rfd` + `reqwest`):

```text
.
├── Cargo.toml
├── Cargo.lock
├── build.rs           # Menyematkan assets/icon.ico pada build Windows (winresource)
├── .gitignore
├── README.md
├── AGENT.md
├── .github/
│   └── workflows/
│       └── release.yml        # CI build rilis Linux .AppImage (+ zsync) & Windows Setup Installer (.exe)
├── packaging/
│   └── windows/
│       └── installer.iss      # Skrip Inno Setup (per-user install, Start Menu & Desktop shortcut)
├── assets/
│   ├── icon.svg               # Ikon vektor aplikasi (Linux AppImage / sumber aset)
│   ├── icon.png               # Ikon 256x256 runtime window Iced (include_bytes!)
│   ├── icon.ico               # Ikon multi-ukuran untuk Windows .exe
│   └── yt-downloader.desktop  # Desktop entry standar Linux / AppImage
├── docs/
│   ├── 01_SRS.md
│   ├── 02_Panduan_Git_Workflow.md
│   └── perubahan SRS/
└── src/
    ├── main.rs        # MVU Iced 0.14 (Top Nav Bar, Download, Queue + Pause/Resume, History + Filter, Settings)
    ├── deps.rs        # FR-07: Deteksi yt-dlp & ffmpeg, cek versi terbaru, & installer/updater yt-dlp & ffmpeg
    ├── updater.rs     # FR-11: Cek rilis & self-updater aplikasi (Linux AppImage / Windows Setup silent upgrade)
    ├── url.rs         # FR-01: Validasi URL & proteksi option injection
    ├── metadata.rs    # FR-02, FR-03 & FR-09: Parser JSON video & playlist (--flat-playlist), format/resolusi, estimasi ukuran, args builder, thumbnail fetch
    ├── notify.rs      # FR-11: Notifikasi desktop native lintas OS (notify-send / osascript / PowerShell Toast)
    ├── download.rs    # FR-05 & FR-06: Progress parser, stderr classifier, async download stream (kill_on_drop)
    ├── storage.rs     # FR-10 & FR-11: Persistensi settings.json & history.json, cache thumbnail, timestamp, open file/folder
    ├── theme.rs       # Palet warna (Neutral Carbon + Crimson / Light) & styling komponen Iced
    └── icons.rs       # Ikon SVG inline lintas platform
```

Perintah verifikasi standar sebelum commit ke `dev`:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```
