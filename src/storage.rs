use crate::deps::app_data_dir;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const MAX_HISTORY_ITEMS: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AppTheme {
    #[default]
    Dark,
    Light,
}

impl AppTheme {
    pub const ALL: &'static [Self] = &[Self::Dark, Self::Light];
}

impl fmt::Display for AppTheme {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Dark => write!(f, "Dark"),
            Self::Light => write!(f, "Light"),
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub theme: AppTheme,
    pub default_output_dir: PathBuf,
    #[serde(default)]
    pub output_dir_customized: bool,
    pub max_concurrent_downloads: usize,
    pub rate_limit: String,
    #[serde(default = "default_true")]
    pub desktop_notifications: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: AppTheme::Dark,
            default_output_dir: default_downloads_dir(),
            output_dir_customized: false,
            max_concurrent_downloads: 3,
            rate_limit: String::new(),
            desktop_notifications: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: u64,
    pub title: String,
    pub channel: String,
    pub url: String,
    pub format_label: String,
    pub output_dir: PathBuf,
    pub file_path: Option<PathBuf>,
    pub file_size_bytes: Option<u64>,
    pub is_audio: bool,
    #[serde(default)]
    pub completed_at_unix: Option<u64>,
    #[serde(default)]
    pub thumbnail_path: Option<PathBuf>,
}

pub fn now_unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn format_relative_timestamp(ts: u64, now: u64) -> String {
    let diff = now.saturating_sub(ts);
    if diff < 60 {
        return "Just now".to_string();
    }
    if diff < 3600 {
        return format!("{}m ago", diff / 60);
    }
    if diff < 86_400 {
        return format!("{}h ago", diff / 3600);
    }
    if diff < 172_800 {
        return "Yesterday".to_string();
    }
    let (year, month, day) = civil_from_days((ts / 86_400) as i64);
    let (now_year, _, _) = civil_from_days((now / 86_400) as i64);
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mon = MONTHS
        .get((month.saturating_sub(1)) as usize)
        .unwrap_or(&"");
    if year == now_year {
        format!("{mon} {day}")
    } else {
        format!("{mon} {day}, {year}")
    }
}

// Howard Hinnant's civil-from-days algorithm (Gregorian calendar, zero deps)
fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = (y + i64::from(m <= 2)) as i32;
    (year, m as u32, d as u32)
}

pub fn history_thumbnail_path(id: u64) -> Option<PathBuf> {
    Some(
        app_data_dir()?
            .join("thumbs")
            .join(format!("thumb_{id}.img")),
    )
}

pub fn save_history_thumbnail(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, bytes);
}

pub fn remove_history_thumbnail(path: &Path) {
    let _ = std::fs::remove_file(path);
}

const APP_DOWNLOADS_SUBDIR: &str = "AVGet";
const LEGACY_APP_DOWNLOADS_SUBDIR: &str = "YouTube Downloader";

fn legacy_downloads_dir() -> PathBuf {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    if let Some(h) = home {
        let base = PathBuf::from(h);
        let downloads = base.join("Downloads");
        if downloads.is_dir() {
            return downloads;
        }
        return base;
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn default_downloads_dir() -> PathBuf {
    legacy_downloads_dir().join(APP_DOWNLOADS_SUBDIR)
}

fn normalize_loaded_settings(
    mut settings: AppSettings,
    legacy_default: &Path,
    app_default: &Path,
) -> AppSettings {
    settings.max_concurrent_downloads = settings.max_concurrent_downloads.clamp(1, 5);
    let legacy_named_default = legacy_default.join(LEGACY_APP_DOWNLOADS_SUBDIR);
    if settings.default_output_dir.as_os_str().is_empty()
        || (!settings.output_dir_customized
            && (settings.default_output_dir == legacy_default
                || settings.default_output_dir == legacy_named_default))
    {
        settings.default_output_dir = app_default.to_path_buf();
    }
    settings
}

pub fn validate_rate_limit(raw: &str) -> Result<Option<String>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    let upper = trimmed.to_ascii_uppercase();
    let num_part = upper
        .strip_suffix(['K', 'M', 'G'])
        .unwrap_or(upper.as_str());

    if num_part.is_empty()
        || num_part.starts_with('-')
        || num_part.starts_with('+')
        || !num_part.chars().all(|c| c.is_ascii_digit() || c == '.')
    {
        return Err("Rate limit must be like 500K, 5M, 1.5M, or empty for unlimited.".to_string());
    }

    let val: f64 = num_part
        .parse()
        .map_err(|_| "Invalid numeric value for rate limit.".to_string())?;
    if !val.is_finite() || val <= 0.0 {
        return Err("Rate limit must be greater than zero.".to_string());
    }

    Ok(Some(upper))
}

fn load_json_from<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

fn save_json_to<T: Serialize + ?Sized>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create storage directory: {e}"))?;
    }
    let body = serde_json::to_string_pretty(value)
        .map_err(|e| format!("Failed to serialize data: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, body).map_err(|e| format!("Failed to write temp file: {e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("Failed to save file: {e}"))?;
    Ok(())
}

pub fn load_settings() -> AppSettings {
    let Some(dir) = app_data_dir() else {
        return AppSettings::default();
    };
    let settings: AppSettings = load_json_from(&dir.join("settings.json")).unwrap_or_default();
    let legacy = legacy_downloads_dir();
    let app_default = legacy.join(APP_DOWNLOADS_SUBDIR);
    normalize_loaded_settings(settings, &legacy, &app_default)
}

pub fn save_settings(settings: &AppSettings) {
    if let Some(dir) = app_data_dir() {
        let _ = save_json_to(&dir.join("settings.json"), settings);
    }
}

pub fn load_history() -> Vec<HistoryEntry> {
    let Some(dir) = app_data_dir() else {
        return Vec::new();
    };
    load_json_from(&dir.join("history.json")).unwrap_or_default()
}

pub fn save_history(entries: &[HistoryEntry]) {
    if let Some(dir) = app_data_dir() {
        let capped = if entries.len() > MAX_HISTORY_ITEMS {
            &entries[..MAX_HISTORY_ITEMS]
        } else {
            entries
        };
        let _ = save_json_to(&dir.join("history.json"), capped);
    }
}

pub fn open_path(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("Path does not exist: {}", path.display()));
    }

    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = Command::new("explorer");
        c.arg(path);
        c
    };

    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = Command::new("open");
        c.arg(path);
        c
    };

    #[cfg(all(unix, not(target_os = "macos")))]
    let mut cmd = {
        let mut c = Command::new("xdg-open");
        c.arg(path);
        c
    };

    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Failed to open {}: {e}", path.display()))
}

pub fn open_url(url: &str) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("Refusing to open non-HTTP URL.".to_string());
    }

    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = Command::new("rundll32");
        c.args(["url.dll,FileProtocolHandler", url]);
        c
    };

    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = Command::new("open");
        c.arg(url);
        c
    };

    #[cfg(all(unix, not(target_os = "macos")))]
    let mut cmd = {
        let mut c = Command::new("xdg-open");
        c.arg(url);
        c
    };

    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Failed to open browser: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_rate_limit_values() {
        assert_eq!(validate_rate_limit("").unwrap(), None);
        assert_eq!(validate_rate_limit("  ").unwrap(), None);
        assert_eq!(validate_rate_limit("5m").unwrap(), Some("5M".to_string()));
        assert_eq!(
            validate_rate_limit(" 500K ").unwrap(),
            Some("500K".to_string())
        );
        assert_eq!(
            validate_rate_limit("1.5M").unwrap(),
            Some("1.5M".to_string())
        );
        assert!(validate_rate_limit("-5M").is_err());
        assert!(validate_rate_limit("0M").is_err());
        assert!(validate_rate_limit("abc").is_err());
        assert!(validate_rate_limit("5M --exec").is_err());
    }

    #[test]
    fn roundtrips_settings_and_history_json() {
        let dir = std::env::temp_dir().join(format!("yt_dl_storage_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        let settings = AppSettings {
            theme: AppTheme::Light,
            default_output_dir: PathBuf::from("/tmp/out"),
            output_dir_customized: true,
            max_concurrent_downloads: 4,
            rate_limit: "5M".to_string(),
            desktop_notifications: false,
        };
        let settings_path = dir.join("settings.json");
        save_json_to(&settings_path, &settings).unwrap();
        let loaded_settings: AppSettings = load_json_from(&settings_path).unwrap();
        assert_eq!(loaded_settings, settings);

        let history = vec![HistoryEntry {
            id: 1,
            title: "Rust Demo".to_string(),
            channel: "CodeCraft".to_string(),
            url: "https://youtu.be/abc".to_string(),
            format_label: "1080p • MP4".to_string(),
            output_dir: PathBuf::from("/tmp/out"),
            file_path: Some(PathBuf::from("/tmp/out/Rust Demo.mp4")),
            file_size_bytes: Some(8_800_000),
            is_audio: false,
            completed_at_unix: Some(1_766_100_000),
            thumbnail_path: None,
        }];
        let history_path = dir.join("history.json");
        save_json_to(&history_path, &history).unwrap();
        let loaded_history: Vec<HistoryEntry> = load_json_from(&history_path).unwrap();
        assert_eq!(loaded_history, history);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn formats_relative_timestamps_cleanly() {
        let now = 1_766_300_000; // Dec 21, 2025
        assert_eq!(format_relative_timestamp(now - 10, now), "Just now");
        assert_eq!(format_relative_timestamp(now - 300, now), "5m ago");
        assert_eq!(format_relative_timestamp(now - 7200, now), "2h ago");
        assert_eq!(format_relative_timestamp(now - 90_000, now), "Yesterday");
        assert_eq!(format_relative_timestamp(now - 3 * 86_400, now), "Dec 18");
    }

    #[test]
    fn migrates_legacy_default_dir_unless_user_customized() {
        let legacy = PathBuf::from("/home/user/Downloads");
        let app_default = legacy.join(APP_DOWNLOADS_SUBDIR);

        let old_default = AppSettings {
            default_output_dir: legacy.clone(),
            output_dir_customized: false,
            ..AppSettings::default()
        };
        let migrated = normalize_loaded_settings(old_default, &legacy, &app_default);
        assert_eq!(migrated.default_output_dir, app_default);

        let explicit = AppSettings {
            default_output_dir: legacy.clone(),
            output_dir_customized: true,
            ..AppSettings::default()
        };
        let preserved = normalize_loaded_settings(explicit, &legacy, &app_default);
        assert_eq!(preserved.default_output_dir, legacy);

        assert_eq!(
            default_downloads_dir().file_name().and_then(|n| n.to_str()),
            Some(APP_DOWNLOADS_SUBDIR)
        );
    }
}
