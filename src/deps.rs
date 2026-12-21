#![allow(dead_code)] // Removed in Task 5 once wired into main.rs

use std::env;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dependencies {
    pub yt_dlp: Option<PathBuf>,
    pub ffmpeg: Option<PathBuf>,
}

impl Dependencies {
    pub fn missing_warning(&self) -> Option<String> {
        match (&self.yt_dlp, &self.ffmpeg) {
            (None, None) => Some(
                "Binary yt-dlp dan ffmpeg tidak ditemukan (di folder aplikasi maupun PATH). \
                 Instal keduanya terlebih dahulu agar aplikasi dapat mengunduh dan menggabungkan media."
                    .to_string(),
            ),
            (None, Some(_)) => Some(
                "Binary yt-dlp tidak ditemukan (di folder aplikasi maupun PATH). \
                 Instal yt-dlp terlebih dahulu agar dapat mengambil info dan mengunduh video."
                    .to_string(),
            ),
            (Some(_), None) => Some(
                "Binary ffmpeg tidak ditemukan (di folder aplikasi maupun PATH). \
                 Penggabungan video resolusi tinggi dan konversi audio (MP3/M4A/Opus) membutuhkan ffmpeg."
                    .to_string(),
            ),
            (Some(_), Some(_)) => None,
        }
    }
}

pub fn binary_filename(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

pub fn find_binary(
    name: &str,
    bundled_dir: Option<&Path>,
    path_env: Option<&OsStr>,
) -> Option<PathBuf> {
    let filename = binary_filename(name);

    if let Some(dir) = bundled_dir {
        let candidate = dir.join(&filename);
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    if let Some(paths) = path_env {
        for dir in env::split_paths(paths) {
            let candidate = dir.join(&filename);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

pub fn detect_dependencies() -> Dependencies {
    let exe_dir = env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let path_env = env::var_os("PATH");

    Dependencies {
        yt_dlp: find_binary("yt-dlp", exe_dir.as_deref(), path_env.as_deref()),
        ffmpeg: find_binary("ffmpeg", exe_dir.as_deref(), path_env.as_deref()),
    }
}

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
        let both_missing = Dependencies {
            yt_dlp: None,
            ffmpeg: None,
        };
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
