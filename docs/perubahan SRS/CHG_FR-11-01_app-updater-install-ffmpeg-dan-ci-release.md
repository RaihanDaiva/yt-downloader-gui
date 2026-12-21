# Document Change Record — CHG_FR-11-01

- **ID Perubahan:** `CHG_FR-11-01`
- **Referensi SRS:** `FR-07`, `FR-11`, Bagian 5 (Spesifikasi Lingkungan) pada [`docs/01_SRS.md`](../01_SRS.md)
- **Tanggal:** 2026-12-21
- **Versi SRS:** `1.2` → `1.3`

## Ringkasan Perubahan
1. **Distribusi Ringan via GitHub Actions (`.github/workflows/release.yml`):**
   - Build otomatis saat push tag `v*` menghasilkan **Linux `yt-downloader-x86_64.AppImage`** (+ `.zsync` untuk *delta update*) di runner `ubuntu-22.04` dan **Windows `yt-downloader-x86_64.exe`** di runner `windows-latest` (~15–25 MB tanpa membundel `ffmpeg` ke dalam file rilis).
   - Menambahkan `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` dan flag `CREATE_NO_WINDOW` agar Windows `.exe` berjalan tanpa jendela konsol hitam.
2. **Tombol Install `ffmpeg` di GUI (`FR-07`):**
   - Menambahkan `install_ffmpeg()` di `src/deps.rs` untuk mengunduh build statis resmi `yt-dlp/FFmpeg-Builds` (`tar.xz` di Linux, `.zip` di Windows) secara *streaming* ke disk, mengekstrak `ffmpeg` & `ffprobe` ke folder data aplikasi (`managed_bin_dir`), dan memverifikasinya dengan `-version`.
3. **In-App Self-Updater (`FR-11` — `src/updater.rs`):**
   - Memeriksa versi rilis terbaru dari redirect `releases/latest` (tanpa rate-limit GitHub API).
   - Mendukung *self-replace* otomatis untuk Linux AppImage (menimpa `$APPIMAGE` atomik) dan Windows `.exe` (rename `.old` + hapus saat startup berikutnya), lengkap dengan tombol **Restart Now** dan *fallback* membuka halaman GitHub Releases jika berjalan dalam mode dev atau folder *read-only*.
