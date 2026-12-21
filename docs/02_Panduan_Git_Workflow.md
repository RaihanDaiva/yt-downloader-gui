# Panduan Git Workflow (Solo Developer)

**Proyek:** YouTube Downloader Desktop (Rust + Iced + `yt-dlp`)  
**Tech Stack:** Rust, Iced (GUI / MVU), Tokio (Async Worker), `yt-dlp`, `ffmpeg`

---

## 1. Mode Pengembangan

Proyek ini dikerjakan secara mandiri (**Solo Developer** — `<Nama Developer>`) yang menangani seluruh lapisan aplikasi (UI Iced, Core `yt-dlp`/Tokio, serta System/Packaging).

Seluruh proses pengembangan fitur, perbaikan bug, dan pembaruan dokumen dilakukan langsung di branch **`dev`**, sementara branch **`main`** dijaga khusus untuk versi stabil/rilis.

---

## 2. Struktur Cabang (_Branching Structure_)

Cukup menggunakan 2 cabang utama agar alur kerja solo dev cepat dan sederhana:

```text
main (Kode Stabil / Rilis)
 │
 └── dev (Pengembangan Semua Fitur, Fix, & Docs)
```

### Keterangan Setiap Cabang:

1. **`main` (Stabil / Rilis)**
   - Hanya berisi kode yang sudah teruji, stabil, dan siap dirilis.
   - **Jangan melakukan pengembangan harian langsung di `main`.**
2. **`dev` (Cabang Pengembangan Utama)**
   - Cabang kerja harian tempat seluruh fitur (UI, Core, System), perbaikan bug, dan pembaruan dokumen dikerjakan serta di-commit langsung.

---

## 3. Alur Kerja & Penggabungan Kode (_Merge Flow_)

```text
[dev] (Commit fitur, fix, docs harian) ──► [main] (Rilis + Git Tag)
```

### Tahap 1: Pengembangan Harian di `dev`

Pastikan selalu berada di branch `dev` sebelum mulai bekerja:

```bash
git checkout dev
git pull origin dev
```

Setelah menyelesaikan satu perubahan kecil/fitur yang jelas, jalankan pengecekan lokal lalu commit langsung ke `dev`:

```bash
cargo fmt --check
cargo clippy
cargo test

git add .
git commit -m "feat(core): implementasi parser JSON metadata dari yt-dlp"
git push origin dev
```

### Tahap 2: Rilis `dev` ke `main` (+ Tag Versi)

Dilakukan saat milestone tercapai (misalnya penyelesaian **Fase 1 — MVP** atau rilis versi baru) setelah pengujian penuh di `dev` (`cargo test` dan uji jalankan `cargo run`) dinyatakan lolos:

```bash
git checkout main
git pull origin main
git merge --no-ff dev
git tag -a v0.1.0 -m "Release v0.1.0 (MVP)"
git push origin main --tags

# Kembali ke dev untuk melanjutkan pengembangan berikutnya
git checkout dev
```

---

## 4. Standar Pesan Commit (_Commit Message Convention_)

Karena semua pekerjaan masuk langsung ke `dev`, disiplin menggunakan **Conventional Commits** penting agar riwayat perubahan tetap rapi dan mudah ditelusuri:

```text
<tipe>(<scope>): <deskripsi singkat perubahan>
```

### Tipe yang Diperbolehkan:

- **`feat`** : Penambahan fitur atau komponen baru
- **`fix`** : Perbaikan bug / error
- **`refactor`** : Merapikan struktur kode tanpa mengubah fungsionalitas
- **`style`** : Perubahan gaya tampilan, formatting (`cargo fmt`), atau tema tanpa mengubah logika
- **`test`** : Penambahan atau perbaikan unit/integration test
- **`docs`** : Perubahan file dokumentasi (`.md`, SRS, `AGENT.md`, diagram, dsb.)
- **`chore`** : Konfigurasi dependensi (`Cargo.toml`), build tools, CI, dsb.

### Contoh Riil:

```bash
git commit -m "feat(ui): buat tampilan pemilihan format video dan resolusi"
git commit -m "feat(core): implementasi parser JSON metadata dari yt-dlp --dump-json"
git commit -m "feat(sys): tambah deteksi binary yt-dlp dan ffmpeg saat startup"
git commit -m "fix(core): pastikan child process berhenti bersih saat unduhan dibatalkan"
git commit -m "fix(ui): cegah blocking UI saat memuat gambar thumbnail"
git commit -m "docs(srs): perbarui kebutuhan fungsional fitur antrean"
git commit -m "docs(agent): sinkronkan struktur direktori dan perintah cargo"
```

---

## 5. Aturan Penting Solo Development

1. **Dilarang Force Push ke `main` & `dev`:**  
   Jangan gunakan `git push --force` pada `main` atau `dev` agar riwayat commit dan rilis tetap aman.
2. **Commit Kecil & Terfokus (_Atomic Commit_):**  
   Karena tidak memakai branch fitur terpisah, pecah commit per perubahan logis (satu commit = satu tugas/perbaikan) agar mudah di-*revert* bila diperlukan.
3. **Pencegahan File Sampah (`.gitignore`):**  
   Pastikan file/folder berikut **tidak pernah** ter-commit:
   - `target/` (artefak hasil kompilasi Rust)
   - Binary eksternal berukuran besar (`yt-dlp`, `ffmpeg`, `ffprobe`) yang diunduh lokal
   - File video/audio hasil uji coba unduhan (`.mp4`, `.mkv`, `.webm`, `.mp3`, `.m4a`, `.opus`, `.part`)
   - File konfigurasi lokal, cache thumbnail, atau log sementara
4. **Cek Kualitas Sebelum Push / Rilis:**  
   Setelah proyek Rust diinisialisasi, jalankan `cargo fmt --check`, `cargo clippy`, dan `cargo test` sebelum push ke `dev` maupun merge ke `main`.
5. **Sinkronkan Dokumen Hidup:**  
   Setiap perubahan fitur, arsitektur, atau struktur kode yang signifikan harus disertai pembaruan [`docs/01_SRS.md`](01_SRS.md) dan [`AGENT.md`](../AGENT.md).

---

## 6. Document Change Management

Document Change Management digunakan untuk mencatat perubahan terhadap spesifikasi, kebutuhan, dan keputusan sistem yang telah disepakati serta selesai diimplementasikan (sejalan dengan kebijakan *living document* pada [`AGENT.md`](../AGENT.md)).

### 6.1. Penyimpanan dan Penamaan File

Seluruh dokumen CHG disimpan dalam satu direktori:

`docs/perubahan SRS/`

Format penamaan file:

`CHG_[ID-KEBUTUHAN]-[NOMOR REVISI]_[DESKRIPSI].md`

Contoh:

```text
CHG_FR-03-01_pemilihan-format-output.md
CHG_FR-05-01_perubahan-parser-progress-ytdlp.md
CHG_FR-07-01_mekanisme-deteksi-ffmpeg.md
```

Ketentuan penamaan:
- ID Kebutuhan mengacu pada ID di [`docs/01_SRS.md`](01_SRS.md) (misalnya `FR-01` s.d. `FR-11` atau `NFR-01` s.d. `NFR-05`).
- Nomor revisi dihitung secara terpisah untuk setiap ID Kebutuhan.
- Nomor revisi yang sudah digunakan tidak boleh digunakan kembali.

### 6.2. Integrasi dengan Git

- Penambahan CHG dan pembaruan dokumen dilakukan langsung di branch `dev` (lalu ikut masuk ke `main` saat rilis).
- Gunakan prefix `docs(chg)` untuk penambahan dokumen CHG.
- Gunakan prefix dokumentasi terkait, seperti `docs(srs)`, `docs(agent)`, atau `docs(git)`, untuk pembaruan dokumen spesifikasi dan panduan.

Contoh commit:

```bash
docs(chg): tambah catatan perubahan parser progress yt-dlp
docs(srs): perbarui spesifikasi FR-05 untuk format output progress
docs(agent): sinkronkan panduan arsitektur dengan perubahan SRS
```
