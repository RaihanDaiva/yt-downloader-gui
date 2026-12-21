use std::env;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES_PAGE_URL: &str = "https://github.com/RaihanDaiva/yt-downloader-gui/releases";
const LATEST_RELEASE_URL: &str = "https://github.com/RaihanDaiva/yt-downloader-gui/releases/latest";

const MIN_APP_BINARY_BYTES: u64 = 1024 * 1024;
const MAX_APP_BINARY_BYTES: u64 = 120 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateTarget {
    SelfReplace(PathBuf),
    ManualReleasePage,
}

pub fn parse_app_tag(location: &str) -> Option<String> {
    let (_, tag) = location.rsplit_once("/tag/")?;
    let trimmed = tag.trim().trim_end_matches('/');
    let normalized = trimmed.strip_prefix('v').unwrap_or(trimmed);
    if normalized.is_empty() {
        None
    } else {
        Some(normalized.to_string())
    }
}

fn parse_semver_parts(version: &str) -> Vec<u32> {
    let base = version
        .trim()
        .strip_prefix('v')
        .unwrap_or(version.trim())
        .split('-')
        .next()
        .unwrap_or_default();
    base.split('.')
        .filter_map(|p| p.parse::<u32>().ok())
        .collect()
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    let cur = parse_semver_parts(current);
    let lat = parse_semver_parts(latest);
    if cur.is_empty() || lat.is_empty() {
        return false;
    }
    let max_len = cur.len().max(lat.len());
    for i in 0..max_len {
        let c = *cur.get(i).unwrap_or(&0);
        let l = *lat.get(i).unwrap_or(&0);
        if l > c {
            return true;
        }
        if l < c {
            return false;
        }
    }
    false
}

pub fn app_asset_url(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("linux", "x86_64") => Some(
            "https://github.com/RaihanDaiva/yt-downloader-gui/releases/latest/download/yt-downloader-x86_64.AppImage",
        ),
        ("windows", "x86_64") => Some(
            "https://github.com/RaihanDaiva/yt-downloader-gui/releases/latest/download/yt-downloader-x86_64.exe",
        ),
        _ => None,
    }
}

pub fn detect_update_target() -> UpdateTarget {
    #[cfg(target_os = "linux")]
    {
        if let Some(appimage) = env::var_os("APPIMAGE").filter(|v| !v.is_empty()) {
            let path = PathBuf::from(appimage);
            if path.is_file() {
                return UpdateTarget::SelfReplace(path);
            }
        }
        UpdateTarget::ManualReleasePage
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(exe) = env::current_exe() {
            return UpdateTarget::SelfReplace(exe);
        }
        UpdateTarget::ManualReleasePage
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        UpdateTarget::ManualReleasePage
    }
}

pub fn cleanup_old_windows_binary() {
    #[cfg(target_os = "windows")]
    if let Ok(exe) = env::current_exe() {
        let mut old = exe.into_os_string();
        old.push(".old");
        let old_path = PathBuf::from(old);
        if old_path.is_file() {
            let _ = std::fs::remove_file(old_path);
        }
    }
}

pub async fn fetch_latest_app_version() -> Option<String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("yt-downloader-gui")
        .build()
        .ok()?;
    let resp = client.get(LATEST_RELEASE_URL).send().await.ok()?;
    let location = resp
        .headers()
        .get(reqwest::header::LOCATION)?
        .to_str()
        .ok()?;
    parse_app_tag(location)
}

fn replace_binary_from_staged(staged_path: &Path, target_path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(staged_path, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("Failed to mark updated AppImage executable: {e}"))?;
        std::fs::rename(staged_path, target_path).map_err(|e| {
            format!(
                "Could not overwrite {} ({e}). If stored in a read-only folder, download manually from GitHub Releases.",
                target_path.display()
            )
        })?;
        Ok(())
    }

    #[cfg(windows)]
    {
        let mut old_os = target_path.as_os_str().to_os_string();
        old_os.push(".old");
        let old_path = PathBuf::from(old_os);
        let _ = std::fs::remove_file(&old_path);

        std::fs::rename(target_path, &old_path).map_err(|e| {
            format!(
                "Could not replace {} ({e}). If installed in Program Files, download manually from GitHub Releases.",
                target_path.display()
            )
        })?;

        if let Err(e) = std::fs::rename(staged_path, target_path) {
            // Roll back original executable if final swap fails
            let _ = std::fs::rename(&old_path, target_path);
            return Err(format!("Failed to finalize Windows executable update: {e}"));
        }
        Ok(())
    }

    #[cfg(not(any(unix, windows)))]
    {
        let _ = (staged_path, target_path);
        Err("In-app self-update is not supported on this OS.".to_string())
    }
}

pub async fn install_app_update(target_path: PathBuf, version: String) -> Result<String, String> {
    let url = app_asset_url(env::consts::OS, env::consts::ARCH)
        .ok_or_else(|| "No prebuilt self-update asset for this platform.".to_string())?;

    let parent = target_path
        .parent()
        .ok_or_else(|| "Could not determine application directory.".to_string())?;

    let mut staged_os = target_path.as_os_str().to_os_string();
    staged_os.push(".new");
    let staged_path = PathBuf::from(staged_os);

    if !parent.exists() {
        return Err(format!(
            "Target directory does not exist: {}",
            parent.display()
        ));
    }

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(300))
        .user_agent("yt-downloader-gui")
        .build()
        .map_err(|e| format!("Failed to initialize HTTP client: {e}"))?;

    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Failed to download update from GitHub: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "GitHub returned HTTP {} while downloading app update.",
            resp.status()
        ));
    }

    if let Some(len) = resp.content_length()
        && len > MAX_APP_BINARY_BYTES
    {
        return Err("Remote app update exceeds safety size limit.".to_string());
    }

    let mut file = std::fs::File::create(&staged_path).map_err(|e| {
        format!(
            "Cannot write to {} ({e}). Download manually from GitHub Releases.",
            parent.display()
        )
    })?;
    let mut total_written: u64 = 0;

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Failed while downloading update: {e}"))?
    {
        total_written = total_written.saturating_add(chunk.len() as u64);
        if total_written > MAX_APP_BINARY_BYTES {
            drop(file);
            let _ = std::fs::remove_file(&staged_path);
            return Err("Downloaded app update exceeded safety size limit.".to_string());
        }
        if let Err(e) = file.write_all(&chunk) {
            drop(file);
            let _ = std::fs::remove_file(&staged_path);
            return Err(format!("Failed writing update file: {e}"));
        }
    }
    drop(file);

    if total_written < MIN_APP_BINARY_BYTES {
        let _ = std::fs::remove_file(&staged_path);
        return Err("Downloaded update file is unexpectedly small or corrupted.".to_string());
    }

    let staged_clone = staged_path.clone();
    let target_clone = target_path.clone();
    let swap_res = tokio::task::spawn_blocking(move || {
        replace_binary_from_staged(&staged_clone, &target_clone)
    })
    .await
    .map_err(|e| format!("Failed to replace binary: {e}"))?;

    if let Err(err) = swap_res {
        let _ = std::fs::remove_file(&staged_path);
        return Err(err);
    }

    Ok(version)
}

pub fn restart_app(target_path: &Path) -> Result<(), String> {
    Command::new(target_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Failed to restart app: {e}"))?;
    std::process::exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_app_release_tag_with_or_without_v_prefix() {
        assert_eq!(
            parse_app_tag("https://github.com/RaihanDaiva/yt-downloader-gui/releases/tag/v0.2.1"),
            Some("0.2.1".to_string())
        );
        assert_eq!(
            parse_app_tag("https://github.com/RaihanDaiva/yt-downloader-gui/releases/tag/0.3.0/"),
            Some("0.3.0".to_string())
        );
        assert_eq!(
            parse_app_tag("https://github.com/RaihanDaiva/yt-downloader-gui/releases"),
            None
        );
    }

    #[test]
    fn compares_semver_versions_correctly() {
        assert!(is_newer_version("0.2.0", "0.2.1"));
        assert!(is_newer_version("0.2.9", "0.2.10"));
        assert!(is_newer_version("0.2.0", "1.0.0"));
        assert!(!is_newer_version("0.2.0", "0.2.0"));
        assert!(!is_newer_version("0.3.0", "0.2.9"));
        assert!(!is_newer_version("0.2.0", "invalid"));
    }

    #[test]
    fn selects_correct_app_release_asset() {
        assert!(
            app_asset_url("linux", "x86_64")
                .unwrap()
                .ends_with("/yt-downloader-x86_64.AppImage")
        );
        assert!(
            app_asset_url("windows", "x86_64")
                .unwrap()
                .ends_with("/yt-downloader-x86_64.exe")
        );
        assert!(app_asset_url("macos", "aarch64").is_none());
    }

    #[cfg(unix)]
    #[test]
    fn replaces_target_binary_atomically_on_unix() {
        let dir = std::env::temp_dir().join(format!("yt_dl_updater_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let target = dir.join("yt-downloader.AppImage");
        let staged = dir.join("yt-downloader.AppImage.new");
        std::fs::write(&target, b"old-binary").unwrap();
        std::fs::write(&staged, b"new-binary").unwrap();

        replace_binary_from_staged(&staged, &target).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"new-binary");
        assert!(!staged.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
