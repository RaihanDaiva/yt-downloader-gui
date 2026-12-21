# YouTube Downloader Desktop (MVP Fase 1) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Membangun aplikasi desktop YouTube Downloader lintas platform versi **Fase 1 (MVP: `FR-01`–`FR-07`)** menggunakan Rust, Iced 0.14 (MVU), Tokio, `rfd`, dan `yt-dlp`.

**Architecture:** Aplikasi dipisah menjadi modul-modul murni yang mudah diuji (`deps`, `url`, `metadata`, `download`) di belakang pola **MVU (*Model–View–Update*)** pada `src/main.rs`. Seluruh operasi jaringan, dialog file, dan eksekusi *child process* berjalan asinkron melalui `tokio` + `iced::Task`/`iced::stream::channel` dengan `Task::abortable().1.abort_on_drop()` dan `Command::kill_on_drop(true)` agar UI tetap responsif dan tidak pernah meninggalkan *orphan process*.

**Tech Stack:** Rust (edisi `2024`, stable), `iced 0.14` (`tokio`, `image`), `tokio 1`, `serde 1` + `serde_json 1`, `rfd 0.17`, `reqwest 0.13` (`rustls`, untuk thumbnail `FR-02`), binary runtime `yt-dlp` & `ffmpeg`.

**Spec:** [`docs/01_SRS.md`](../../01_SRS.md) (dan panduan proyek di [`AGENT.md`](../../../AGENT.md) serta alur solo-dev `dev` di [`docs/02_Panduan_Git_Workflow.md`](../../02_Panduan_Git_Workflow.md))

## Global Constraints

- **Lingkup Fase 1 (MVP):** Wajib menyelesaikan `FR-01` s.d. `FR-07` tanpa memasukkan fitur Fase 2 (`FR-08`–`FR-11`: queue paralel, seleksi playlist penuh, riwayat, tema/auto-update).
- **UI Non-Blocking (`NFR-1`):** Seluruh I/O dan *child process* berjalan asinkron di `tokio`; tidak boleh ada operasi blocking di thread UI Iced (target 60 FPS).
- **Efisiensi Memori (`NFR-2`):** Jaga state tetap ringan (RAM idle `< 80 MB`); simpan hanya 1 metadata/thumbnail aktif saat MVP.
- **Zero Orphan Process (`NFR-3` & `FR-06`):** Semua `tokio::process::Command` wajib `.kill_on_drop(true)` dan seluruh *task* async aktif disimpan dengan `iced::task::Handle::abort_on_drop()` sehingga *cancel* maupun penutupan aplikasi langsung mematikan `yt-dlp`/`ffmpeg`.
- **Anti Command Injection (`NFR-4`):** Seluruh argumen diteruskan sebagai array lewat `Command::arg` / `Command::args` dengan pemisah `--` sebelum URL. Dilarang memanggil shell (`sh -c`, `cmd /C`).
- **Portabilitas (`NFR-5`):** Gunakan `std::path::PathBuf` / `OsString`, dukung nama binary dengan ekstensi `.exe` di Windows, tanpa asumsi khusus satu OS.
- **Alur Git & Living Document:** Commit atomik di branch `dev` (Conventional Commits), lolos `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, dan `cargo test`; sinkronkan `AGENT.md` dan `README.md` di akhir.

## Review Focus

Lima kelas input / mode kegagalan dunia nyata yang paling berisiko menggagalkan pengguna, masing-masing diikat oleh tes pada task pemiliknya:

1. **Injeksi opsi & paste kotor pada URL (Task 2 & Task 3):** Input yang diawali `-` (mis. `--exec ...`), mengandung spasi/newline dari clipboard, skema non-HTTP (`file://`, `javascript:`), atau URL video yang memuat parameter `&list=...` (di MVP harus pakai `--no-playlist` agar tidak mengunduh ratusan video tanpa sengaja).
2. **Output progress `yt-dlp` tidak lengkap / pecahan (Task 4):** Stream HLS/DASH di mana `total_bytes` bernilai `NA` (hanya ada `total_bytes_estimate`), `speed`/`eta` bernilai `NA`, atau nilai berupa float (`1234.0`) — parser tidak boleh panic dan tetap menghitung persentase bila estimasi tersedia.
3. **`ffmpeg` tidak tersedia saat merge atau ekstrak audio (Task 1 & Task 4):** Jika `yt-dlp` ada tetapi `ffmpeg` hilang, peringatan harus tampil sejak startup (`FR-07`), dan kegagalan merge/audio-extract dari `stderr` harus diterjemahkan ke pesan error yang jelas dan bisa ditindaklanjuti.
4. **Cancel cepat / Fetch berulang / Tutup jendela saat proses berjalan (Task 5):** Klik Fetch dua kali beruntun atau Cancel di tengah unduhan tidak boleh membiarkan event dari proses lama menimpa state baru (gunakan `job_id: u64` + `abort_on_drop()`).
5. **JSON metadata `yt-dlp` tidak standar (Task 3):** Video live tanpa `duration`, tanpa `channel` (hanya `uploader`), tanpa `thumbnail`, atau daftar `formats` berisi stream audio-only (`height: null`) — parser harus tetap sukses dengan nilai fallback wajar.

## File Structure

```text
src/
├── deps.rs      # FR-07: Pencarian binary yt-dlp & ffmpeg (sebelah executable lalu PATH)
├── url.rs       # FR-01: Validasi & normalisasi URL video/playlist
├── metadata.rs  # FR-02 & FR-03: Struct metadata/opsi, parser JSON yt-dlp, builder argumen yt-dlp, fetch metadata & thumbnail
├── download.rs  # FR-05 & FR-06: Parser progress template, formatter byte/speed/ETA, klasifikasi stderr, async stream yt-dlp
└── main.rs      # MVU Iced 0.14 (App, Message, update, view), rfd folder picker, abortable task management
```

---

### Task 1: Deteksi Dependensi `yt-dlp` & `ffmpeg` (`FR-07`)

**Files:**
- Create: `src/deps.rs`
- Modify: `src/main.rs` (deklarasi `mod deps;`)

**Interfaces:**
- Consumes: standar library (`std::env`, `std::ffi::OsStr`, `std::path::{Path, PathBuf}`)
- Produces:
  - `pub struct Dependencies { pub yt_dlp: Option<PathBuf>, pub ffmpeg: Option<PathBuf> }`
  - `impl Dependencies { pub fn missing_warning(&self) -> Option<String> }`
  - `pub fn find_binary(name: &str, bundled_dir: Option<&Path>, path_env: Option<&OsStr>) -> Option<PathBuf>`
  - `pub fn detect_dependencies() -> Dependencies`

- [ ] **Step 1: Tulis unit test yang gagal di `src/deps.rs`**

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn prefers_bundled_binary_over_path() {
        let base = std::env::temp_dir().join("yt_dl_test_deps_bundled");
        let _ = fs::remove_dir_all(&base);
        let bundled = base.join("bundled");
        let sys_path = base.join("sys");
        fs::create_dir_all(&bundled).unwrap();
        fs::create_dir_all(&sys_path).unwrap();

        let bin_name = binary_filename("yt-dlp");
        let bundled_bin = bundled.join(&bin_name);
        let sys_bin = sys_path.join(&bin_name);
        fs::write(&bundled_bin, b"").unwrap();
        fs::write(&sys_bin, b"").unwrap();

        let found = find_binary("yt-dlp", Some(&bundled), Some(sys_path.as_os_str()));
        assert_eq!(found, Some(bundled_bin));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn falls_back_to_path_when_not_bundled() {
        let base = std::env::temp_dir().join("yt_dl_test_deps_path");
        let _ = fs::remove_dir_all(&base);
        let bundled = base.join("bundled");
        let sys_path = base.join("sys");
        fs::create_dir_all(&bundled).unwrap();
        fs::create_dir_all(&sys_path).unwrap();

        let sys_bin = sys_path.join(binary_filename("ffmpeg"));
        fs::write(&sys_bin, b"").unwrap();

        let found = find_binary("ffmpeg", Some(&bundled), Some(sys_path.as_os_str()));
        assert_eq!(found, Some(sys_bin));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn warning_mentions_exact_missing_binaries() {
        let both_missing = Dependencies { yt_dlp: None, ffmpeg: None };
        let msg = both_missing.missing_warning().unwrap();
        assert!(msg.contains("yt-dlp") && msg.contains("ffmpeg"));

        let only_ffmpeg = Dependencies {
            yt_dlp: Some(PathBuf::from("/usr/bin/yt-dlp")),
            ffmpeg: None,
        };
        let msg = only_ffmpeg.missing_warning().unwrap();
        assert!(!msg.contains("yt-dlp tidak ditemukan"));
        assert!(msg.contains("ffmpeg"));

        let all_ok = Dependencies {
            yt_dlp: Some(PathBuf::from("/usr/bin/yt-dlp")),
            ffmpeg: Some(PathBuf::from("/usr/bin/ffmpeg")),
        };
        assert!(all_ok.missing_warning().is_none());
    }
}
```

- [ ] **Step 2: Jalankan tes untuk memastikan gagal kompilasi**

Run: `cargo test --offline deps`
Expected: FAIL karena `src/deps.rs` / fungsi belum diimplementasikan.

- [ ] **Step 3: Implementasikan `src/deps.rs` dan tambahkan `mod deps;` di `src/main.rs`**

Implementasikan `binary_filename(name: &str) -> String` (tambah `.exe` bila `cfg!(windows)`), `find_binary` (cek `bundled_dir` lalu iterasi `std::env::split_paths(path_env)` memastikan `candidate.is_file()`), `detect_dependencies` (ambil direktori `std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf))` dan `std::env::var_os("PATH")`), serta `Dependencies::missing_warning` dengan pesan peringatan jelas berbahasa Indonesia untuk `yt-dlp` dan/atau `ffmpeg`.

- [ ] **Step 4: Verifikasi tes, clippy, dan fmt**

Run: `cargo test --offline deps && cargo clippy --offline --all-targets -- -D warnings && cargo fmt --check`
Expected: PASS (3 tests passed, 0 error).

- [ ] **Step 5: Commit**

```bash
git add src/deps.rs src/main.rs
git commit -m "feat(sys): detect bundled or PATH yt-dlp and ffmpeg binaries"
```

---

### Task 2: Validasi & Normalisasi URL (`FR-01` & `NFR-4`)

**Files:**
- Create: `src/url.rs`
- Modify: `src/main.rs` (deklarasi `mod url;`)

**Interfaces:**
- Consumes: standar library
- Produces:
  - `pub fn validate_url(raw: &str) -> Result<String, String>`

- [ ] **Step 1: Tulis unit test yang gagal di `src/url.rs`**

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_valid_http_and_https_urls_and_trims_whitespace() {
        let out = validate_url("  https://www.youtube.com/watch?v=dQw4w9WgXcQ \n").unwrap();
        assert_eq!(out, "https://www.youtube.com/watch?v=dQw4w9WgXcQ");

        let short = validate_url("https://youtu.be/dQw4w9WgXcQ").unwrap();
        assert_eq!(short, "https://youtu.be/dQw4w9WgXcQ");

        let playlist = validate_url("https://www.youtube.com/playlist?list=PL123").unwrap();
        assert_eq!(playlist, "https://www.youtube.com/playlist?list=PL123");
    }

    #[test]
    fn rejects_empty_non_http_and_option_injection() {
        assert!(validate_url("").is_err());
        assert!(validate_url("   ").is_err());
        assert!(validate_url("--exec touch /tmp/pwn").is_err());
        assert!(validate_url("file:///etc/passwd").is_err());
        assert!(validate_url("javascript:alert(1)").is_err());
        assert!(validate_url("https://").is_err());
        assert!(validate_url("https://youtube.com/watch?v=abc def").is_err());
        assert!(validate_url("https://localhost").is_err());
    }
}
```

- [ ] **Step 2: Jalankan tes untuk memastikan gagal**

Run: `cargo test --offline url`
Expected: FAIL karena `validate_url` belum ada.

- [ ] **Step 3: Implementasikan `validate_url(raw: &str) -> Result<String, String>` di `src/url.rs` dan `mod url;` di `src/main.rs`**

Trim spasi/newline di awal & akhir; tolak string kosong, awalan `-`, karakter whitespace/kontrol di tengah URL; wajib berawalan `http://` atau `https://`; ekstrak bagian host sebelum `/`, `?`, atau `#`, pastikan host tidak kosong dan memuat titik (`.`) serta tidak diawali/diakhiri titik. Kembalikan pesan error berbahasa Indonesia yang jelas bila tidak valid.

- [ ] **Step 4: Verifikasi tes, clippy, dan fmt**

Run: `cargo test --offline url && cargo clippy --offline --all-targets -- -D warnings && cargo fmt --check`
Expected: PASS (2 tests passed).

- [ ] **Step 5: Commit**

```bash
git add src/url.rs src/main.rs
git commit -m "feat(core): add URL validation and option-injection guard"
```

---

### Task 3: Parser Metadata, Pilihan Format, Builder Argumen `yt-dlp`, & Fetch Thumbnail (`FR-02`, `FR-03`, `NFR-4`)

**Files:**
- Modify: `Cargo.toml` (tambah `reqwest = { version = "0.13", default-features = false, features = ["rustls"] }`)
- Create: `src/metadata.rs`
- Modify: `src/main.rs` (deklarasi `mod metadata;`)

**Interfaces:**
- Consumes: `serde`, `serde_json`, `tokio::process::Command`, `reqwest`, `std::ffi::OsString`, `std::path::{Path, PathBuf}`
- Produces:
  - `pub struct VideoMetadata { pub title: String, pub channel: String, pub duration_secs: Option<u64>, pub thumbnail_url: Option<String>, pub available_resolutions: Vec<Resolution>, pub is_playlist_url: bool }`
  - `pub enum DownloadMode { VideoAudio, AudioOnly }`
  - `pub enum VideoContainer { Mp4, Mkv }`
  - `pub enum AudioFormat { Mp3, M4a, Opus }`
  - `pub enum Resolution { P360, P480, P720, P1080, P1440, P2160 }` (`Display` -> `"360p"`..`"2160p (4K)"`, `height(&self) -> u32`)
  - `pub struct DownloadOptions { pub mode: DownloadMode, pub video_container: VideoContainer, pub audio_format: AudioFormat, pub resolution: Resolution, pub output_dir: PathBuf }`
  - `pub const PROGRESS_TEMPLATE: &str` (`"download:PROG|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s|%(progress.status)s"`)
  - `pub fn parse_metadata_json(raw: &str, original_url: &str) -> Result<VideoMetadata, String>`
  - `pub fn format_duration(secs: Option<u64>) -> String`
  - `pub fn build_download_args(url: &str, opts: &DownloadOptions, ffmpeg_path: Option<&Path>) -> Vec<OsString>`
  - `pub async fn fetch_metadata(yt_dlp: PathBuf, url: String) -> Result<VideoMetadata, String>`
  - `pub async fn fetch_thumbnail(url: String) -> Option<Vec<u8>>`

- [ ] **Step 1: Tambahkan `reqwest` di `Cargo.toml` dan fetch crate**

Tambahkan `reqwest = { version = "0.13", default-features = false, features = ["rustls"] }` di `Cargo.toml`, lalu jalankan `cargo fetch`.

- [ ] **Step 2: Tulis unit test yang gagal di `src/metadata.rs`**

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_yt_dlp_json_and_extracts_sorted_resolutions() {
        let json = r#"{
            "title": "Rust Iced Tutorial",
            "channel": "Rust Dev",
            "duration": 3725,
            "thumbnail": "https://i.ytimg.com/vi/abc/hqdefault.jpg",
            "formats": [
                {"height": null, "acodec": "opus"},
                {"height": 360},
                {"height": 1080},
                {"height": 720},
                {"height": 1080},
                {"height": 2160}
            ]
        }"#;
        let meta = parse_metadata_json(json, "https://youtu.be/abc").unwrap();
        assert_eq!(meta.title, "Rust Iced Tutorial");
        assert_eq!(meta.channel, "Rust Dev");
        assert_eq!(format_duration(meta.duration_secs), "01:02:05");
        assert_eq!(
            meta.available_resolutions,
            vec![Resolution::P2160, Resolution::P1080, Resolution::P720, Resolution::P360]
        );
        assert!(!meta.is_playlist_url);
    }

    #[test]
    fn handles_missing_optional_fields_without_panicking() {
        let json = r#"{
            "title": "Live Stream",
            "uploader": "Fallback Channel",
            "duration": null,
            "formats": [{"height": null}]
        }"#;
        let meta = parse_metadata_json(json, "https://youtube.com/watch?v=1&list=PL9").unwrap();
        assert_eq!(meta.channel, "Fallback Channel");
        assert_eq!(format_duration(meta.duration_secs), "--:--");
        assert!(meta.thumbnail_url.is_none());
        assert!(!meta.available_resolutions.is_empty());
        assert!(meta.is_playlist_url);
    }

    #[test]
    fn builds_safe_video_and_audio_args_without_shell() {
        let opts = DownloadOptions {
            mode: DownloadMode::VideoAudio,
            video_container: VideoContainer::Mp4,
            audio_format: AudioFormat::Mp3,
            resolution: Resolution::P1080,
            output_dir: PathBuf::from("/tmp/videos"),
        };
        let args = build_download_args(
            "https://youtu.be/abc",
            &opts,
            Some(Path::new("/usr/bin/ffmpeg")),
        );
        let strs: Vec<String> = args.iter().map(|s| s.to_string_lossy().into_owned()).collect();
        assert!(strs.contains(&"--newline".to_string()));
        assert!(strs.contains(&"--no-playlist".to_string()));
        assert!(strs.contains(&"--merge-output-format".to_string()));
        assert!(strs.contains(&"mp4".to_string()));
        assert!(strs.contains(&"--ffmpeg-location".to_string()));
        let sep_pos = strs.iter().position(|s| s == "--").unwrap();
        assert_eq!(strs[sep_pos + 1], "https://youtu.be/abc");

        let audio_opts = DownloadOptions { mode: DownloadMode::AudioOnly, audio_format: AudioFormat::Opus, ..opts };
        let audio_args: Vec<String> = build_download_args("https://youtu.be/abc", &audio_opts, None)
            .iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        assert!(audio_args.contains(&"-x".to_string()));
        assert!(audio_args.contains(&"--audio-format".to_string()));
        assert!(audio_args.contains(&"opus".to_string()));
    }
}
```

- [ ] **Step 3: Jalankan tes untuk memastikan gagal**

Run: `cargo test --offline metadata`
Expected: FAIL karena `src/metadata.rs` belum ada.

- [ ] **Step 4: Implementasikan `src/metadata.rs` dan tambahkan `mod metadata;` di `src/main.rs`**

- `parse_metadata_json`: deserialize dengan `serde` (`#[derive(Deserialize)]` dengan `#[serde(default)]`), fallback `channel` -> `uploader` -> `"Unknown"`, `duration` dapat berupa `f64`/`u64` (konversi `as u64`), petakan tinggi format ke enum `Resolution` unik urut turun (`2160` -> `360`), fallback ke daftar standar `[P1080, P720, P480, P360]` bila `formats` kosong/tanpa tinggi; deteksi `is_playlist_url` bila URL mengandung `list=` atau `/playlist`.
- `build_download_args`: selalu sertakan `--newline`, `--no-playlist`, `--progress-template`, `PROGRESS_TEMPLATE`, `-P`, `opts.output_dir`, opsional `--ffmpeg-location <path>`; untuk `VideoAudio` pakai `-f "bv*[height<=H]+ba/b[height<=H]/b"` + `--merge-output-format mp4|mkv`; untuk `AudioOnly` pakai `-f "ba/b"`, `-x`, `--audio-format mp3|m4a|opus`; akhiri dengan `"--"` lalu `url`.
- `fetch_metadata`: jalankan `tokio::process::Command::new(yt_dlp)` dengan `.kill_on_drop(true)` dan argumen `["--dump-json", "--no-warnings", "--no-playlist", "--", &url]`; tangkap `stderr` bila gagal.
- `fetch_thumbnail`: `reqwest::Client::new().get(url).send().await` -> cek `status().is_success()` -> `bytes().await.ok().map(|b| b.to_vec())`.

- [ ] **Step 5: Verifikasi tes, clippy, dan fmt**

Run: `cargo test --offline metadata && cargo clippy --offline --all-targets -- -D warnings && cargo fmt --check`
Expected: PASS (3 tests passed).

- [ ] **Step 6: Commit**

```bash
git add Cargo.toml Cargo.lock src/metadata.rs src/main.rs
git commit -m "feat(core): add yt-dlp metadata parser, format args builder, and thumbnail fetch"
```

---

### Task 4: Async Download Worker, Progress Parser, & Klasifikasi Error `stderr` (`FR-05`, `FR-06`, `NFR-1`, `NFR-3`)

**Files:**
- Create: `src/download.rs`
- Modify: `src/main.rs` (deklarasi `mod download;`)

**Interfaces:**
- Consumes: `iced::stream`, `iced::futures::{SinkExt, Stream}`, `tokio::process::Command`, `tokio::io::{AsyncBufReadExt, BufReader}`, `std::ffi::OsString`, `std::path::PathBuf`
- Produces:
  - `pub struct DownloadProgress { pub downloaded_bytes: u64, pub total_bytes: Option<u64>, pub percent: f32, pub speed_bps: Option<f64>, pub eta_secs: Option<u64> }`
  - `pub enum DownloadEvent { Progress(DownloadProgress), Merging, Completed, Failed(String) }`
  - `pub fn parse_progress_line(line: &str) -> Option<DownloadProgress>`
  - `pub fn is_merging_line(line: &str) -> bool`
  - `pub fn classify_stderr_error(stderr: &str) -> String`
  - `pub fn format_bytes(bytes: u64) -> String`
  - `pub fn format_speed(bps: Option<f64>) -> String`
  - `pub fn format_eta(secs: Option<u64>) -> String`
  - `pub fn download_stream(yt_dlp: PathBuf, args: Vec<OsString>) -> impl Stream<Item = DownloadEvent>`

- [ ] **Step 1: Tulis unit test yang gagal di `src/download.rs`**

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_exact_and_estimated_progress_lines() {
        let p = parse_progress_line("PROG|5242880|10485760|NA|1048576.5|5.0|downloading").unwrap();
        assert_eq!(p.downloaded_bytes, 5_242_880);
        assert_eq!(p.total_bytes, Some(10_485_760));
        assert!((p.percent - 50.0).abs() < 0.1);
        assert_eq!(p.eta_secs, Some(5));

        let est = parse_progress_line("PROG|250|NA|1000|NA|NA|downloading").unwrap();
        assert_eq!(est.total_bytes, Some(1000));
        assert!((est.percent - 25.0).abs() < 0.1);
        assert!(est.speed_bps.is_none());
        assert!(est.eta_secs.is_none());

        assert!(parse_progress_line("[download] Destination: foo.mp4").is_none());
    }

    #[test]
    fn classifies_common_yt_dlp_stderr_errors() {
        assert!(classify_stderr_error("ERROR: Private video. Sign in if you've been granted access")
            .to_lowercase()
            .contains("privat"));
        assert!(classify_stderr_error("ERROR: Video unavailable. The uploader has not made this video available in your country")
            .to_lowercase()
            .contains("wilayah"));
        assert!(classify_stderr_error("ERROR: Unable to download webpage: <urlopen error [Errno -3] Temporary failure in name resolution>")
            .to_lowercase()
            .contains("koneksi"));
        assert!(classify_stderr_error("ERROR: You have requested merging of multiple formats but ffmpeg is not installed")
            .to_lowercase()
            .contains("ffmpeg"));
    }

    #[test]
    fn formats_bytes_speed_and_eta() {
        assert_eq!(format_bytes(1_572_864), "1.50 MB");
        assert_eq!(format_speed(Some(2_097_152.0)), "2.00 MB/s");
        assert_eq!(format_speed(None), "--");
        assert_eq!(format_eta(Some(125)), "02:05");
        assert_eq!(format_eta(None), "--:--");
    }
}
```

- [ ] **Step 2: Jalankan tes untuk memastikan gagal**

Run: `cargo test --offline download`
Expected: FAIL karena `src/download.rs` belum ada.

- [ ] **Step 3: Implementasikan `src/download.rs` dan tambahkan `mod download;` di `src/main.rs`**

- `parse_progress_line`: cek prefix `"PROG|"`, split menjadi 7 bagian (`downloaded`, `total`, `total_est`, `speed`, `eta`, `status`), parse angka via helper `parse_opt_f64` (menganggap `"NA"`, `"None"`, `""` sebagai `None`), pilih `total.or(total_est)`, hitung `percent = clamp(0.0..=100.0)` (atau `100.0` saat `status == "finished"`).
- `is_merging_line`: deteksi baris `[Merger]`, `[ExtractAudio]`, atau `[Fixup` di `stdout`.
- `classify_stderr_error`: cocokkan pola umum (`private video`, `not available in your country`/`geo`, `temporary failure`/`timed out`/`unable to download`/`connection`, `ffmpeg`, `sign in to confirm`/`403`/`extractor`) ke pesan Bahasa Indonesia yang jelas sambil menyertakan baris `ERROR:` ringkas sebagai konteks.
- `download_stream`: gunakan `iced::stream::channel(64, move |mut output| async move { ... })`; spawn `tokio::process::Command::new(yt_dlp).args(args).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true).spawn()`; baca `stderr` secara concurrent di task terpisah (kumpulkan maksimal ~64 KB agar hemat memori) sambil membaca `stdout` baris demi baris lewat `BufReader::new(stdout).lines()` dan mengirim `DownloadEvent::Progress` / `DownloadEvent::Merging`; tunggu `child.wait().await`, kirim `Completed` jika sukses atau `Failed(classify_stderr_error(&stderr))` jika gagal.

- [ ] **Step 4: Verifikasi tes, clippy, dan fmt**

Run: `cargo test --offline download && cargo clippy --offline --all-targets -- -D warnings && cargo fmt --check`
Expected: PASS (3 tests passed).

- [ ] **Step 5: Commit**

```bash
git add src/download.rs src/main.rs
git commit -m "feat(core): add async yt-dlp download worker, progress parser, and stderr mapping"
```

---

### Task 5: Antarmuka Iced MVU & Native File Picker (`FR-01`–`FR-07`)

**Files:**
- Modify: `src/main.rs`

**Interfaces:**
- Consumes: `crate::deps`, `crate::url`, `crate::metadata`, `crate::download`, `rfd::AsyncFileDialog`, `iced::{Element, Length, Task, task::Handle, widget::*}`
- Produces: Binary aplikasi desktop `yt-downloader` yang lengkap untuk MVP (`FR-01`–`FR-07`) + unit test state transition MVU (`App::update`) untuk cancel, stale `job_id`, dan validasi URL.

- [ ] **Step 1: Tulis unit test transisi state MVU di `src/main.rs`**

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_url_sets_validation_error_without_fetching() {
        let mut app = App::test_ready();
        app.url_input = "bukan-url".to_string();
        let _ = app.update(Message::FetchPressed);
        assert!(app.error_message.is_some());
        assert!(!app.is_fetching);
    }

    #[test]
    fn stale_download_event_is_ignored_after_cancel() {
        let mut app = App::test_ready();
        app.active_job_id = 2;
        app.download_state = DownloadState::Downloading(DownloadProgress {
            downloaded_bytes: 100,
            total_bytes: Some(1000),
            percent: 10.0,
            speed_bps: None,
            eta_secs: None,
        });
        let _ = app.update(Message::CancelPressed);
        assert!(matches!(app.download_state, DownloadState::Cancelled));

        // Event dari job lama (id = 2) tidak boleh mengubah status Cancelled
        let _ = app.update(Message::DownloadEvent(
            2,
            DownloadEvent::Progress(DownloadProgress {
                downloaded_bytes: 500,
                total_bytes: Some(1000),
                percent: 50.0,
                speed_bps: None,
                eta_secs: None,
            }),
        ));
        assert!(matches!(app.download_state, DownloadState::Cancelled));
    }
}
```

- [ ] **Step 2: Jalankan tes untuk memastikan gagal**

Run: `cargo test --offline tests::`
Expected: FAIL karena `App::test_ready`, `Message::FetchPressed`, `Message::CancelPressed`, dll. belum ada.

- [ ] **Step 3: Implementasikan `App`, `Message`, `update`, dan `view` lengkap di `src/main.rs`**

- `App::new() -> (Self, Task<Message>)`: inisialisasi folder default dari `std::env::var_os("HOME")` / `USERPROFILE` + `"Downloads"` (fallback `current_dir`), jalankan `Task::perform(tokio::task::spawn_blocking(deps::detect_dependencies), Message::DepsDetected)` saat startup (`FR-07`).
- `Message`:
  - `DepsDetected(Dependencies)`
  - `UrlChanged(String)`
  - `FetchPressed`
  - `MetadataFetched(u64, Result<VideoMetadata, String>)`
  - `ThumbnailLoaded(u64, Option<Vec<u8>>)`
  - `ModeSelected(DownloadMode)`
  - `VideoContainerSelected(VideoContainer)`
  - `AudioFormatSelected(AudioFormat)`
  - `ResolutionSelected(Resolution)`
  - `PickFolderPressed`
  - `FolderPicked(Option<PathBuf>)`
  - `DownloadPressed`
  - `DownloadEvent(u64, DownloadEvent)`
  - `CancelPressed`
- Kontrol *concurrency* & *cleanup* (`FR-06` & `NFR-3`):
  - Simpan `active_task: Option<iced::task::Handle>` (dibuat via `task.abortable()` lalu `.abort_on_drop()`).
  - Setiap memulai `FetchPressed` atau `DownloadPressed`, naikkan `active_job_id += 1` dan ganti `active_task` (otomatis menghentikan proses sebelumnya bila ada).
  - Saat `CancelPressed`: naikkan `active_job_id += 1`, set `active_task = None` (langsung drop handle -> abort stream -> `kill_on_drop` membunuh `yt-dlp`), set `download_state = DownloadState::Cancelled`.
  - Abaikan seluruh `MetadataFetched(id, _)`, `ThumbnailLoaded(id, _)`, `DownloadEvent(id, _)` bila `id != self.active_job_id`.
- `view(&self) -> Element<'_, Message>`:
  - Banner peringatan dependensi (`FR-07`) bila `yt-dlp` atau `ffmpeg` tidak ditemukan.
  - Baris input URL (`text_input` + `on_submit(Message::FetchPressed)`) dan tombol **Ambil Info** (`FR-01`).
  - Kartu metadata (`FR-02`): gambar thumbnail (`iced::widget::image` jika tersedia), judul, channel, durasi, serta catatan singkat bila URL berasal dari playlist (`--no-playlist` aktif untuk MVP).
  - Panel opsi unduhan (`FR-03` & `FR-04`): `pick_list` Mode (`Video + Audio` / `Audio Saja`), Container (`MP4`/`MKV`) + Resolusi (`360p`–`4K`) atau Format Audio (`MP3`/`M4A`/`Opus`), tampilan path folder tujuan + tombol **Pilih Folder** (`rfd::AsyncFileDialog::new().pick_folder()`).
  - Tombol **Unduh** / **Batalkan** (`FR-05` & `FR-06`), `progress_bar(0.0..=100.0, percent)`, serta teks status persentase, ukuran (`downloaded / total`), kecepatan, dan ETA *real-time* (plus status `"Menggabungkan video & audio..."` saat `Merging`, `"Selesai"` saat `Completed`, dan banner error merah yang jelas saat gagal).

- [ ] **Step 4: Verifikasi seluruh test, clippy, dan fmt**

Run: `cargo fmt --check && cargo clippy --offline --all-targets -- -D warnings && cargo test --offline`
Expected: PASS dengan 0 warning (semua crate di `Cargo.toml` sekarang terpakai!) dan seluruh unit test lolos.

- [ ] **Step 5: Commit**

```bash
git add src/main.rs
git commit -m "feat(ui): implement Iced MVP interface with folder picker and cancelable download"
```

---

### Task 6: Verifikasi End-to-End & Sinkronisasi Dokumen Hidup

**Files:**
- Modify: `AGENT.md` (perbarui bagian `6. Struktur Proyek & Perintah Kerja`)
- Modify: `README.md` (centang checklist Fase 1 MVP dan perbarui status proyek)

**Interfaces:**
- Consumes: seluruh modul `src/{deps,url,metadata,download,main}.rs`
- Produces: build release terverifikasi (`target/release/yt-downloader`) serta `AGENT.md` & `README.md` yang sinkron dengan kode.

- [ ] **Step 1: Perbarui `AGENT.md` dan `README.md`**

- Tambahkan `src/deps.rs`, `src/url.rs`, `src/metadata.rs`, `src/download.rs`, dan `reqwest` ke bagian struktur proyek & crate di `AGENT.md`.
- Tandai item `FR-01`–`FR-07` pada checklist Fase 1 MVP di `README.md` sebagai selesai (`- [x]`) dan perbarui status proyek.

- [ ] **Step 2: Jalankan verifikasi menyeluruh (fmt, clippy, test, release build)**

Run: `cargo fmt --check && cargo clippy --offline --all-targets -- -D warnings && cargo test --offline && cargo build --offline --release`
Expected: PASS (exit code 0, 0 warnings, binary release terbentuk di `target/release/yt-downloader`).

- [ ] **Step 3: Commit sinkronisasi dokumen**

```bash
git add AGENT.md README.md
git commit -m "docs: update AGENT.md and README.md after MVP implementation"
```
