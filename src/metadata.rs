use crate::download::{ProcessGroupGuard, configure_process_group, hide_console_window};
use serde::Deserialize;
use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

pub const PROGRESS_TEMPLATE: &str = "download:PROG|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s|%(progress.status)s";
pub const FINAL_PATH_PRINT: &str = "after_move:FINAL_PATH|%(filepath)s";
const MAX_THUMBNAIL_BYTES: usize = 8 * 1024 * 1024;
const METADATA_TIMEOUT_SECS: u64 = 30;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoMetadata {
    pub title: String,
    pub channel: String,
    pub duration_secs: Option<u64>,
    pub thumbnail_url: Option<String>,
    pub available_resolutions: Vec<Resolution>,
    pub estimated_video_bytes: Vec<(Resolution, u64)>,
    pub estimated_audio_bytes: Option<u64>,
    pub has_stereo_audio: bool,
    pub is_playlist_url: bool,
}

impl VideoMetadata {
    pub fn estimated_bytes(&self, mode: DownloadMode, resolution: Resolution) -> Option<u64> {
        match mode {
            DownloadMode::AudioOnly => self.estimated_audio_bytes,
            DownloadMode::VideoAudio => self
                .estimated_video_bytes
                .iter()
                .find(|(r, _)| *r == resolution)
                .map(|(_, bytes)| *bytes),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DownloadMode {
    #[default]
    VideoAudio,
    AudioOnly,
}

impl fmt::Display for DownloadMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::VideoAudio => write!(f, "Video + Audio"),
            Self::AudioOnly => write!(f, "Audio Only"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VideoContainer {
    #[default]
    Mp4,
    Mkv,
}

impl VideoContainer {
    pub const ALL: &'static [Self] = &[Self::Mp4, Self::Mkv];

    pub fn as_arg(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Mkv => "mkv",
        }
    }
}

impl fmt::Display for VideoContainer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Mp4 => write!(f, "MP4"),
            Self::Mkv => write!(f, "MKV"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AudioFormat {
    #[default]
    Mp3,
    M4a,
    Opus,
}

impl AudioFormat {
    pub const ALL: &'static [Self] = &[Self::Mp3, Self::M4a, Self::Opus];

    pub fn as_arg(self) -> &'static str {
        match self {
            Self::Mp3 => "mp3",
            Self::M4a => "m4a",
            Self::Opus => "opus",
        }
    }
}

impl fmt::Display for AudioFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Mp3 => write!(f, "MP3"),
            Self::M4a => write!(f, "M4A"),
            Self::Opus => write!(f, "Opus"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Resolution {
    P360,
    P480,
    P720,
    #[default]
    P1080,
    P1440,
    P2160,
}

impl Resolution {
    pub fn height(self) -> u32 {
        match self {
            Self::P360 => 360,
            Self::P480 => 480,
            Self::P720 => 720,
            Self::P1080 => 1080,
            Self::P1440 => 1440,
            Self::P2160 => 2160,
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::P360 => "360p",
            Self::P480 => "480p",
            Self::P720 => "720p",
            Self::P1080 => "1080p",
            Self::P1440 => "2K",
            Self::P2160 => "4K",
        }
    }

    fn from_height(h: u32) -> Option<Self> {
        match h {
            2160.. => Some(Self::P2160),
            1440..=2159 => Some(Self::P1440),
            1080..=1439 => Some(Self::P1080),
            720..=1079 => Some(Self::P720),
            480..=719 => Some(Self::P480),
            360..=479 => Some(Self::P360),
            _ => None,
        }
    }
}

impl fmt::Display for Resolution {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::P360 => write!(f, "360p"),
            Self::P480 => write!(f, "480p"),
            Self::P720 => write!(f, "720p"),
            Self::P1080 => write!(f, "1080p"),
            Self::P1440 => write!(f, "1440p (2K)"),
            Self::P2160 => write!(f, "2160p (4K)"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadOptions {
    pub mode: DownloadMode,
    pub video_container: VideoContainer,
    pub audio_format: AudioFormat,
    pub resolution: Resolution,
    pub output_dir: PathBuf,
    pub rate_limit: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
struct RawMetadata {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    channel: Option<String>,
    #[serde(default)]
    uploader: Option<String>,
    #[serde(default)]
    duration: Option<f64>,
    #[serde(default)]
    thumbnail: Option<String>,
    #[serde(default)]
    formats: Option<Vec<RawFormat>>,
}

#[derive(Debug, Deserialize, Default)]
struct RawFormat {
    #[serde(default)]
    width: Option<u32>,
    #[serde(default)]
    height: Option<u32>,
    #[serde(default)]
    filesize: Option<u64>,
    #[serde(default)]
    filesize_approx: Option<u64>,
    #[serde(default)]
    vcodec: Option<String>,
    #[serde(default)]
    acodec: Option<String>,
    #[serde(default)]
    audio_channels: Option<u32>,
    #[serde(default)]
    tbr: Option<f64>,
    #[serde(default)]
    abr: Option<f64>,
}

fn estimate_format_bytes(
    fmt: &RawFormat,
    duration_secs: Option<u64>,
    audio_only: bool,
) -> Option<u64> {
    if let Some(sz) = fmt.filesize.or(fmt.filesize_approx).filter(|&v| v > 0) {
        return Some(sz);
    }
    let dur = duration_secs? as f64;
    let kbps = if audio_only {
        fmt.abr.or(fmt.tbr)
    } else {
        fmt.tbr
    }?;
    if kbps.is_finite() && kbps > 0.0 && dur > 0.0 {
        // kbps * 1000 / 8 * seconds
        Some(((kbps * 125.0) * dur).round() as u64)
    } else {
        None
    }
}

pub fn parse_metadata_json(raw: &str, original_url: &str) -> Result<VideoMetadata, String> {
    if raw.trim().is_empty() {
        return Err("yt-dlp returned empty metadata output.".to_string());
    }

    let parsed: RawMetadata = serde_json::Deserializer::from_str(raw)
        .into_iter::<RawMetadata>()
        .next()
        .ok_or_else(|| "yt-dlp returned empty metadata output.".to_string())?
        .map_err(|e| format!("Failed to parse metadata JSON from yt-dlp: {e}"))?;

    let title = parsed
        .title
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Untitled".to_string());

    let channel = parsed
        .channel
        .filter(|s| !s.trim().is_empty())
        .or_else(|| parsed.uploader.filter(|s| !s.trim().is_empty()))
        .unwrap_or_else(|| "Unknown".to_string());

    let duration_secs = parsed
        .duration
        .filter(|d| d.is_finite() && *d >= 0.0)
        .map(|d| d.round() as u64);

    let thumbnail_url = parsed.thumbnail.filter(|s| !s.trim().is_empty());

    let formats = parsed.formats.unwrap_or_default();

    let mut available_resolutions: Vec<Resolution> = Vec::new();
    let mut best_audio_bytes: Option<u64> = None;
    let mut video_only_bytes_by_res: std::collections::BTreeMap<Resolution, (u64, bool)> =
        std::collections::BTreeMap::new();
    let mut has_stereo_audio = false;

    for f in &formats {
        let has_audio = f
            .acodec
            .as_deref()
            .is_some_and(|c| !c.is_empty() && !c.eq_ignore_ascii_case("none"));
        let has_video = f
            .vcodec
            .as_deref()
            .map(|c| !c.is_empty() && !c.eq_ignore_ascii_case("none"))
            .unwrap_or(f.height.is_some());

        if has_audio && f.audio_channels.unwrap_or(2) >= 2 {
            has_stereo_audio = true;
        }

        if has_audio
            && !has_video
            && let Some(sz) = estimate_format_bytes(f, duration_secs, true)
        {
            best_audio_bytes = Some(best_audio_bytes.map_or(sz, |cur| cur.max(sz)));
        }

        let effective_side = match (f.width, f.height) {
            (Some(w), Some(h)) if w > 0 && h > 0 => Some(w.min(h)),
            (_, Some(h)) if h > 0 => Some(h),
            _ => None,
        };

        if let Some(res) = effective_side.and_then(Resolution::from_height) {
            available_resolutions.push(res);
            if let Some(sz) = estimate_format_bytes(f, duration_secs, false) {
                video_only_bytes_by_res
                    .entry(res)
                    .and_modify(|(cur, cur_muxed)| {
                        if sz > *cur {
                            *cur = sz;
                            *cur_muxed = has_audio;
                        }
                    })
                    .or_insert((sz, has_audio));
            }
        }
    }

    available_resolutions.sort_unstable_by(|a, b| b.cmp(a));
    available_resolutions.dedup();

    if available_resolutions.is_empty() {
        available_resolutions = vec![
            Resolution::P1080,
            Resolution::P720,
            Resolution::P480,
            Resolution::P360,
        ];
    }

    let estimated_video_bytes: Vec<(Resolution, u64)> = video_only_bytes_by_res
        .into_iter()
        .map(|(res, (sz, is_muxed))| {
            let total = if is_muxed {
                sz
            } else {
                sz.saturating_add(best_audio_bytes.unwrap_or(0))
            };
            (res, total)
        })
        .collect();

    let is_playlist_url = original_url.contains("list=") || original_url.contains("/playlist");

    Ok(VideoMetadata {
        title,
        channel,
        duration_secs,
        thumbnail_url,
        available_resolutions,
        estimated_video_bytes,
        estimated_audio_bytes: best_audio_bytes,
        has_stereo_audio,
        is_playlist_url,
    })
}

pub fn format_duration(secs: Option<u64>) -> String {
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

pub fn build_download_args(
    url: &str,
    opts: &DownloadOptions,
    ffmpeg_path: Option<&Path>,
) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec![
        "--newline".into(),
        "--no-quiet".into(),
        "--progress".into(),
        "--color".into(),
        "no_color".into(),
        "--no-playlist".into(),
        "--progress-template".into(),
        PROGRESS_TEMPLATE.into(),
        "--print".into(),
        FINAL_PATH_PRINT.into(),
        "-P".into(),
        opts.output_dir.as_os_str().to_os_string(),
    ];

    if let Some(limit) = &opts.rate_limit {
        args.push("-r".into());
        args.push(limit.into());
    }

    if let Some(ffmpeg) = ffmpeg_path {
        args.push("--ffmpeg-location".into());
        args.push(ffmpeg.as_os_str().to_os_string());
    }

    match opts.mode {
        DownloadMode::VideoAudio => {
            let h = opts.resolution.height();
            let sort_spec = match opts.video_container {
                VideoContainer::Mp4 => format!("res:{h},ext:mp4:m4a"),
                VideoContainer::Mkv => format!("res:{h}"),
            };
            args.push("-f".into());
            args.push("bv*+ba/b".into());
            args.push("-S".into());
            args.push(sort_spec.into());
            args.push("--merge-output-format".into());
            args.push(opts.video_container.as_arg().into());
        }
        DownloadMode::AudioOnly => {
            args.push("-f".into());
            args.push("ba/b".into());
            args.push("-x".into());
            args.push("--audio-format".into());
            args.push(opts.audio_format.as_arg().into());
        }
    }

    args.push("--".into());
    args.push(url.into());
    args
}

pub fn build_metadata_args(url: &str) -> Vec<String> {
    vec![
        "--dump-json".to_string(),
        "--no-warnings".to_string(),
        "--no-playlist".to_string(),
        "--".to_string(),
        url.to_string(),
    ]
}

pub async fn fetch_metadata(yt_dlp: PathBuf, url: String) -> Result<VideoMetadata, String> {
    let args = build_metadata_args(&url);
    let mut cmd = Command::new(yt_dlp);
    cmd.args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    configure_process_group(&mut cmd);
    hide_console_window(&mut cmd);

    let child = cmd
        .spawn()
        .map_err(|e| format!("Failed to launch yt-dlp: {e}"))?;
    let mut pgroup_guard = child.id().map(ProcessGroupGuard::new);

    let output = tokio::time::timeout(
        Duration::from_secs(METADATA_TIMEOUT_SECS),
        child.wait_with_output(),
    )
    .await
    .map_err(|_| {
        format!(
            "Metadata request timed out ({METADATA_TIMEOUT_SECS}s) — please check your internet connection."
        )
    })?
    .map_err(|e| format!("Failed to launch yt-dlp: {e}"))?;

    if let Some(guard) = pgroup_guard.as_mut() {
        guard.disarm();
    }

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let msg = stderr.trim();
        return Err(if msg.is_empty() {
            format!("yt-dlp exited with code {:?}.", output.status.code())
        } else {
            msg.to_string()
        });
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_metadata_json(&stdout, &url)
}

fn exceeds_thumbnail_limit(content_length: Option<u64>) -> bool {
    content_length.is_some_and(|len| len > MAX_THUMBNAIL_BYTES as u64)
}

pub async fn fetch_thumbnail(url: String) -> Option<Vec<u8>> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .ok()?;
    let mut resp = client.get(url).send().await.ok()?;
    if !resp.status().is_success() || exceeds_thumbnail_limit(resp.content_length()) {
        return None;
    }

    let mut bytes = Vec::new();
    while let Some(chunk) = resp.chunk().await.ok()? {
        if bytes.len().saturating_add(chunk.len()) > MAX_THUMBNAIL_BYTES {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    Some(bytes)
}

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
            vec![
                Resolution::P2160,
                Resolution::P1080,
                Resolution::P720,
                Resolution::P360
            ]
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
            rate_limit: Some("5M".to_string()),
        };
        let args = build_download_args(
            "https://youtu.be/abc",
            &opts,
            Some(Path::new("/usr/bin/ffmpeg")),
        );
        let strs: Vec<String> = args
            .iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        assert!(strs.contains(&"--newline".to_string()));
        assert!(strs.contains(&"--no-quiet".to_string()));
        assert!(strs.contains(&"--progress".to_string()));
        assert!(strs.contains(&"--no-playlist".to_string()));
        assert!(strs.contains(&"--print".to_string()));
        assert!(strs.contains(&FINAL_PATH_PRINT.to_string()));
        assert!(strs.contains(&"-r".to_string()));
        assert!(strs.contains(&"5M".to_string()));
        assert!(strs.contains(&"--merge-output-format".to_string()));
        assert!(strs.contains(&"mp4".to_string()));
        assert!(strs.contains(&"--ffmpeg-location".to_string()));
        let sep_pos = strs.iter().position(|s| s == "--").unwrap();
        assert_eq!(strs[sep_pos + 1], "https://youtu.be/abc");

        let audio_opts = DownloadOptions {
            mode: DownloadMode::AudioOnly,
            audio_format: AudioFormat::Opus,
            ..opts
        };
        let audio_args: Vec<String> =
            build_download_args("https://youtu.be/abc", &audio_opts, None)
                .iter()
                .map(|s| s.to_string_lossy().into_owned())
                .collect();
        assert!(audio_args.contains(&"-x".to_string()));
        assert!(audio_args.contains(&"--audio-format".to_string()));
        assert!(audio_args.contains(&"opus".to_string()));
    }

    #[test]
    fn parses_null_formats_and_buckets_vertical_shorts_by_shorter_side() {
        let null_formats = r#"{
            "title": "Upcoming",
            "formats": null
        }"#;
        let meta = parse_metadata_json(null_formats, "https://youtu.be/xyz").unwrap();
        assert!(!meta.available_resolutions.is_empty());

        let vertical_short = r#"{
            "title": "Vertical Short",
            "formats": [
                {"width": 1080, "height": 1920},
                {"width": 720, "height": 1280}
            ]
        }"#;
        let short_meta =
            parse_metadata_json(vertical_short, "https://youtube.com/shorts/abc").unwrap();
        assert_eq!(
            short_meta.available_resolutions,
            vec![Resolution::P1080, Resolution::P720]
        );

        let opts = DownloadOptions {
            mode: DownloadMode::VideoAudio,
            video_container: VideoContainer::Mp4,
            audio_format: AudioFormat::Mp3,
            resolution: Resolution::P1080,
            output_dir: PathBuf::from("/tmp"),
            rate_limit: None,
        };
        let args: Vec<String> = build_download_args("https://youtube.com/shorts/abc", &opts, None)
            .iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        let f_idx = args.iter().position(|s| s == "-f").unwrap();
        assert_eq!(args[f_idx + 1], "bv*+ba/b");
        let s_idx = args.iter().position(|s| s == "-S").unwrap();
        assert_eq!(args[s_idx + 1], "res:1080,ext:mp4:m4a");
        assert!(!args.iter().any(|s| s.contains("width>=height")));
    }

    #[test]
    fn builds_safe_metadata_fetch_args_with_no_playlist_and_separator() {
        let args = build_metadata_args("https://youtube.com/watch?v=1&list=PL1");
        assert!(args.contains(&"--dump-json".to_string()));
        assert!(args.contains(&"--no-playlist".to_string()));
        let sep_pos = args.iter().position(|s| s == "--").unwrap();
        assert_eq!(args[sep_pos + 1], "https://youtube.com/watch?v=1&list=PL1");
    }

    #[test]
    fn enforces_thumbnail_size_cap() {
        assert!(exceeds_thumbnail_limit(Some(
            MAX_THUMBNAIL_BYTES as u64 + 1
        )));
        assert!(!exceeds_thumbnail_limit(Some(1024)));
        assert!(!exceeds_thumbnail_limit(None));
    }
}
