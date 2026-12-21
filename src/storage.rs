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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub theme: AppTheme,
    pub default_output_dir: PathBuf,
    pub max_concurrent_downloads: usize,
    pub rate_limit: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: AppTheme::Dark,
            default_output_dir: default_downloads_dir(),
            max_concurrent_downloads: 3,
            rate_limit: String::new(),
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
}

pub fn default_downloads_dir() -> PathBuf {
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
    let mut settings: AppSettings = load_json_from(&dir.join("settings.json")).unwrap_or_default();
    settings.max_concurrent_downloads = settings.max_concurrent_downloads.clamp(1, 5);
    if settings.default_output_dir.as_os_str().is_empty() {
        settings.default_output_dir = default_downloads_dir();
    }
    settings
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
            max_concurrent_downloads: 4,
            rate_limit: "5M".to_string(),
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
        }];
        let history_path = dir.join("history.json");
        save_json_to(&history_path, &history).unwrap();
        let loaded_history: Vec<HistoryEntry> = load_json_from(&history_path).unwrap();
        assert_eq!(loaded_history, history);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
