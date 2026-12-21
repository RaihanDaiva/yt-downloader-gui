use std::env;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

const MIN_YT_DLP_BYTES: usize = 100 * 1024;
const MAX_YT_DLP_BYTES: usize = 80 * 1024 * 1024;
const YT_DLP_LATEST_RELEASE_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dependencies {
    pub yt_dlp: Option<PathBuf>,
    pub ffmpeg: Option<PathBuf>,
}

impl Dependencies {
    pub fn missing_warning(&self) -> Option<String> {
        match (&self.yt_dlp, &self.ffmpeg) {
            (None, None) => Some(
                "yt-dlp and ffmpeg binaries were not found (in app directory or PATH). \
                 Click 'Install yt-dlp' above and install ffmpeg to download and merge media."
                    .to_string(),
            ),
            (None, Some(_)) => Some(
                "yt-dlp binary was not found (in app directory or PATH). \
                 Click 'Install yt-dlp' above to download it automatically."
                    .to_string(),
            ),
            (Some(_), None) => Some(
                "ffmpeg binary was not found (in app directory or PATH). \
                 High-resolution video merging and audio conversion (MP3/M4A/Opus) require ffmpeg."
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

pub fn find_binary_in(
    name: &str,
    priority_dirs: &[&Path],
    path_env: Option<&OsStr>,
) -> Option<PathBuf> {
    let filename = binary_filename(name);

    for dir in priority_dirs {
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

#[cfg(test)]
pub fn find_binary(
    name: &str,
    bundled_dir: Option<&Path>,
    path_env: Option<&OsStr>,
) -> Option<PathBuf> {
    match bundled_dir {
        Some(dir) => find_binary_in(name, &[dir], path_env),
        None => find_binary_in(name, &[], path_env),
    }
}

pub fn app_data_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        env::var_os("LOCALAPPDATA")
            .or_else(|| env::var_os("APPDATA"))
            .map(|dir| PathBuf::from(dir).join("yt-downloader"))
    }
    #[cfg(target_os = "macos")]
    {
        env::var_os("HOME").map(|home| {
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("yt-downloader")
        })
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(xdg) = env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
            return Some(PathBuf::from(xdg).join("yt-downloader"));
        }
        env::var_os("HOME").map(|home| {
            PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("yt-downloader")
        })
    }
}

pub fn managed_bin_dir() -> Option<PathBuf> {
    app_data_dir().map(|d| d.join("bin"))
}

pub fn detect_dependencies() -> Dependencies {
    let managed = managed_bin_dir();
    let exe_dir = env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let path_env = env::var_os("PATH");

    let mut priority_dirs: Vec<&Path> = Vec::new();
    if let Some(dir) = managed.as_deref() {
        priority_dirs.push(dir);
    }
    if let Some(dir) = exe_dir.as_deref() {
        priority_dirs.push(dir);
    }

    Dependencies {
        yt_dlp: find_binary_in("yt-dlp", &priority_dirs, path_env.as_deref()),
        ffmpeg: find_binary_in("ffmpeg", &priority_dirs, path_env.as_deref()),
    }
}

pub fn yt_dlp_download_url(os: &str, arch: &str) -> &'static str {
    match (os, arch) {
        ("windows", _) => "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe",
        ("macos", _) => "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos",
        ("linux", "x86_64") => {
            "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux"
        }
        ("linux", "aarch64") => {
            "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux_aarch64"
        }
        _ => "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp",
    }
}

fn validate_binary_size(size: usize) -> Result<(), String> {
    if size < MIN_YT_DLP_BYTES {
        return Err("Downloaded yt-dlp file is unexpectedly small or corrupted.".to_string());
    }
    if size > MAX_YT_DLP_BYTES {
        return Err("Downloaded yt-dlp file exceeded safety size limit.".to_string());
    }
    Ok(())
}

pub fn parse_release_tag_from_location(location: &str) -> Option<String> {
    let (_, tag) = location.rsplit_once("/tag/")?;
    let trimmed = tag.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn parse_version_parts(version: &str) -> Vec<u32> {
    version
        .trim()
        .split('.')
        .filter_map(|part| part.parse::<u32>().ok())
        .collect()
}

pub fn is_up_to_date(installed: &str, latest: &str) -> bool {
    let inst_parts = parse_version_parts(installed);
    let latest_parts = parse_version_parts(latest);
    if !inst_parts.is_empty() && !latest_parts.is_empty() {
        inst_parts >= latest_parts
    } else {
        installed.trim() == latest.trim()
    }
}

pub async fn fetch_latest_yt_dlp_version() -> Option<String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("yt-downloader-gui")
        .build()
        .ok()?;
    let resp = client.get(YT_DLP_LATEST_RELEASE_URL).send().await.ok()?;
    let location = resp
        .headers()
        .get(reqwest::header::LOCATION)?
        .to_str()
        .ok()?;
    parse_release_tag_from_location(location)
}

pub async fn get_yt_dlp_version(yt_dlp: PathBuf) -> Option<String> {
    let fut = Command::new(yt_dlp)
        .arg("--version")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output();

    let output = tokio::time::timeout(Duration::from_secs(15), fut)
        .await
        .ok()?
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let ver = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if ver.is_empty() { None } else { Some(ver) }
}

pub async fn update_yt_dlp() -> Result<(PathBuf, String), String> {
    let target_dir = managed_bin_dir()
        .ok_or_else(|| "Could not determine application data directory.".to_string())?;
    let url = yt_dlp_download_url(env::consts::OS, env::consts::ARCH);

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
        .user_agent("yt-downloader-gui")
        .build()
        .map_err(|e| format!("Failed to initialize HTTP client: {e}"))?;

    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Failed to download yt-dlp from GitHub: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "GitHub returned HTTP {} while downloading yt-dlp.",
            resp.status()
        ));
    }

    if let Some(len) = resp.content_length()
        && len > MAX_YT_DLP_BYTES as u64
    {
        return Err("Remote yt-dlp binary exceeds safety size limit.".to_string());
    }

    let mut data = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Failed while downloading yt-dlp: {e}"))?
    {
        if data.len().saturating_add(chunk.len()) > MAX_YT_DLP_BYTES {
            return Err("Downloaded yt-dlp file exceeded safety size limit.".to_string());
        }
        data.extend_from_slice(&chunk);
    }

    validate_binary_size(data.len())?;

    let target_path = target_dir.join(binary_filename("yt-dlp"));
    let write_path = target_path.clone();

    tokio::task::spawn_blocking(move || -> Result<(), String> {
        std::fs::create_dir_all(&target_dir)
            .map_err(|e| format!("Failed to create directory {}: {e}", target_dir.display()))?;

        let tmp_path = target_dir.join(format!("{}.tmp", binary_filename("yt-dlp")));
        std::fs::write(&tmp_path, &data)
            .map_err(|e| format!("Failed to write temporary yt-dlp binary: {e}"))?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let perms = std::fs::Permissions::from_mode(0o755);
            std::fs::set_permissions(&tmp_path, perms)
                .map_err(|e| format!("Failed to mark yt-dlp executable: {e}"))?;
        }

        std::fs::rename(&tmp_path, &write_path)
            .map_err(|e| format!("Failed to install updated yt-dlp binary: {e}"))?;
        Ok(())
    })
    .await
    .map_err(|e| format!("Failed to save yt-dlp binary: {e}"))??;

    let Some(version) = get_yt_dlp_version(target_path.clone()).await else {
        let _ = std::fs::remove_file(&target_path);
        return Err("Downloaded yt-dlp binary failed verification (--version).".to_string());
    };

    // Best-effort clear yt-dlp cache so stale YouTube player scripts do not persist
    let _ = tokio::time::timeout(
        Duration::from_secs(10),
        Command::new(&target_path)
            .arg("--rm-cache-dir")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .status(),
    )
    .await;

    Ok((target_path, version))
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
        assert!(!msg.contains("yt-dlp binary was not found"));
        assert!(msg.contains("ffmpeg"));

        let all_ok = Dependencies {
            yt_dlp: Some(PathBuf::from("/usr/bin/yt-dlp")),
            ffmpeg: Some(PathBuf::from("/usr/bin/ffmpeg")),
        };
        assert!(all_ok.missing_warning().is_none());
    }

    #[test]
    fn prefers_managed_binary_over_bundled_and_path() {
        let base = std::env::temp_dir().join("yt_dl_test_deps_managed");
        let _ = fs::remove_dir_all(&base);
        let managed = base.join("managed");
        let bundled = base.join("bundled");
        let sys_path = base.join("sys");
        fs::create_dir_all(&managed).unwrap();
        fs::create_dir_all(&bundled).unwrap();
        fs::create_dir_all(&sys_path).unwrap();

        let bin_name = binary_filename("yt-dlp");
        let managed_bin = managed.join(&bin_name);
        let bundled_bin = bundled.join(&bin_name);
        let sys_bin = sys_path.join(&bin_name);
        fs::write(&managed_bin, b"").unwrap();
        fs::write(&bundled_bin, b"").unwrap();
        fs::write(&sys_bin, b"").unwrap();

        let found = find_binary_in(
            "yt-dlp",
            &[managed.as_path(), bundled.as_path()],
            Some(sys_path.as_os_str()),
        );
        assert_eq!(found, Some(managed_bin));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn selects_correct_github_release_asset_for_each_platform() {
        assert!(yt_dlp_download_url("linux", "x86_64").ends_with("/yt-dlp_linux"));
        assert!(yt_dlp_download_url("linux", "aarch64").ends_with("/yt-dlp_linux_aarch64"));
        assert!(yt_dlp_download_url("macos", "aarch64").ends_with("/yt-dlp_macos"));
        assert!(yt_dlp_download_url("windows", "x86_64").ends_with("/yt-dlp.exe"));
        assert!(yt_dlp_download_url("freebsd", "x86_64").ends_with("/yt-dlp"));
    }

    #[test]
    fn validates_downloaded_binary_size_bounds() {
        assert!(validate_binary_size(512).is_err());
        assert!(validate_binary_size(5 * 1024 * 1024).is_ok());
        assert!(validate_binary_size(MAX_YT_DLP_BYTES + 1).is_err());
    }

    #[test]
    fn parses_latest_release_tag_from_redirect_location() {
        assert_eq!(
            parse_release_tag_from_location(
                "https://github.com/yt-dlp/yt-dlp/releases/tag/2026.12.20"
            ),
            Some("2026.12.20".to_string())
        );
        assert_eq!(
            parse_release_tag_from_location(
                "https://github.com/yt-dlp/yt-dlp/releases/tag/2026.12.20/"
            ),
            Some("2026.12.20".to_string())
        );
        assert_eq!(
            parse_release_tag_from_location("https://github.com/yt-dlp/yt-dlp/releases"),
            None
        );
    }

    #[test]
    fn compares_yt_dlp_versions_numerically() {
        assert!(is_up_to_date("2026.12.20", "2026.12.20"));
        assert!(is_up_to_date("2026.12.21", "2026.12.20"));
        assert!(!is_up_to_date("2026.12.06", "2026.12.20"));
        assert!(!is_up_to_date("2026.12.6", "2026.12.20"));
    }
}
