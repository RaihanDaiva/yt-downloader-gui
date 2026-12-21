# YouTube Downloader Desktop

Aplikasi desktop lintas platform (*cross-platform*) sebagai antarmuka grafis (*GUI wrapper*) untuk [`yt-dlp`](https://github.com/yt-dlp/yt-dlp), dibangun dengan **Rust** dan framework GUI **Iced**.

> **Status Proyek:** **v0.2-dev (MVP + Queue, History, Settings, & Redesign UI)** di branch `dev`. Lihat [`docs/01_SRS.md`](docs/01_SRS.md) untuk spesifikasi lengkap.

---

## Fitur

### Fase 1 — MVP
- [x] **Input & Validasi URL** — Memasukkan atau menempel URL video/playlist dengan validasi format sebelum diproses.
- [x] **Fetch Metadata** — Mengambil judul, durasi, *channel*, *thumbnail*, serta daftar format/resolusi via `yt-dlp --dump-json`.
- [x] **Pemilihan Format & Resolusi** — Mendukung Video + Audio (`MP4`/`MKV`, 360p–4K) atau Audio saja (`MP3`/`M4A`/`Opus`).
- [x] **Native Folder Picker** — Memilih lokasi penyimpanan menggunakan dialog folder bawaan OS.
- [x] **Unduhan Asinkron & Progress Real-Time** — Menampilkan *progress bar*, persentase, kecepatan unduh, ukuran file, dan ETA tanpa membekukan UI.
- [x] **Kontrol Proses** — Membatalkan unduhan dan menghentikan proses `yt-dlp`/`ffmpeg` secara bersih tanpa *orphan process*.
- [x] **Deteksi & Install/Update Dependensi** — Memeriksa `yt-dlp` dan `ffmpeg` (*managed* / *bundled* / `PATH`), menampilkan versi `yt-dlp`, serta tombol **Install / Update yt-dlp** dan **Install ffmpeg** langsung dari GUI.

### Fitur Aktif v0.2 (`FR-08`, `FR-10`, `FR-11` & Redesign UI)
- [x] **Antrean (Queue)** — Multi-URL dengan batas jumlah unduhan paralel yang dapat diatur (1–5) dan panel *Active Queue*.
- [x] **Riwayat & Aksi Cepat** — Menyimpan riwayat unduhan secara lokal (`history.json`) dengan tombol buka file atau buka folder tujuan.
- [x] **Pengaturan, Tema, & App Self-Update** — Tema *Dark/Light*, folder default, batas unduhan paralel, batas kecepatan (*rate limit*), serta pembaruan aplikasi otomatis langsung dari GUI (Linux `.AppImage` & Windows `.exe`).

### Roadmap Lanjutan
- [ ] **Playlist & Subtitle (`FR-09`)** — Memilih video tertentu dari *playlist*, serta unduh/embed subtitle dan *thumbnail*.

---

## Tech Stack & Arsitektur

Aplikasi menerapkan pola **MVU (*Model–View–Update*)** bawaan Iced dengan *worker* asinkron:

- **Bahasa:** Rust (edisi 2021 / 2024, kanal *stable*)
- **GUI:** [`iced`](https://iced.rs/)
- **Async Runtime:** [`tokio`](https://tokio.rs/)
- **Serialisasi:** `serde` & `serde_json`
- **Utilitas OS:** `rfd` (*file dialog*), `directories` (path config/cache), `reqwest` (opsional, untuk thumbnail & auto-update)
- **Mesin Media (Runtime):** `yt-dlp`, `ffmpeg`, `ffprobe`

---

## Prasyarat

### Pengguna Akhir (End-User)
- **OS:** Windows 10/11 (64-bit), Linux (x86_64/ARM64, X11/Wayland), atau macOS 12+
- **Hardware:** CPU dual-core 64-bit, RAM kosong minimal 2 GB, ruang penyimpanan ~150 MB (+ ruang file video)
- **Dependensi Runtime:** `yt-dlp` dan `ffmpeg` (tersedia di `PATH` sistem atau versi *bundled*)

### Pengembang (Developer)
- **Rust Toolchain:** `rustup` & `cargo` (kanal *stable*)
- **C Linker:** MSVC (Windows), `gcc` (Linux), atau Xcode Command Line Tools (macOS)
- **Hardware Disarankan:** CPU quad-core+, RAM minimal 8 GB (disarankan 16 GB), ruang kosong minimal 5 GB untuk `target/`
- **Binary Eksternal:** `yt-dlp`, `ffmpeg`, dan `ffprobe` di `PATH` untuk pengujian

---

## Unduh & Instalasi (End-User)

Binary rilis ringan (~15–25 MB) tersedia otomatis di halaman [GitHub Releases](https://github.com/RaihanDaiva/yt-downloader-gui/releases) setiap rilis tag `v*`:

- **Linux (`yt-downloader-x86_64.AppImage`):**
  ```bash
  chmod +x yt-downloader-x86_64.AppImage
  ./yt-downloader-x86_64.AppImage
  ```
  *(Mendukung pembaruan langsung dari menu **Settings → Application Update**, atau via Gear Lever / `AppImageUpdate`.)*
- **Windows (`yt-downloader-x86_64.exe`):**
  Unduh lalu jalankan langsung (tanpa perlu instalasi Rust). Jika muncul peringatan SmartScreen pada pembukaan pertama, klik **More info → Run anyway**.
- **Dependensi `yt-dlp` & `ffmpeg`:** Jika belum terpasang di sistem Anda, cukup klik **Install yt-dlp** dan **Install ffmpeg** (pada banner peringatan atau menu **Settings**) langsung dari dalam aplikasi.

---

## Memulai (Development)

```bash
# Clone repositori
git clone https://github.com/RaihanDaiva/yt-downloader-gui.git
cd yt-downloader-gui

# Jalankan aplikasi dalam mode debug
cargo run

# Build rilis
cargo build --release

# Cek format, lint, dan pengujian
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

---

## Dokumentasi

- [`docs/01_SRS.md`](docs/01_SRS.md) — *System Requirement Specification* (kebutuhan fungsional, non-fungsional, arsitektur, dan spesifikasi lingkungan).
- [`docs/02_Panduan_Git_Workflow.md`](docs/02_Panduan_Git_Workflow.md) — Panduan *branching*, alur merge, standar commit, dan *Document Change Management*.
- [`AGENT.md`](AGENT.md) — Panduan arsitektur, aturan keamanan/performa, dan kebijakan pembaruan dokumen untuk AI agent & kontributor.

---

## Kontribusi

Kontribusi dan saran sangat terbuka. Pastikan perubahan mengikuti ruang lingkup pada [`docs/01_SRS.md`](docs/01_SRS.md) serta aturan pengembangan di [`AGENT.md`](AGENT.md), dan perbarui kedua dokumen tersebut bila ada perubahan fitur atau arsitektur.

## Lisensi

Belum ditentukan (tambahkan file `LICENSE` saat proyek dipublikasikan).
