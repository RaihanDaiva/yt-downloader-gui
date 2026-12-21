# Document Change Record — CHG_FR-08-01

- **ID Perubahan:** `CHG_FR-08-01`
- **Referensi SRS:** `FR-08`, `FR-10`, `FR-11`, Bagian 4 (GUI Framework & UI) pada [`docs/01_SRS.md`](../01_SRS.md)
- **Tanggal:** 2026-12-21
- **Versi SRS:** `1.1` → `1.2`

## Ringkasan Perubahan
1. **Redesign Antarmuka Desktop (Iced 0.14):**
   - Mengubah layout menjadi 3 zona (Sidebar navigasi, bilah URL atas dengan *clipboard paste* & *Fetch*, serta ruang kerja *Download* 2 kolom dengan panel *Active Queue* di sisi kanan).
   - Mengadopsi palet *dark charcoal* (`#0E1117`, `#12151C`, `#161B22`) dengan aksen *coral red* (`#FF4B3E`), tombol *Fetch* kontras tinggi, *pill chips* resolusi & format, serta *thumbnail* dengan *overlay badge* durasi.
   - Panel metadata, *chips* opsi, lokasi folder, dan tombol **Download Now** tetap tersembunyi sebelum *Fetch* berhasil.
   - Menambahkan fitur `svg` pada crate `iced` untuk ikon vektor bawaan lintas OS.
2. **Promosi Fitur ke Cakupan Aktif (v0.2):**
   - **FR-08 (Queue):** Antrean multi-unduhan dengan batas paralel yang dapat dikonfigurasi (1–5).
   - **FR-10 (History & Quick Actions):** Riwayat unduhan persisten (`history.json`) dengan tombol buka file dan buka folder.
   - **FR-11 (Settings):** Halaman pengaturan tema (*Dark/Light*), folder *default*, batas unduhan paralel, *rate limit* (`-r`), dan manajemen `yt-dlp`.
3. **Fitur Tetap Ditunda:**
   - **FR-09 (Playlist Selection & Subtitles)** tetap berada di Fase Lanjutan (tab *Subtitles* tidak ditampilkan di UI saat ini).
