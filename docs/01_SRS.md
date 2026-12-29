# System Requirement Specification (SRS)
**Nama Proyek:** AVGet — Audio & Video Get (Rust + Iced + `yt-dlp`)  
**Versi Dokumen:** 1.3  
**Status:** Aktif (v0.2 — MVP + Redesign UI, Queue, History, Settings, Updater, CI Release)  

---

## 1. Gambaran Umum
Aplikasi ini adalah perangkat lunak desktop lintas platform (*cross-platform*) yang berfungsi sebagai antarmuka grafis (*GUI wrapper*) untuk utilitas terminal `yt-dlp`. Aplikasi dibangun sepenuhnya menggunakan bahasa pemrograman **Rust** dengan framework GUI **Iced** untuk menghasilkan performa tinggi, penggunaan memori yang rendah, serta antarmuka yang modern dan responsif.

---

## 2. Kebutuhan Fungsional (Functional Requirements)

Pengembangan fitur dibagi menjadi dua fase: **MVP (Fase 1)** untuk fungsionalitas inti dan **Lanjutan (Fase 2)** untuk peningkatan pengalaman pengguna.

| ID | Kategori | Deskripsi Kebutuhan | Prioritas |
| :--- | :--- | :--- | :--- |
| **FR-01** | Input & Validasi | Pengguna dapat memasukkan atau menempel (*paste*) URL video/playlist. Sistem memvalidasi format URL sebelum diproses. | MVP |
| **FR-02** | Fetch Metadata | Sistem mengambil informasi video (`yt-dlp --dump-json`) berupa judul, durasi, *channel*, *thumbnail*, dan daftar format/resolusi yang tersedia. | MVP |
| **FR-03** | Pemilihan Format | Pengguna dapat memilih jenis unduhan (Video + Audio seperti MP4/MKV, atau Audio saja seperti MP3/M4A/Opus) serta resolusi (360p hingga 4K). | MVP |
| **FR-04** | Pemilihan Lokasi | Pengguna dapat memilih direktori penyimpanan file melalui dialog folder bawaan OS (*native file picker*). | MVP |
| **FR-05** | Eksekusi & Progress | Sistem menjalankan unduhan secara *asynchronous* dan menampilkan *progress bar*, persentase, kecepatan unduh, ukuran file, serta estimasi waktu (*ETA*) secara *real-time*. | MVP |
| **FR-06** | Kontrol Proses | Pengguna dapat membatalkan (*cancel*) unduhan yang sedang berjalan dan menghentikan proses `yt-dlp` terkait secara bersih. | MVP |
| **FR-07** | Deteksi & Install/Update Dependensi | Sistem memeriksa ketersediaan binary `yt-dlp` dan `ffmpeg` saat aplikasi dibuka (prioritas: folder data aplikasi *managed*, *bundled*, lalu `PATH` sistem), menampilkan versi `yt-dlp` aktif, memberi peringatan jika tidak ditemukan, serta menyediakan tombol **Install / Update yt-dlp** dan **Install ffmpeg** langsung dari GUI (unduh binary resmi GitHub Releases ke folder data aplikasi + bersihkan cache). | MVP |
| **FR-08** | Antrean (Queue) | Pengguna dapat menambahkan banyak URL sekaligus ke dalam daftar antrean dengan batas jumlah unduhan paralel yang bisa diatur (1–5 bersamaan, default 3), kontrol **Pause / Resume** per item maupun **Pause All / Resume All** (berbasis `.part` resume `yt-dlp`), disertai ringkasan *Recent Queue* di halaman *Download* dan halaman *Queue* lengkap dengan *progress line* dan total kecepatan. | Aktif (v0.2) |
| **FR-09** | Playlist Picker & Subtitle | Pengguna dapat memilih video tertentu dari *playlist* (`--flat-playlist`, *Select All* / centang manual) untuk dimasukkan sekaligus ke antrean (Aktif); dukungan unduh/embed subtitle dan *thumbnail* tetap di tahap lanjutan. | Aktif sebagian |
| **FR-10** | Riwayat & Aksi Cepat | Sistem menyimpan riwayat unduhan secara lokal (`history.json` beserta timestamp & cache thumbnail lokal), menyediakan pencarian/filter riwayat, total ukuran unduhan, serta aksi cepat untuk langsung membuka file atau membuka folder tujuannya. | Aktif (v0.2) |
| **FR-11** | Pengaturan, Notifikasi & App Self-Update | Pengguna dapat mengubah tema (*Dark/Light*), mengaktifkan/menonaktifkan **Desktop Notifications** saat unduhan/antrean selesai, mengatur folder *default*, batas unduhan paralel, batas kecepatan (*rate limit*), memantau/memasang/memperbarui `yt-dlp` & `ffmpeg`, serta menerima popup notifikasi pembaruan aplikasi dan memperbarui binary langsung dari GUI (self-replace `$APPIMAGE` di Linux, silent upgrade installer Inno Setup `yt-downloader-setup-x86_64.exe` di Windows, dengan fallback ke halaman GitHub Releases). | Aktif (v0.2) |

---

## 3. Kebutuhan Non-Fungsional (Non-Functional Requirements)

1. **Performa & Responsivitas UI:**
   * Antarmuka Iced harus tetap berjalan mulus (target 60 FPS) dan tidak pernah membeku (*freeze*) saat mengambil metadata, mengunduh, atau melakukan *merging* video/audio.
   * Seluruh operasi I/O dan eksekusi *child process* wajib berjalan secara *asynchronous* di *background* (`tokio`).
2. **Efisiensi Memori:**
   * Penggunaan RAM aplikasi GUI saat kondisi *idle* dijaga di bawah 80 MB.
3. **Reliabilitas & Manajemen Proses:**
   * Jika aplikasi ditutup (normal maupun paksa), seluruh *child process* (`yt-dlp` dan `ffmpeg`) yang masih aktif harus dihentikan (*kill on drop*) agar tidak menjadi *orphan process* di latar belakang.
   * Kegagalan unduhan (koneksi putus, video privat, *geo-blocked*, atau `yt-dlp` kadaluarsa) harus ditangkap dari `stderr` dan ditampilkan sebagai pesan *error* yang jelas bagi pengguna.
4. **Keamanan (Pencegahan Command Injection):**
   * Argumen yang dikirim ke `yt-dlp` wajib diteruskan secara terpisah menggunakan array argumen (`Command::args`), tidak pernah digabungkan sebagai string mentah melalui *shell* (`sh -c` atau `cmd /C`).
5. **Portabilitas:**
   * Kode inti harus kompatibel lintas platform (Windows 10/11, Linux X11/Wayland, dan macOS) dengan abstraksi path sistem yang aman menggunakan `std::path::PathBuf`.

---

## 4. Arsitektur & Spesifikasi Teknis (Tech Stack)

Aplikasi menggunakan pola arsitektur **MVU (Model–View–Update)** bawaan Iced yang terhubung dengan *worker* asinkron:

* **Bahasa Pemrograman:** Rust (Edisi 2021 / 2024, kanal *stable*).
* **GUI Framework:** `iced` (dengan fitur `tokio`, `image`, dan `svg` untuk ikon vektor lintas platform).
* **Antarmuka Pengguna (UI):** Berbahasa Inggris dengan tata letak *Top Navigation Bar* (`Download`, `Queue <n>`, `History`, indikator versi, dan ikon `Settings`) serta konten rata tengah responsif: halaman *Download* 2 kolom (thumbnail 16:9 + metadata di kiri, kartu opsi Media Type/Format/Resolution/Save to/CTA dinamis di kanan, serta daftar *Recent Queue* di bawah), halaman *Queue* & *History* bergaya daftar *hairline* dengan metadata monospace, dan halaman *Settings* editorial 1 kolom. Tema *default* gelap (*neutral carbon* `#111214` + aksen *crimson* `#C92A35`) dengan opsi tema terang (*Light*).
* **Async Runtime:** `tokio` (`tokio::process::Command` dan `tokio::io::BufReader` untuk membaca `stdout`/`stderr` baris demi baris).
* **Parsing Data & Konfigurasi:** `serde` dan `serde_json` untuk mem-parsing output JSON dari `yt-dlp` serta menyimpan pengaturan/riwayat lokal.
* **Utilitas Sistem:**
  * `rfd` (*Rusty File Dialogs*) untuk dialog pilih folder bawaan OS.
  * `directories` untuk mengelola lokasi penyimpanan file konfigurasi/cache sesuai standar OS (`AppData`, `~/.config`, dll.).
  * `reqwest` (opsional) untuk mengunduh gambar *thumbnail* dari URL dan pembaruan binary `yt-dlp` dari GitHub Releases.
* **Dependensi Eksternal (Runtime):**
  * `yt-dlp` (ekstraktor media dan mesin unduh utama).
  * `ffmpeg` & `ffprobe` (penggabungan *stream* video+audio resolusi tinggi dan konversi format).

---

## 5. Spesifikasi Lingkungan (Hardware & Software)

| Komponen | Lingkungan Pengembangan (Developer) | Lingkungan Pengguna Akhir (End-User) |
| :--- | :--- | :--- |
| **Sistem Operasi** | Windows 10/11, Linux (Ubuntu/Arch/Fedora), atau macOS 12+ | Windows 10/11 (64-bit), Linux (x86_64/ARM64), macOS 12+ |
| **Toolchain / Runtime** | `rustup`, `cargo`, linker C (MSVC di Windows / `gcc` di Linux / Xcode CLT di macOS) | Tidak butuh instalasi Rust (1 binary executable + binary `yt-dlp` & `ffmpeg`) |
| **Prosesor (CPU)** | Quad-core atau lebih tinggi (mempercepat kompilasi Iced) | Dual-core 64-bit |
| **Memori (RAM)** | Minimal 8 GB (disarankan 16 GB saat kompilasi *debug/release*) | Minimal 2 GB RAM kosong |
| **Grafis (GPU)** | Mendukung Vulkan, DirectX 12, Metal, atau OpenGL | Mendukung akselerasi GPU dasar (Iced memiliki *fallback* CPU via `tiny-skia`) |
| **Penyimpanan** | Minimal 5 GB kosong (untuk folder `target/` hasil kompilasi) | ~25 MB untuk binary aplikasi ringan (`.AppImage` / `.exe`), ditambah ~150 MB bila mengunduh `yt-dlp` & `ffmpeg` dari GUI + ruang video |
| **Jaringan** | Koneksi internet (unduh crate dari `crates.io` dan pengujian) | Koneksi internet aktif |