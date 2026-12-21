#![allow(dead_code)] // Removed in Task 5 once wired into main.rs

use iced::futures::{SinkExt, Stream};
use iced::stream;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::Command;

const MAX_STDERR_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub struct DownloadProgress {
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: f32,
    pub speed_bps: Option<f64>,
    pub eta_secs: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DownloadEvent {
    Progress(DownloadProgress),
    Merging,
    Completed,
    Failed(String),
}

fn parse_opt_f64(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("NA")
        || trimmed.eq_ignore_ascii_case("None")
    {
        return None;
    }
    trimmed
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v >= 0.0)
}

pub fn parse_progress_line(line: &str) -> Option<DownloadProgress> {
    let rest = line.trim().strip_prefix("PROG|")?;
    let parts: Vec<&str> = rest.split('|').collect();
    if parts.len() < 6 {
        return None;
    }

    let downloaded_bytes = parse_opt_f64(parts[0])
        .map(|v| v.round() as u64)
        .unwrap_or(0);
    let total_exact = parse_opt_f64(parts[1]).map(|v| v.round() as u64);
    let total_est = parse_opt_f64(parts[2]).map(|v| v.round() as u64);
    let total_bytes = total_exact.or(total_est).filter(|&t| t > 0);
    let speed_bps = parse_opt_f64(parts[3]);
    let eta_secs = parse_opt_f64(parts[4]).map(|v| v.round() as u64);
    let status = parts[5].trim();

    let percent = if status.eq_ignore_ascii_case("finished") {
        100.0
    } else if let Some(total) = total_bytes {
        ((downloaded_bytes as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32
    } else {
        0.0
    };

    Some(DownloadProgress {
        downloaded_bytes,
        total_bytes,
        percent,
        speed_bps,
        eta_secs,
    })
}

pub fn is_merging_line(line: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.starts_with("[Merger]")
        || trimmed.starts_with("[ExtractAudio]")
        || trimmed.starts_with("[Fixup")
}

pub fn classify_stderr_error(stderr: &str) -> String {
    let lower = stderr.to_lowercase();
    let detail = stderr
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| l.starts_with("ERROR:") || !l.is_empty())
        .unwrap_or("Terjadi kesalahan tidak dikenal.");

    let summary = if lower.contains("private video") {
        "Video bersifat privat dan tidak dapat diunduh."
    } else if lower.contains("available in your country")
        || lower.contains("geo-restricted")
        || lower.contains("geo blocked")
    {
        "Video dibatasi wilayah (geo-blocked)."
    } else if lower.contains("ffmpeg") || lower.contains("ffprobe") {
        "Gagal memproses media karena ffmpeg/ffprobe tidak tersedia atau bermasalah."
    } else if lower.contains("temporary failure")
        || lower.contains("timed out")
        || lower.contains("unable to download")
        || lower.contains("connection")
        || lower.contains("network is unreachable")
    {
        "Gagal terhubung ke server — periksa koneksi internet Anda."
    } else if lower.contains("sign in to confirm")
        || lower.contains("http error 403")
        || lower.contains("unable to extract")
    {
        "Gagal mengekstrak video — coba perbarui yt-dlp ke versi terbaru."
    } else {
        "Unduhan gagal dijalankan oleh yt-dlp."
    };

    format!("{summary}\nDetail: {detail}")
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;

    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

pub fn format_speed(bps: Option<f64>) -> String {
    match bps {
        Some(v) if v.is_finite() && v > 0.0 => format!("{}/s", format_bytes(v.round() as u64)),
        _ => "--".to_string(),
    }
}

pub fn format_eta(secs: Option<u64>) -> String {
    match secs {
        None => "--:--".to_string(),
        Some(total) => {
            let hours = total / 3600;
            let mins = (total % 3600) / 60;
            let rem = total % 60;
            if hours > 0 {
                format!("{hours:02}:{mins:02}:{rem:02}")
            } else {
                format!("{mins:02}:{rem:02}")
            }
        }
    }
}

pub fn download_stream(yt_dlp: PathBuf, args: Vec<OsString>) -> impl Stream<Item = DownloadEvent> {
    stream::channel(
        64,
        move |mut output: iced::futures::channel::mpsc::Sender<DownloadEvent>| async move {
            let mut child = match Command::new(yt_dlp)
                .args(args)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true)
                .spawn()
            {
                Ok(c) => c,
                Err(e) => {
                    let _ = output
                        .send(DownloadEvent::Failed(format!(
                            "Gagal menjalankan yt-dlp: {e}"
                        )))
                        .await;
                    return;
                }
            };

            let stderr_handle = child.stderr.take().map(|stderr| {
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    let mut reader = stderr.take(MAX_STDERR_BYTES as u64);
                    let _ = reader.read_to_end(&mut buf).await;
                    String::from_utf8_lossy(&buf).into_owned()
                })
            });

            if let Some(stdout) = child.stdout.take() {
                let mut lines = BufReader::new(stdout).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    if let Some(progress) = parse_progress_line(&line) {
                        let _ = output.send(DownloadEvent::Progress(progress)).await;
                    } else if is_merging_line(&line) {
                        let _ = output.send(DownloadEvent::Merging).await;
                    }
                }
            }

            let status = child.wait().await;
            let stderr_text = match stderr_handle {
                Some(handle) => handle.await.unwrap_or_default(),
                None => String::new(),
            };

            match status {
                Ok(exit) if exit.success() => {
                    let _ = output.send(DownloadEvent::Completed).await;
                }
                Ok(exit) => {
                    let msg = if stderr_text.trim().is_empty() {
                        format!("yt-dlp berhenti dengan kode keluar {:?}.", exit.code())
                    } else {
                        classify_stderr_error(&stderr_text)
                    };
                    let _ = output.send(DownloadEvent::Failed(msg)).await;
                }
                Err(e) => {
                    let _ = output
                        .send(DownloadEvent::Failed(format!(
                            "Gagal menunggu proses yt-dlp: {e}"
                        )))
                        .await;
                }
            }
        },
    )
}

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
        assert!(
            classify_stderr_error("ERROR: Private video. Sign in if you've been granted access")
                .to_lowercase()
                .contains("privat")
        );
        assert!(classify_stderr_error(
            "ERROR: Video unavailable. The uploader has not made this video available in your country"
        )
        .to_lowercase()
        .contains("wilayah"));
        assert!(classify_stderr_error(
            "ERROR: Unable to download webpage: <urlopen error [Errno -3] Temporary failure in name resolution>"
        )
        .to_lowercase()
        .contains("koneksi"));
        assert!(
            classify_stderr_error(
                "ERROR: You have requested merging of multiple formats but ffmpeg is not installed"
            )
            .to_lowercase()
            .contains("ffmpeg")
        );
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
