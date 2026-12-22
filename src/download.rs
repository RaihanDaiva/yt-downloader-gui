use iced::futures::{SinkExt, Stream};
use iced::stream;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, BufReader};
use tokio::process::Command;

const MAX_STDERR_BYTES: usize = 64 * 1024;

#[cfg(unix)]
unsafe extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

#[cfg(unix)]
const SIGKILL: i32 = 9;

#[cfg(unix)]
pub(crate) fn configure_process_group(cmd: &mut Command) {
    cmd.process_group(0);
}

#[cfg(not(unix))]
pub(crate) fn configure_process_group(_cmd: &mut Command) {
    // shortcut: Windows grandchild ffmpeg cleanup relies on kill_on_drop; add Win32 Job Object when bundling Windows release
}

#[cfg(windows)]
pub(crate) fn hide_console_window(cmd: &mut Command) {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
pub(crate) fn hide_console_window(_cmd: &mut Command) {}

pub(crate) struct ProcessGroupGuard {
    #[cfg(unix)]
    pgid: Option<i32>,
}

impl ProcessGroupGuard {
    #[cfg(unix)]
    pub(crate) fn new(pid: u32) -> Self {
        Self {
            pgid: i32::try_from(pid).ok().filter(|&p| p > 0),
        }
    }

    #[cfg(not(unix))]
    pub(crate) fn new(_pid: u32) -> Self {
        Self {}
    }

    pub(crate) fn disarm(&mut self) {
        #[cfg(unix)]
        {
            self.pgid = None;
        }
    }
}

impl Drop for ProcessGroupGuard {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Some(pgid) = self.pgid {
            // SAFETY: pgid is a positive process group ID created via process_group(0) for our child.
            unsafe {
                let _ = kill(-pgid, SIGKILL);
            }
        }
    }
}

#[cfg(all(unix, test))]
fn is_process_alive(pid: i32) -> bool {
    if let Ok(status) = std::fs::read_to_string(format!("/proc/{pid}/status"))
        && status.lines().any(|l| l.starts_with("State:\tZ"))
    {
        return false;
    }
    // SAFETY: Signal 0 checks existence without delivering a signal.
    unsafe { kill(pid, 0) == 0 }
}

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
    Completed {
        file_path: Option<PathBuf>,
        file_size_bytes: Option<u64>,
    },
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
    let trimmed = line.trim();
    let rest = if let Some(after) = trimmed.strip_prefix("PROG|") {
        after
    } else {
        // yt-dlp BreaklineStatusPrinter prefixes multi-line status with "<idx>: "
        let (prefix, after) = trimmed.split_once(": PROG|")?;
        if prefix.is_empty() || !prefix.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        after
    };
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

pub fn parse_final_path_line(line: &str) -> Option<PathBuf> {
    let rest = line.trim().strip_prefix("FINAL_PATH|")?.trim();
    if rest.is_empty() || rest.eq_ignore_ascii_case("NA") {
        None
    } else {
        Some(PathBuf::from(rest))
    }
}

pub fn classify_stderr_error(stderr: &str) -> String {
    let lower = stderr.to_lowercase();
    let detail = stderr
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| l.starts_with("ERROR:"))
        .or_else(|| stderr.lines().rev().map(str::trim).find(|l| !l.is_empty()))
        .unwrap_or("Unknown error.");

    let summary = if lower.contains("private video") {
        "This video is private and cannot be downloaded."
    } else if lower.contains("available in your country")
        || lower.contains("geo-restricted")
        || lower.contains("geo blocked")
    {
        "This video is geo-restricted in your region."
    } else if lower.contains("ffmpeg") || lower.contains("ffprobe") {
        "Media processing failed because ffmpeg/ffprobe is missing or encountered an error."
    } else if lower.contains("sign in to confirm")
        || lower.contains("http error 403")
        || lower.contains("unable to extract")
    {
        "Failed to extract video — try updating yt-dlp to the latest version."
    } else if lower.contains("temporary failure")
        || lower.contains("timed out")
        || lower.contains("unable to download")
        || lower.contains("connection")
        || lower.contains("network is unreachable")
    {
        "Connection failed — please check your internet connection."
    } else {
        "Download failed in yt-dlp."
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

pub(crate) async fn read_tail_stderr<R: AsyncRead + Unpin>(
    mut reader: R,
    max_bytes: usize,
) -> String {
    let mut tail = Vec::new();
    let mut chunk = [0u8; 4096];

    loop {
        match reader.read(&mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if n >= max_bytes {
                    tail.clear();
                    tail.extend_from_slice(&chunk[n - max_bytes..n]);
                } else {
                    let overflow = tail.len().saturating_add(n).saturating_sub(max_bytes);
                    if overflow > 0 {
                        tail.drain(..overflow);
                    }
                    tail.extend_from_slice(&chunk[..n]);
                }
            }
        }
    }

    String::from_utf8_lossy(&tail).into_owned()
}

fn parse_stdout_line_event(line: &str) -> Option<DownloadEvent> {
    if let Some(progress) = parse_progress_line(line) {
        Some(DownloadEvent::Progress(progress))
    } else if is_merging_line(line) {
        Some(DownloadEvent::Merging)
    } else {
        None
    }
}

#[cfg(test)]
async fn collect_stdout_events<R: AsyncRead + Unpin>(reader: R) -> Vec<DownloadEvent> {
    let mut buf_reader = BufReader::new(reader);
    let mut raw_line = Vec::new();
    let mut events = Vec::new();

    loop {
        raw_line.clear();
        match buf_reader.read_until(b'\n', &mut raw_line).await {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let line = String::from_utf8_lossy(&raw_line);
                if let Some(ev) = parse_stdout_line_event(&line) {
                    events.push(ev);
                }
            }
        }
    }

    events
}

pub fn download_stream(yt_dlp: PathBuf, args: Vec<OsString>) -> impl Stream<Item = DownloadEvent> {
    stream::channel(
        64,
        move |mut output: iced::futures::channel::mpsc::Sender<DownloadEvent>| async move {
            let mut cmd = Command::new(yt_dlp);
            cmd.args(args)
                .env("PYTHONUNBUFFERED", "1")
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true);
            configure_process_group(&mut cmd);
            hide_console_window(&mut cmd);

            let mut child = match cmd.spawn() {
                Ok(c) => c,
                Err(e) => {
                    let _ = output
                        .send(DownloadEvent::Failed(format!(
                            "Failed to launch yt-dlp: {e}"
                        )))
                        .await;
                    return;
                }
            };

            let mut pgroup_guard = child.id().map(ProcessGroupGuard::new);

            let stderr_handle = child.stderr.take().map(|stderr| {
                tokio::spawn(async move { read_tail_stderr(stderr, MAX_STDERR_BYTES).await })
            });

            let mut final_path: Option<PathBuf> = None;
            let mut last_downloaded: Option<u64> = None;

            if let Some(stdout) = child.stdout.take() {
                let mut reader = BufReader::new(stdout);
                let mut raw_line = Vec::new();
                loop {
                    raw_line.clear();
                    match reader.read_until(b'\n', &mut raw_line).await {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {
                            let line = String::from_utf8_lossy(&raw_line);
                            if let Some(path) = parse_final_path_line(&line) {
                                final_path = Some(path);
                            } else if let Some(ev) = parse_stdout_line_event(&line) {
                                if let DownloadEvent::Progress(ref p) = ev {
                                    last_downloaded = p.total_bytes.or(Some(p.downloaded_bytes));
                                }
                                let _ = output.send(ev).await;
                            }
                        }
                    }
                }
            }

            let status = child.wait().await;
            if let Some(guard) = pgroup_guard.as_mut() {
                guard.disarm();
            }

            let stderr_text = match stderr_handle {
                Some(handle) => handle.await.unwrap_or_default(),
                None => String::new(),
            };

            match status {
                Ok(exit) if exit.success() => {
                    let file_size_bytes = final_path
                        .as_deref()
                        .and_then(|p| std::fs::metadata(p).ok().map(|m| m.len()))
                        .or(last_downloaded);
                    let _ = output
                        .send(DownloadEvent::Completed {
                            file_path: final_path,
                            file_size_bytes,
                        })
                        .await;
                }
                Ok(exit) => {
                    let msg = if stderr_text.trim().is_empty() {
                        format!("yt-dlp exited with code {:?}.", exit.code())
                    } else {
                        classify_stderr_error(&stderr_text)
                    };
                    let _ = output.send(DownloadEvent::Failed(msg)).await;
                }
                Err(e) => {
                    let _ = output
                        .send(DownloadEvent::Failed(format!(
                            "Failed while waiting for yt-dlp: {e}"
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

        let indexed = parse_progress_line("1: PROG|750|1000|NA|2048|1|downloading").unwrap();
        assert!((indexed.percent - 75.0).abs() < 0.1);
        assert_eq!(indexed.eta_secs, Some(1));

        assert!(parse_progress_line("[download] Destination: foo.mp4").is_none());
    }

    #[test]
    fn classifies_common_yt_dlp_stderr_errors() {
        assert!(
            classify_stderr_error("ERROR: Private video. Sign in if you've been granted access")
                .to_lowercase()
                .contains("private")
        );
        assert!(classify_stderr_error(
            "ERROR: Video unavailable. The uploader has not made this video available in your country"
        )
        .to_lowercase()
        .contains("geo-restricted"));
        assert!(classify_stderr_error(
            "ERROR: Unable to download webpage: <urlopen error [Errno -3] Temporary failure in name resolution>"
        )
        .to_lowercase()
        .contains("connection"));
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

    #[test]
    fn parses_finished_zero_total_and_invalid_numeric_progress() {
        let done = parse_progress_line("PROG|500|NA|NA|NA|NA|finished").unwrap();
        assert!((done.percent - 100.0).abs() < 0.01);

        let zero = parse_progress_line("PROG|0|0|0|-5.0|NaN|downloading").unwrap();
        assert!(zero.total_bytes.is_none());
        assert!((zero.percent - 0.0).abs() < 0.01);
        assert!(zero.speed_bps.is_none());
        assert!(zero.eta_secs.is_none());
    }

    #[test]
    fn prioritizes_http_403_over_unable_to_download_and_picks_error_line() {
        let stderr = "WARNING: something\nERROR: unable to download video data: HTTP Error 403: Forbidden\nPlease report this issue on https://yt-dlp.org\n";
        let msg = classify_stderr_error(stderr);
        assert!(
            msg.to_lowercase().contains("updating yt-dlp"),
            "expected yt-dlp update hint, got: {msg}"
        );
        assert!(
            msg.contains("Detail: ERROR: unable to download video data: HTTP Error 403: Forbidden"),
            "expected ERROR line as detail, got: {msg}"
        );
    }

    #[tokio::test]
    async fn drains_large_stderr_and_retains_tail_error_line() {
        let mut payload = vec![b'x'; MAX_STDERR_BYTES + 4096];
        payload.extend_from_slice(b"\nERROR: Private video\n");
        let tail = read_tail_stderr(payload.as_slice(), MAX_STDERR_BYTES).await;
        assert!(tail.len() <= MAX_STDERR_BYTES);
        assert!(tail.contains("ERROR: Private video"));
    }

    #[tokio::test]
    async fn handles_non_utf8_stdout_lines_without_stopping_progress() {
        let mut raw = Vec::new();
        raw.extend_from_slice(b"[Merger] Merging into \"bad_\xff\xfe_name.mp4\"\n");
        raw.extend_from_slice(b"PROG|500|1000|NA|100|5|downloading\n");

        let events = collect_stdout_events(raw.as_slice()).await;
        assert!(matches!(events.first(), Some(DownloadEvent::Merging)));
        assert!(
            matches!(events.get(1), Some(DownloadEvent::Progress(p)) if (p.percent - 50.0).abs() < 0.1)
        );
    }

    #[test]
    fn parses_final_path_line_output() {
        assert_eq!(
            parse_final_path_line("FINAL_PATH|/home/han/Downloads/video.mp4\n"),
            Some(PathBuf::from("/home/han/Downloads/video.mp4"))
        );
        assert_eq!(parse_final_path_line("FINAL_PATH|NA"), None);
        assert_eq!(parse_final_path_line("other line"), None);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn dropping_process_group_guard_kills_grandchild_process() {
        let marker = std::env::temp_dir().join(format!("yt_dl_pgroup_test_{}", std::process::id()));
        let _ = std::fs::remove_file(&marker);

        let mut cmd = Command::new("sh");
        cmd.args([
            "-c",
            &format!("sleep 30 & echo $! > {}; wait", marker.display()),
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
        configure_process_group(&mut cmd);

        let child = cmd.spawn().unwrap();
        let pid = child.id().unwrap();
        let guard = ProcessGroupGuard::new(pid);

        // Wait briefly for grandchild PID to be written
        let mut grandchild_pid = None;
        for _ in 0..40 {
            if let Ok(content) = std::fs::read_to_string(&marker)
                && let Ok(p) = content.trim().parse::<i32>()
            {
                grandchild_pid = Some(p);
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        let gpid = grandchild_pid.expect("grandchild pid should be recorded");

        drop(guard);
        drop(child);
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;

        assert!(
            !is_process_alive(gpid),
            "grandchild process {gpid} should be terminated when process group is dropped"
        );
        let _ = std::fs::remove_file(&marker);
    }
}
