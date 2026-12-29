#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod deps;
mod download;
mod icons;
mod metadata;
mod notify;
mod storage;
mod theme;
mod updater;
mod url;

use crate::deps::{
    Dependencies, detect_dependencies, fetch_latest_yt_dlp_version, get_yt_dlp_version,
    install_ffmpeg, is_up_to_date, managed_bin_dir, update_yt_dlp,
};
use crate::download::{
    DownloadEvent, DownloadProgress, classify_stderr_error, download_stream, format_bytes,
    format_eta, format_speed,
};
use crate::metadata::{
    AudioFormat, DownloadMode, DownloadOptions, MAX_PLAYLIST_ITEMS, PlaylistMetadata, Resolution,
    VideoContainer, VideoMetadata, build_download_args, fetch_metadata, fetch_playlist,
    fetch_thumbnail, format_duration, is_pure_playlist_url, playlist_thumbnails_stream,
};
use crate::notify::send_desktop_notification;
use crate::storage::{
    AppSettings, AppTheme, HistoryEntry, format_relative_timestamp, history_thumbnail_path,
    load_history, load_settings, now_unix_secs, open_path, open_url, remove_history_thumbnail,
    save_history, save_history_thumbnail, save_settings, validate_rate_limit,
};
use crate::theme::Palette;
use crate::updater::{
    CURRENT_VERSION, RELEASES_PAGE_URL, UpdateTarget, cleanup_old_windows_binary,
    detect_update_target, fetch_latest_app_version, install_app_update, is_newer_version,
    restart_app,
};
use crate::url::validate_url;
use iced::clipboard;
use iced::font::{Font, Weight};
use iced::task::Handle;
use iced::widget::{
    Space, button, column, container, image, progress_bar, responsive, row, scrollable, stack,
    text, text_input,
};
use iced::{
    Alignment, Color, ContentFit, Element, Length, Padding, Size, Subscription, Task, Theme, time,
    window,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

const APP_ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

const BOLD_FONT: Font = Font {
    weight: Weight::Semibold,
    ..Font::DEFAULT
};

const MONO_FONT: Font = Font::MONOSPACE;

const MONO_BOLD_FONT: Font = Font {
    weight: Weight::Bold,
    ..Font::MONOSPACE
};

fn load_window_icon() -> Option<window::Icon> {
    window::icon::from_file_data(APP_ICON_PNG, None).ok()
}

fn window_settings() -> window::Settings {
    window::Settings {
        size: Size::new(1060.0, 720.0),
        icon: load_window_icon(),
        #[cfg(target_os = "linux")]
        platform_specific: window::settings::PlatformSpecific {
            application_id: "yt-downloader".to_string(),
            ..Default::default()
        },
        ..Default::default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct LayoutMetrics {
    content_max_width: f32,
    settings_max_width: f32,
    split_download_hero: bool,
    compact_header: bool,
    compact_settings: bool,
    thumb_width: f32,
    thumb_height: f32,
    page_padding: u16,
}

impl LayoutMetrics {
    fn from_window_width(total_width: f32) -> Self {
        let total = total_width.max(480.0);
        let page_padding: u16 = if total < 760.0 { 16 } else { 24 };
        let content_max_width = total.min(1040.0);
        let settings_max_width = content_max_width.min(720.0);
        let inner_width = (content_max_width - f32::from(page_padding) * 2.0).max(300.0);
        let split_download_hero = inner_width >= 720.0;

        let thumb_available = if split_download_hero {
            // Left column gets 57% of hero width minus the 22px gap
            ((inner_width - 22.0) * 0.57).max(280.0)
        } else {
            inner_width
        };

        let thumb_width = thumb_available.clamp(260.0, 560.0).floor();
        let thumb_height = (thumb_width * 9.0 / 16.0).round();

        Self {
            content_max_width,
            settings_max_width,
            split_download_hero,
            compact_header: total < 700.0,
            compact_settings: inner_width < 540.0,
            thumb_width,
            thumb_height,
            page_padding,
        }
    }
}

fn main() -> iced::Result {
    iced::application(App::new, App::update, App::view)
        .title("AVGet")
        .theme(App::theme)
        .subscription(App::subscription)
        .window(window_settings())
        .run()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum ActiveTab {
    #[default]
    Download,
    Queue,
    History,
    Settings,
}

#[derive(Debug, Clone)]
enum QueueStatus {
    Queued,
    Starting,
    Downloading(DownloadProgress),
    Paused {
        progress: Option<DownloadProgress>,
    },
    Merging,
    Completed {
        file_path: Option<PathBuf>,
        file_size_bytes: Option<u64>,
    },
    Cancelled,
    Failed(String),
}

impl QueueStatus {
    fn is_active(&self) -> bool {
        matches!(self, Self::Starting | Self::Downloading(_) | Self::Merging)
    }

    fn is_paused(&self) -> bool {
        matches!(self, Self::Paused { .. })
    }

    fn is_pending_or_active(&self) -> bool {
        matches!(self, Self::Queued | Self::Paused { .. }) || self.is_active()
    }

    fn is_finished(&self) -> bool {
        matches!(
            self,
            Self::Completed { .. } | Self::Cancelled | Self::Failed(_)
        )
    }
}

struct QueueItem {
    id: u64,
    title: String,
    channel: String,
    url: String,
    format_label: String,
    estimated_bytes: Option<u64>,
    thumbnail: Option<image::Handle>,
    thumbnail_bytes: Option<Arc<[u8]>>,
    is_audio: bool,
    options: DownloadOptions,
    status: QueueStatus,
    handle: Option<Handle>,
}

struct App {
    active_tab: ActiveTab,
    settings: AppSettings,
    rate_limit_error: Option<String>,
    history: Vec<HistoryEntry>,
    history_filter: String,
    history_thumbnails: HashMap<u64, image::Handle>,
    queue: Vec<QueueItem>,
    next_item_id: u64,

    deps: Dependencies,
    deps_checked: bool,
    yt_dlp_version: Option<String>,
    latest_yt_dlp_version: Option<String>,
    is_updating_yt_dlp: bool,
    update_status: Option<Result<String, String>>,
    is_installing_ffmpeg: bool,
    ffmpeg_status: Option<Result<String, String>>,

    app_update_target: UpdateTarget,
    latest_app_version: Option<String>,
    is_checking_app_update: bool,
    is_updating_app: bool,
    app_updated_version: Option<String>,
    app_update_error: Option<String>,
    update_toast_dismissed: bool,

    url_input: String,
    is_fetching: bool,
    is_fetching_playlist: bool,
    spinner_tick: u32,
    fetch_job_id: u64,
    fetch_handle: Option<Handle>,
    metadata: Option<VideoMetadata>,
    playlist: Option<PlaylistMetadata>,
    playlist_thumbnails: HashMap<usize, (image::Handle, Arc<[u8]>)>,
    playlist_thumbs_handle: Option<Handle>,
    thumbnail: Option<image::Handle>,
    thumbnail_bytes: Option<Arc<[u8]>>,

    batch_completed_count: usize,
    batch_failed_count: usize,
    last_completed_title: Option<String>,

    mode: DownloadMode,
    video_container: VideoContainer,
    audio_format: AudioFormat,
    resolution: Resolution,
    output_dir: PathBuf,

    error_message: Option<String>,
    action_notice: Option<String>,
    persist_to_disk: bool,
}

#[derive(Debug, Clone)]
enum Message {
    TabSelected(ActiveTab),
    DepsDetected(Dependencies),
    YtDlpVersionLoaded(Option<String>),
    LatestYtDlpVersionLoaded(Option<String>),
    UpdateYtDlpPressed,
    YtDlpUpdated(Result<(PathBuf, String), String>),
    InstallFfmpegPressed,
    FfmpegInstalled(Result<PathBuf, String>),
    CheckAppUpdatePressed,
    LatestAppVersionLoaded(Option<String>),
    UpdateAppPressed,
    AppUpdated(Result<String, String>),
    RestartAppPressed,
    DismissUpdateToast,
    OpenUrlPressed(String),

    UrlChanged(String),
    PasteClipboardPressed,
    ClipboardLoaded(Option<String>),
    FetchPressed,
    LoadPlaylistPressed,
    CancelFetchPressed,
    SpinnerTick,
    MetadataFetched(u64, Result<VideoMetadata, String>),
    PlaylistFetched(u64, Result<PlaylistMetadata, String>),
    PlaylistThumbnailLoaded(u64, usize, Vec<u8>),
    ThumbnailLoaded(u64, Option<Vec<u8>>),
    TogglePlaylistItem(usize),
    SelectAllPlaylist(bool),
    DownloadPlaylistPressed,

    ModeSelected(DownloadMode),
    VideoContainerSelected(VideoContainer),
    AudioFormatSelected(AudioFormat),
    ResolutionSelected(Resolution),
    PickOutputFolderPressed,
    OutputFolderPicked(Option<PathBuf>),
    DownloadNowPressed,

    QueueDownloadEvent(u64, DownloadEvent),
    PauseQueueItem(u64),
    ResumeQueueItem(u64),
    PauseAllQueue,
    ResumeAllQueue,
    CancelQueueItem(u64),
    RetryQueueItem(u64),
    RemoveQueueItem(u64),
    ClearFinishedQueue,

    HistoryFilterChanged(String),
    OpenPathPressed(PathBuf),
    DeleteHistoryItem(u64),
    ClearHistory,

    ThemeSelected(AppTheme),
    DesktopNotificationsToggled(bool),
    PickDefaultFolderPressed,
    DefaultFolderPicked(Option<PathBuf>),
    MaxConcurrentSelected(usize),
    RateLimitChanged(String),
}

fn load_cached_history_thumbnails(entries: &[HistoryEntry]) -> HashMap<u64, image::Handle> {
    let mut map = HashMap::new();
    for entry in entries {
        if let Some(path) = &entry.thumbnail_path
            && let Ok(bytes) = std::fs::read(path)
            && !bytes.is_empty()
        {
            map.insert(entry.id, image::Handle::from_bytes(bytes));
        }
    }
    map
}

impl App {
    fn new() -> (Self, Task<Message>) {
        cleanup_old_windows_binary();
        let settings = load_settings();
        let history = load_history();
        let history_thumbnails = load_cached_history_thumbnails(&history);
        let next_item_id = history.iter().map(|h| h.id).max().unwrap_or(0) + 1;
        let output_dir = settings.default_output_dir.clone();

        let app = Self {
            active_tab: ActiveTab::Download,
            settings,
            rate_limit_error: None,
            history,
            history_filter: String::new(),
            history_thumbnails,
            queue: Vec::new(),
            next_item_id,
            deps: Dependencies::default(),
            deps_checked: false,
            yt_dlp_version: None,
            latest_yt_dlp_version: None,
            is_updating_yt_dlp: false,
            update_status: None,
            is_installing_ffmpeg: false,
            ffmpeg_status: None,
            app_update_target: detect_update_target(),
            latest_app_version: None,
            is_checking_app_update: true,
            is_updating_app: false,
            app_updated_version: None,
            app_update_error: None,
            update_toast_dismissed: false,
            url_input: String::new(),
            is_fetching: false,
            is_fetching_playlist: false,
            spinner_tick: 0,
            fetch_job_id: 0,
            fetch_handle: None,
            metadata: None,
            playlist: None,
            playlist_thumbnails: HashMap::new(),
            playlist_thumbs_handle: None,
            thumbnail: None,
            thumbnail_bytes: None,
            batch_completed_count: 0,
            batch_failed_count: 0,
            last_completed_title: None,
            mode: DownloadMode::VideoAudio,
            video_container: VideoContainer::Mp4,
            audio_format: AudioFormat::Mp3,
            resolution: Resolution::P1080,
            output_dir,
            error_message: None,
            action_notice: None,
            persist_to_disk: true,
        };

        let task = Task::batch([
            Task::perform(
                async {
                    tokio::task::spawn_blocking(detect_dependencies)
                        .await
                        .unwrap_or_else(|_| detect_dependencies())
                },
                Message::DepsDetected,
            ),
            Task::perform(fetch_latest_app_version(), Message::LatestAppVersionLoaded),
        ]);

        (app, task)
    }

    #[cfg(test)]
    fn test_ready() -> Self {
        let settings = AppSettings {
            theme: AppTheme::Dark,
            default_output_dir: PathBuf::from("/tmp"),
            output_dir_customized: false,
            max_concurrent_downloads: 2,
            rate_limit: String::new(),
            desktop_notifications: true,
        };
        Self {
            active_tab: ActiveTab::Download,
            output_dir: settings.default_output_dir.clone(),
            settings,
            rate_limit_error: None,
            history: Vec::new(),
            history_filter: String::new(),
            history_thumbnails: HashMap::new(),
            queue: Vec::new(),
            next_item_id: 1,
            deps: Dependencies {
                yt_dlp: Some(PathBuf::from("/usr/bin/yt-dlp")),
                ffmpeg: Some(PathBuf::from("/usr/bin/ffmpeg")),
            },
            deps_checked: true,
            yt_dlp_version: Some("2026.12.06".to_string()),
            latest_yt_dlp_version: None,
            is_updating_yt_dlp: false,
            update_status: None,
            is_installing_ffmpeg: false,
            ffmpeg_status: None,
            app_update_target: UpdateTarget::ManualReleasePage,
            latest_app_version: None,
            is_checking_app_update: false,
            is_updating_app: false,
            app_updated_version: None,
            app_update_error: None,
            update_toast_dismissed: false,
            url_input: String::new(),
            is_fetching: false,
            is_fetching_playlist: false,
            spinner_tick: 0,
            fetch_job_id: 0,
            fetch_handle: None,
            metadata: None,
            playlist: None,
            playlist_thumbnails: HashMap::new(),
            playlist_thumbs_handle: None,
            thumbnail: None,
            thumbnail_bytes: None,
            batch_completed_count: 0,
            batch_failed_count: 0,
            last_completed_title: None,
            mode: DownloadMode::VideoAudio,
            video_container: VideoContainer::Mp4,
            audio_format: AudioFormat::Mp3,
            resolution: Resolution::P1080,
            error_message: None,
            action_notice: None,
            persist_to_disk: false,
        }
    }

    fn theme(&self) -> Theme {
        theme::iced_theme(self.settings.theme)
    }

    fn subscription(&self) -> Subscription<Message> {
        if self.is_fetching {
            time::every(Duration::from_millis(50)).map(|_| Message::SpinnerTick)
        } else {
            Subscription::none()
        }
    }

    fn active_download_count(&self) -> usize {
        self.queue.iter().filter(|q| q.status.is_active()).count()
    }

    fn pending_or_active_count(&self) -> usize {
        self.queue
            .iter()
            .filter(|q| q.status.is_pending_or_active())
            .count()
    }

    fn completed_queue_count(&self) -> usize {
        self.queue
            .iter()
            .filter(|q| matches!(q.status, QueueStatus::Completed { .. }))
            .count()
    }

    fn total_active_speed_bps(&self) -> Option<f64> {
        let mut sum = 0.0;
        let mut any = false;
        for item in &self.queue {
            if let QueueStatus::Downloading(prog) = &item.status
                && let Some(bps) = prog.speed_bps
                && bps > 0.0
            {
                sum += bps;
                any = true;
            }
        }
        any.then_some(sum)
    }

    fn is_yt_dlp_up_to_date(&self) -> bool {
        self.deps.yt_dlp.is_some()
            && match (&self.yt_dlp_version, &self.latest_yt_dlp_version) {
                (Some(installed), Some(latest)) => is_up_to_date(installed, latest),
                _ => false,
            }
    }

    fn has_app_update(&self) -> bool {
        self.app_updated_version.is_none()
            && self
                .latest_app_version
                .as_deref()
                .is_some_and(|latest| is_newer_version(CURRENT_VERSION, latest))
    }

    fn persist_settings(&self) {
        if !self.persist_to_disk {
            return;
        }
        let snapshot = self.settings.clone();
        tokio::task::spawn_blocking(move || save_settings(&snapshot));
    }

    fn persist_history(&self) {
        if !self.persist_to_disk {
            return;
        }
        let snapshot = self.history.clone();
        tokio::task::spawn_blocking(move || save_history(&snapshot));
    }

    fn start_pending_downloads(&mut self) -> Task<Message> {
        let Some(yt_dlp) = self.deps.yt_dlp.clone() else {
            return Task::none();
        };
        let ffmpeg = self.deps.ffmpeg.clone();
        let max_parallel = self.settings.max_concurrent_downloads.clamp(1, 5);
        let mut active = self.active_download_count();
        let mut tasks = Vec::new();

        for item in self.queue.iter_mut().rev() {
            if active >= max_parallel {
                break;
            }
            if !matches!(item.status, QueueStatus::Queued) {
                continue;
            }

            if self.persist_to_disk {
                let _ = std::fs::create_dir_all(&item.options.output_dir);
            }
            let args = build_download_args(&item.url, &item.options, ffmpeg.as_deref());
            let item_id = item.id;
            item.status = QueueStatus::Starting;

            let (task, handle) = Task::run(download_stream(yt_dlp.clone(), args), move |event| {
                Message::QueueDownloadEvent(item_id, event)
            })
            .abortable();
            item.handle = Some(handle.abort_on_drop());
            tasks.push(task);
            active += 1;
        }

        Task::batch(tasks)
    }

    fn filtered_history(&self) -> Vec<&HistoryEntry> {
        let q = self.history_filter.trim().to_ascii_lowercase();
        if q.is_empty() {
            return self.history.iter().collect();
        }
        self.history
            .iter()
            .filter(|entry| {
                entry.title.to_ascii_lowercase().contains(&q)
                    || entry.channel.to_ascii_lowercase().contains(&q)
                    || entry.format_label.to_ascii_lowercase().contains(&q)
            })
            .collect()
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::TabSelected(tab) => {
                self.active_tab = tab;
                self.action_notice = None;
                Task::none()
            }
            Message::DepsDetected(deps) => {
                let yt_dlp = deps.yt_dlp.clone();
                self.deps = deps;
                self.deps_checked = true;
                let latest_task = Task::perform(
                    fetch_latest_yt_dlp_version(),
                    Message::LatestYtDlpVersionLoaded,
                );
                match yt_dlp {
                    Some(path) => Task::batch([
                        Task::perform(get_yt_dlp_version(path), Message::YtDlpVersionLoaded),
                        latest_task,
                    ]),
                    None => latest_task,
                }
            }
            Message::YtDlpVersionLoaded(ver) => {
                self.yt_dlp_version = ver;
                Task::none()
            }
            Message::LatestYtDlpVersionLoaded(ver) => {
                if ver.is_some() {
                    self.latest_yt_dlp_version = ver;
                }
                Task::none()
            }
            Message::UpdateYtDlpPressed => {
                if self.is_updating_yt_dlp || self.active_download_count() > 0 || self.is_fetching {
                    return Task::none();
                }
                self.is_updating_yt_dlp = true;
                self.update_status = None;
                Task::perform(update_yt_dlp(), Message::YtDlpUpdated)
            }
            Message::YtDlpUpdated(result) => {
                let was_missing = self.deps.yt_dlp.is_none();
                self.is_updating_yt_dlp = false;
                match result {
                    Ok((path, version)) => {
                        self.deps.yt_dlp = Some(path);
                        self.yt_dlp_version = Some(version.clone());
                        self.latest_yt_dlp_version = Some(version.clone());
                        self.error_message = None;
                        let msg = if was_missing {
                            format!("yt-dlp {version} installed successfully.")
                        } else {
                            format!("yt-dlp updated to {version} (cache cleared).")
                        };
                        self.update_status = Some(Ok(msg));
                    }
                    Err(err) => {
                        self.update_status = Some(Err(err));
                    }
                }
                Task::none()
            }
            Message::InstallFfmpegPressed => {
                if self.is_installing_ffmpeg || self.active_download_count() > 0 {
                    return Task::none();
                }
                self.is_installing_ffmpeg = true;
                self.ffmpeg_status = None;
                Task::perform(install_ffmpeg(), Message::FfmpegInstalled)
            }
            Message::FfmpegInstalled(result) => {
                self.is_installing_ffmpeg = false;
                match result {
                    Ok(path) => {
                        self.deps.ffmpeg = Some(path);
                        self.ffmpeg_status = Some(Ok(
                            "ffmpeg installed successfully (HD merging & audio conversion ready)."
                                .to_string(),
                        ));
                    }
                    Err(err) => {
                        self.ffmpeg_status = Some(Err(err));
                    }
                }
                Task::none()
            }
            Message::CheckAppUpdatePressed => {
                if self.is_checking_app_update || self.is_updating_app {
                    return Task::none();
                }
                self.is_checking_app_update = true;
                self.app_update_error = None;
                self.update_toast_dismissed = false;
                Task::perform(fetch_latest_app_version(), Message::LatestAppVersionLoaded)
            }
            Message::LatestAppVersionLoaded(ver) => {
                self.is_checking_app_update = false;
                if ver.is_some() {
                    self.latest_app_version = ver;
                }
                Task::none()
            }
            Message::UpdateAppPressed => {
                if self.is_updating_app || self.active_download_count() > 0 {
                    return Task::none();
                }
                self.update_toast_dismissed = false;
                let version = self
                    .latest_app_version
                    .clone()
                    .unwrap_or_else(|| "latest".to_string());
                match self.app_update_target.clone() {
                    UpdateTarget::SelfReplace(target) => {
                        self.is_updating_app = true;
                        self.app_update_error = None;
                        Task::perform(install_app_update(target, version), Message::AppUpdated)
                    }
                    UpdateTarget::ManualReleasePage => {
                        if let Err(err) = open_url(RELEASES_PAGE_URL) {
                            self.action_notice = Some(err);
                        }
                        Task::none()
                    }
                }
            }
            Message::AppUpdated(result) => {
                self.is_updating_app = false;
                match result {
                    Ok(ver) => {
                        self.app_updated_version = Some(ver);
                        self.app_update_error = None;
                        self.update_toast_dismissed = false;
                    }
                    Err(err) => {
                        self.app_update_error = Some(err);
                    }
                }
                Task::none()
            }
            Message::RestartAppPressed => {
                if let UpdateTarget::SelfReplace(target) = &self.app_update_target
                    && let Err(err) = restart_app(target)
                {
                    self.app_update_error = Some(err);
                }
                Task::none()
            }
            Message::DismissUpdateToast => {
                self.update_toast_dismissed = true;
                Task::none()
            }
            Message::OpenUrlPressed(url) => {
                if let Err(err) = open_url(&url) {
                    self.action_notice = Some(err);
                }
                Task::none()
            }
            Message::UrlChanged(value) => {
                if value != self.url_input {
                    self.metadata = None;
                    self.playlist = None;
                    self.playlist_thumbnails.clear();
                    self.playlist_thumbs_handle = None;
                    self.thumbnail = None;
                    self.thumbnail_bytes = None;
                }
                self.url_input = value;
                self.error_message = None;
                Task::none()
            }
            Message::PasteClipboardPressed => clipboard::read().map(Message::ClipboardLoaded),
            Message::ClipboardLoaded(content) => {
                if let Some(text) = content {
                    let trimmed = text.trim().to_string();
                    if !trimmed.is_empty() {
                        if trimmed != self.url_input {
                            self.metadata = None;
                            self.playlist = None;
                            self.playlist_thumbnails.clear();
                            self.playlist_thumbs_handle = None;
                            self.thumbnail = None;
                            self.thumbnail_bytes = None;
                        }
                        self.url_input = trimmed;
                        self.error_message = None;
                    }
                }
                Task::none()
            }
            Message::FetchPressed => {
                if self.is_updating_yt_dlp {
                    return Task::none();
                }

                let Some(yt_dlp) = self.deps.yt_dlp.clone() else {
                    self.error_message =
                        Some("yt-dlp binary not found. Click 'Install yt-dlp' first.".to_string());
                    return Task::none();
                };

                let validated = match validate_url(&self.url_input) {
                    Ok(u) => u,
                    Err(err) => {
                        self.error_message = Some(err);
                        return Task::none();
                    }
                };

                self.active_tab = ActiveTab::Download;
                self.url_input = validated.clone();
                self.error_message = None;
                self.is_fetching = true;
                self.metadata = None;
                self.playlist = None;
                self.playlist_thumbnails.clear();
                self.playlist_thumbs_handle = None;
                self.thumbnail = None;
                self.thumbnail_bytes = None;

                self.fetch_job_id += 1;
                let job_id = self.fetch_job_id;

                if is_pure_playlist_url(&validated) {
                    self.is_fetching_playlist = true;
                    let (task, handle) =
                        Task::perform(fetch_playlist(yt_dlp, validated), move |res| {
                            Message::PlaylistFetched(job_id, res)
                        })
                        .abortable();
                    self.fetch_handle = Some(handle.abort_on_drop());
                    task
                } else {
                    self.is_fetching_playlist = false;
                    let (task, handle) =
                        Task::perform(fetch_metadata(yt_dlp, validated), move |res| {
                            Message::MetadataFetched(job_id, res)
                        })
                        .abortable();
                    self.fetch_handle = Some(handle.abort_on_drop());
                    task
                }
            }
            Message::LoadPlaylistPressed => {
                if self.is_updating_yt_dlp {
                    return Task::none();
                }

                let Some(yt_dlp) = self.deps.yt_dlp.clone() else {
                    self.error_message =
                        Some("yt-dlp binary not found. Click 'Install yt-dlp' first.".to_string());
                    return Task::none();
                };

                let validated = match validate_url(&self.url_input) {
                    Ok(u) => u,
                    Err(err) => {
                        self.error_message = Some(err);
                        return Task::none();
                    }
                };

                self.active_tab = ActiveTab::Download;
                self.error_message = None;
                self.is_fetching = true;
                self.is_fetching_playlist = true;
                self.metadata = None;
                self.playlist = None;
                self.playlist_thumbnails.clear();
                self.playlist_thumbs_handle = None;
                self.thumbnail = None;
                self.thumbnail_bytes = None;

                self.fetch_job_id += 1;
                let job_id = self.fetch_job_id;

                let (task, handle) = Task::perform(fetch_playlist(yt_dlp, validated), move |res| {
                    Message::PlaylistFetched(job_id, res)
                })
                .abortable();
                self.fetch_handle = Some(handle.abort_on_drop());
                task
            }
            Message::CancelFetchPressed => {
                self.fetch_job_id += 1;
                self.fetch_handle = None;
                self.playlist_thumbs_handle = None;
                self.is_fetching = false;
                self.is_fetching_playlist = false;
                Task::none()
            }
            Message::SpinnerTick => {
                self.spinner_tick = self.spinner_tick.wrapping_add(1);
                Task::none()
            }
            Message::MetadataFetched(job_id, result) => {
                if job_id != self.fetch_job_id {
                    return Task::none();
                }

                self.is_fetching = false;
                self.is_fetching_playlist = false;
                self.fetch_handle = None;

                match result {
                    Ok(meta) => {
                        if let Some(&best) = meta.available_resolutions.first() {
                            self.resolution = best;
                        }
                        let thumb_url = meta.thumbnail_url.clone();
                        self.metadata = Some(meta);

                        if let Some(url) = thumb_url {
                            return Task::perform(fetch_thumbnail(url), move |bytes| {
                                Message::ThumbnailLoaded(job_id, bytes)
                            });
                        }
                    }
                    Err(raw_err) => {
                        self.error_message = Some(classify_stderr_error(&raw_err));
                    }
                }
                Task::none()
            }
            Message::PlaylistFetched(job_id, result) => {
                if job_id != self.fetch_job_id {
                    return Task::none();
                }

                self.is_fetching = false;
                self.is_fetching_playlist = false;
                self.fetch_handle = None;

                match result {
                    Ok(pl) => {
                        let thumb_jobs: Vec<(usize, String)> = pl
                            .entries
                            .iter()
                            .enumerate()
                            .filter_map(|(i, e)| e.thumbnail_url.clone().map(|u| (i, u)))
                            .collect();
                        self.playlist = Some(pl);
                        self.playlist_thumbnails.clear();

                        if !thumb_jobs.is_empty() {
                            let (task, handle) =
                                Task::run(playlist_thumbnails_stream(thumb_jobs), move |(i, b)| {
                                    Message::PlaylistThumbnailLoaded(job_id, i, b)
                                })
                                .abortable();
                            self.playlist_thumbs_handle = Some(handle.abort_on_drop());
                            return task;
                        }
                    }
                    Err(raw_err) => {
                        self.error_message = Some(classify_stderr_error(&raw_err));
                    }
                }
                Task::none()
            }
            Message::PlaylistThumbnailLoaded(job_id, idx, bytes) => {
                if job_id == self.fetch_job_id {
                    let arc: Arc<[u8]> = Arc::from(bytes.as_slice());
                    let handle = image::Handle::from_bytes(bytes);
                    self.playlist_thumbnails.insert(idx, (handle, arc));
                }
                Task::none()
            }
            Message::TogglePlaylistItem(idx) => {
                if let Some(pl) = &mut self.playlist
                    && let Some(entry) = pl.entries.get_mut(idx)
                {
                    entry.selected = !entry.selected;
                }
                Task::none()
            }
            Message::SelectAllPlaylist(selected) => {
                if let Some(pl) = &mut self.playlist {
                    for entry in &mut pl.entries {
                        entry.selected = selected;
                    }
                }
                Task::none()
            }
            Message::DownloadPlaylistPressed => {
                if self.is_updating_yt_dlp {
                    return Task::none();
                }
                if self.deps.yt_dlp.is_none() {
                    self.error_message =
                        Some("yt-dlp binary not found. Click 'Install yt-dlp' first.".to_string());
                    return Task::none();
                }
                if matches!(self.mode, DownloadMode::AudioOnly) && self.deps.ffmpeg.is_none() {
                    self.error_message = Some(
                        "Audio conversion requires ffmpeg. Click 'Install ffmpeg' first."
                            .to_string(),
                    );
                    return Task::none();
                }

                let Some(pl) = self.playlist.clone() else {
                    return Task::none();
                };

                let selected_entries: Vec<_> = pl
                    .entries
                    .into_iter()
                    .enumerate()
                    .filter(|(_, e)| e.selected)
                    .collect();
                if selected_entries.is_empty() {
                    self.error_message =
                        Some("Select at least one video from the playlist.".to_string());
                    return Task::none();
                }

                let rate_limit = match validate_rate_limit(&self.settings.rate_limit) {
                    Ok(v) => v,
                    Err(err) => {
                        self.error_message = Some(err);
                        return Task::none();
                    }
                };

                let format_label = match self.mode {
                    DownloadMode::VideoAudio => {
                        format!(
                            "{} • {}",
                            self.resolution.short_label(),
                            self.video_container
                        )
                    }
                    DownloadMode::AudioOnly => format!("{}", self.audio_format),
                };
                let is_audio = matches!(self.mode, DownloadMode::AudioOnly);
                let options = DownloadOptions {
                    mode: self.mode,
                    video_container: self.video_container,
                    audio_format: self.audio_format,
                    resolution: self.resolution,
                    output_dir: self.output_dir.clone(),
                    rate_limit,
                };

                // Insert in order so rev()-iterated start_pending_downloads starts entry #1 first
                for (idx, entry) in selected_entries {
                    let Ok(validated_url) = validate_url(&entry.url) else {
                        continue;
                    };
                    let (thumb_handle, thumb_bytes) = if is_audio {
                        (None, None)
                    } else {
                        match self.playlist_thumbnails.get(&idx) {
                            Some((h, b)) => (Some(h.clone()), Some(b.clone())),
                            None => (None, None),
                        }
                    };
                    let id = self.next_item_id;
                    self.next_item_id += 1;
                    self.queue.insert(
                        0,
                        QueueItem {
                            id,
                            title: entry.title,
                            channel: entry.channel,
                            url: validated_url,
                            format_label: format_label.clone(),
                            estimated_bytes: None,
                            thumbnail: thumb_handle,
                            thumbnail_bytes: thumb_bytes,
                            is_audio,
                            options: options.clone(),
                            status: QueueStatus::Queued,
                            handle: None,
                        },
                    );
                }

                self.error_message = None;
                self.start_pending_downloads()
            }
            Message::ThumbnailLoaded(job_id, bytes) => {
                if job_id == self.fetch_job_id {
                    match bytes {
                        Some(raw) => {
                            let arc: Arc<[u8]> = Arc::from(raw.as_slice());
                            self.thumbnail = Some(image::Handle::from_bytes(raw));
                            self.thumbnail_bytes = Some(arc);
                        }
                        None => {
                            self.thumbnail = None;
                            self.thumbnail_bytes = None;
                        }
                    }
                }
                Task::none()
            }
            Message::ModeSelected(mode) => {
                self.mode = mode;
                Task::none()
            }
            Message::VideoContainerSelected(container) => {
                self.video_container = container;
                Task::none()
            }
            Message::AudioFormatSelected(fmt) => {
                self.audio_format = fmt;
                Task::none()
            }
            Message::ResolutionSelected(res) => {
                self.resolution = res;
                Task::none()
            }
            Message::PickOutputFolderPressed => {
                let start_dir = self.output_dir.clone();
                Task::perform(
                    async move {
                        let mut dialog = rfd::AsyncFileDialog::new();
                        if start_dir.is_dir() {
                            dialog = dialog.set_directory(&start_dir);
                        } else if let Some(parent) = start_dir.parent()
                            && parent.is_dir()
                        {
                            dialog = dialog.set_directory(parent);
                        }
                        dialog.pick_folder().await.map(|h| h.path().to_path_buf())
                    },
                    Message::OutputFolderPicked,
                )
            }
            Message::OutputFolderPicked(picked) => {
                if let Some(dir) = picked {
                    self.output_dir = dir;
                }
                Task::none()
            }
            Message::DownloadNowPressed => {
                if self.is_updating_yt_dlp {
                    return Task::none();
                }
                if self.deps.yt_dlp.is_none() {
                    self.error_message =
                        Some("yt-dlp binary not found. Click 'Install yt-dlp' first.".to_string());
                    return Task::none();
                }
                if matches!(self.mode, DownloadMode::AudioOnly) && self.deps.ffmpeg.is_none() {
                    self.error_message = Some(
                        "Audio conversion requires ffmpeg. Click 'Install ffmpeg' first."
                            .to_string(),
                    );
                    return Task::none();
                }

                let Some(meta) = self.metadata.clone() else {
                    return Task::none();
                };

                let validated = match validate_url(&self.url_input) {
                    Ok(u) => u,
                    Err(err) => {
                        self.error_message = Some(err);
                        return Task::none();
                    }
                };

                let rate_limit = match validate_rate_limit(&self.settings.rate_limit) {
                    Ok(v) => v,
                    Err(err) => {
                        self.error_message = Some(err);
                        return Task::none();
                    }
                };

                let format_label = match self.mode {
                    DownloadMode::VideoAudio => {
                        format!(
                            "{} • {}",
                            self.resolution.short_label(),
                            self.video_container
                        )
                    }
                    DownloadMode::AudioOnly => format!("{}", self.audio_format),
                };

                let estimated_bytes = meta.estimated_bytes(self.mode, self.resolution);
                let is_audio = matches!(self.mode, DownloadMode::AudioOnly);

                let options = DownloadOptions {
                    mode: self.mode,
                    video_container: self.video_container,
                    audio_format: self.audio_format,
                    resolution: self.resolution,
                    output_dir: self.output_dir.clone(),
                    rate_limit,
                };

                let id = self.next_item_id;
                self.next_item_id += 1;

                self.queue.insert(
                    0,
                    QueueItem {
                        id,
                        title: meta.title,
                        channel: meta.channel,
                        url: validated,
                        format_label,
                        estimated_bytes,
                        thumbnail: if is_audio {
                            None
                        } else {
                            self.thumbnail.clone()
                        },
                        thumbnail_bytes: if is_audio {
                            None
                        } else {
                            self.thumbnail_bytes.clone()
                        },
                        is_audio,
                        options,
                        status: QueueStatus::Queued,
                        handle: None,
                    },
                );

                self.error_message = None;
                self.start_pending_downloads()
            }
            Message::QueueDownloadEvent(item_id, event) => {
                let mut completed_entry = None;
                let mut failed_this_event = false;
                let mut slot_freed = false;

                if let Some(item) = self.queue.iter_mut().find(|q| q.id == item_id) {
                    if !item.status.is_active() {
                        return Task::none();
                    }

                    match event {
                        DownloadEvent::Progress(progress) => {
                            item.status = QueueStatus::Downloading(progress);
                        }
                        DownloadEvent::Merging => {
                            item.status = QueueStatus::Merging;
                        }
                        DownloadEvent::Completed {
                            file_path,
                            file_size_bytes,
                        } => {
                            item.status = QueueStatus::Completed {
                                file_path: file_path.clone(),
                                file_size_bytes,
                            };
                            item.handle = None;
                            slot_freed = true;
                            let thumb_path = if !item.is_audio && item.thumbnail_bytes.is_some() {
                                history_thumbnail_path(item.id)
                            } else {
                                None
                            };
                            completed_entry = Some((
                                HistoryEntry {
                                    id: item.id,
                                    title: item.title.clone(),
                                    channel: item.channel.clone(),
                                    url: item.url.clone(),
                                    format_label: item.format_label.clone(),
                                    output_dir: item.options.output_dir.clone(),
                                    file_path,
                                    file_size_bytes,
                                    is_audio: item.is_audio,
                                    completed_at_unix: Some(now_unix_secs()),
                                    thumbnail_path: thumb_path,
                                },
                                item.thumbnail.clone(),
                                item.thumbnail_bytes.clone(),
                            ));
                        }
                        DownloadEvent::Failed(err) => {
                            item.status = QueueStatus::Failed(err);
                            item.handle = None;
                            slot_freed = true;
                            failed_this_event = true;
                        }
                    }
                }

                if let Some((entry, handle, bytes)) = completed_entry {
                    self.batch_completed_count += 1;
                    self.last_completed_title = Some(entry.title.clone());
                    if let Some(h) = handle {
                        self.history_thumbnails.insert(entry.id, h);
                    }
                    if self.persist_to_disk
                        && let (Some(path), Some(raw)) = (entry.thumbnail_path.clone(), bytes)
                    {
                        tokio::task::spawn_blocking(move || save_history_thumbnail(&path, &raw));
                    }
                    self.history.insert(0, entry);
                    self.persist_history();
                } else if failed_this_event {
                    self.batch_failed_count += 1;
                }

                let next_task = if slot_freed {
                    self.start_pending_downloads()
                } else {
                    Task::none()
                };

                if slot_freed
                    && self.active_download_count() == 0
                    && !self
                        .queue
                        .iter()
                        .any(|q| matches!(q.status, QueueStatus::Queued))
                {
                    if self.batch_completed_count > 0
                        && self.settings.desktop_notifications
                        && self.persist_to_disk
                    {
                        let (title, body) =
                            if self.batch_completed_count == 1 && self.batch_failed_count == 0 {
                                (
                                    "Download Complete".to_string(),
                                    self.last_completed_title
                                        .clone()
                                        .unwrap_or_else(|| "File saved successfully.".to_string()),
                                )
                            } else if self.batch_failed_count == 0 {
                                (
                                    "Queue Complete".to_string(),
                                    format!("{} downloads completed.", self.batch_completed_count),
                                )
                            } else {
                                (
                                    "Queue Finished".to_string(),
                                    format!(
                                        "{} completed, {} failed.",
                                        self.batch_completed_count, self.batch_failed_count
                                    ),
                                )
                            };
                        tokio::task::spawn_blocking(move || {
                            send_desktop_notification(&title, &body)
                        });
                    }
                    self.batch_completed_count = 0;
                    self.batch_failed_count = 0;
                    self.last_completed_title = None;
                }

                next_task
            }
            Message::PauseQueueItem(item_id) => {
                let mut freed = false;
                if let Some(item) = self.queue.iter_mut().find(|q| q.id == item_id)
                    && (item.status.is_active() || matches!(item.status, QueueStatus::Queued))
                {
                    let was_active = item.status.is_active();
                    let progress = match &item.status {
                        QueueStatus::Downloading(p) => Some(p.clone()),
                        _ => None,
                    };
                    item.handle = None;
                    item.status = QueueStatus::Paused { progress };
                    freed = was_active;
                }
                if freed {
                    self.start_pending_downloads()
                } else {
                    Task::none()
                }
            }
            Message::ResumeQueueItem(item_id) => {
                if let Some(item) = self.queue.iter_mut().find(|q| q.id == item_id)
                    && item.status.is_paused()
                {
                    item.handle = None;
                    item.status = QueueStatus::Queued;
                }
                self.start_pending_downloads()
            }
            Message::PauseAllQueue => {
                for item in &mut self.queue {
                    if item.status.is_active() || matches!(item.status, QueueStatus::Queued) {
                        let progress = match &item.status {
                            QueueStatus::Downloading(p) => Some(p.clone()),
                            _ => None,
                        };
                        item.handle = None;
                        item.status = QueueStatus::Paused { progress };
                    }
                }
                Task::none()
            }
            Message::ResumeAllQueue => {
                for item in &mut self.queue {
                    if item.status.is_paused() {
                        item.handle = None;
                        item.status = QueueStatus::Queued;
                    }
                }
                self.start_pending_downloads()
            }
            Message::CancelQueueItem(item_id) => {
                let mut changed = false;
                if let Some(item) = self.queue.iter_mut().find(|q| q.id == item_id)
                    && item.status.is_pending_or_active()
                {
                    item.handle = None;
                    item.status = QueueStatus::Cancelled;
                    changed = true;
                }
                if changed {
                    self.start_pending_downloads()
                } else {
                    Task::none()
                }
            }
            Message::RetryQueueItem(item_id) => {
                if let Some(item) = self.queue.iter_mut().find(|q| q.id == item_id)
                    && matches!(item.status, QueueStatus::Failed(_) | QueueStatus::Cancelled)
                {
                    item.handle = None;
                    item.status = QueueStatus::Queued;
                }
                self.start_pending_downloads()
            }
            Message::RemoveQueueItem(item_id) => {
                self.queue.retain(|q| q.id != item_id);
                self.start_pending_downloads()
            }
            Message::ClearFinishedQueue => {
                self.queue.retain(|q| !q.status.is_finished());
                Task::none()
            }
            Message::HistoryFilterChanged(query) => {
                self.history_filter = query;
                Task::none()
            }
            Message::OpenPathPressed(path) => {
                match open_path(&path) {
                    Ok(()) => self.action_notice = None,
                    Err(err) => self.action_notice = Some(err),
                }
                Task::none()
            }
            Message::DeleteHistoryItem(id) => {
                let removed_thumb = self
                    .history
                    .iter()
                    .find(|h| h.id == id)
                    .and_then(|h| h.thumbnail_path.clone());
                self.history.retain(|h| h.id != id);
                self.history_thumbnails.remove(&id);
                if self.persist_to_disk
                    && let Some(path) = removed_thumb
                {
                    tokio::task::spawn_blocking(move || remove_history_thumbnail(&path));
                }
                self.persist_history();
                Task::none()
            }
            Message::ClearHistory => {
                let paths: Vec<PathBuf> = self
                    .history
                    .iter()
                    .filter_map(|h| h.thumbnail_path.clone())
                    .collect();
                self.history.clear();
                self.history_thumbnails.clear();
                if self.persist_to_disk && !paths.is_empty() {
                    tokio::task::spawn_blocking(move || {
                        for p in paths {
                            remove_history_thumbnail(&p);
                        }
                    });
                }
                self.persist_history();
                Task::none()
            }
            Message::ThemeSelected(theme) => {
                self.settings.theme = theme;
                self.persist_settings();
                Task::none()
            }
            Message::DesktopNotificationsToggled(enabled) => {
                self.settings.desktop_notifications = enabled;
                self.persist_settings();
                Task::none()
            }
            Message::PickDefaultFolderPressed => {
                let start_dir = self.settings.default_output_dir.clone();
                Task::perform(
                    async move {
                        let mut dialog = rfd::AsyncFileDialog::new();
                        if start_dir.is_dir() {
                            dialog = dialog.set_directory(&start_dir);
                        } else if let Some(parent) = start_dir.parent()
                            && parent.is_dir()
                        {
                            dialog = dialog.set_directory(parent);
                        }
                        dialog.pick_folder().await.map(|h| h.path().to_path_buf())
                    },
                    Message::DefaultFolderPicked,
                )
            }
            Message::DefaultFolderPicked(picked) => {
                if let Some(dir) = picked {
                    self.settings.default_output_dir = dir.clone();
                    self.settings.output_dir_customized = true;
                    self.output_dir = dir;
                    self.persist_settings();
                }
                Task::none()
            }
            Message::MaxConcurrentSelected(n) => {
                self.settings.max_concurrent_downloads = n.clamp(1, 5);
                self.persist_settings();
                self.start_pending_downloads()
            }
            Message::RateLimitChanged(raw) => {
                self.settings.rate_limit = raw.clone();
                match validate_rate_limit(&raw) {
                    Ok(_) => {
                        self.rate_limit_error = None;
                        self.persist_settings();
                    }
                    Err(err) => {
                        self.rate_limit_error = Some(err);
                    }
                }
                Task::none()
            }
        }
    }

    fn should_show_update_toast(&self) -> bool {
        !self.update_toast_dismissed
            && (self.is_updating_app
                || self.app_updated_version.is_some()
                || self.has_app_update()
                || self.app_update_error.is_some())
    }

    fn view_update_toast(&self, p: Palette) -> Element<'_, Message> {
        let mut content = row![].spacing(12).align_y(Alignment::Center);

        if let Some(ver) = &self.app_updated_version {
            content = content
                .push(
                    text(format!("Version v{ver} is ready!"))
                        .size(14)
                        .color(p.text_primary),
                )
                .push(
                    button(text("Restart").size(14).font(BOLD_FONT))
                        .padding([6, 16])
                        .style(theme::pill_cta_button(p))
                        .on_press(Message::RestartAppPressed),
                );
        } else if self.is_updating_app {
            let latest = self.latest_app_version.as_deref().unwrap_or("latest");
            content = content.push(
                text(format!("Updating to v{latest}..."))
                    .size(14)
                    .color(p.text_primary),
            );
        } else if self.app_update_error.is_some() {
            content = content
                .push(text("App update failed.").size(14).color(p.danger))
                .push(
                    button(text("Open download page").size(14).font(BOLD_FONT))
                        .padding([6, 16])
                        .style(theme::pill_cta_button(p))
                        .on_press(Message::OpenUrlPressed(RELEASES_PAGE_URL.to_string())),
                );
        } else {
            let latest = self.latest_app_version.as_deref().unwrap_or("latest");
            let btn_label = match self.app_update_target {
                UpdateTarget::SelfReplace(_) => "Update",
                UpdateTarget::ManualReleasePage => "Open download page",
            };
            let action = button(text(btn_label).size(14).font(BOLD_FONT))
                .padding([6, 16])
                .style(theme::pill_cta_button(p));
            let action_el: Element<'_, Message> = if self.active_download_count() > 0 {
                action.into()
            } else {
                action.on_press(Message::UpdateAppPressed).into()
            };

            content = content
                .push(
                    text(format!("Version v{latest} is available!"))
                        .size(14)
                        .color(p.text_primary),
                )
                .push(action_el);
        }

        content = content.push(
            button(icons::close(16.0, p.text_muted))
                .padding(5)
                .style(theme::ghost_button(p))
                .on_press(Message::DismissUpdateToast),
        );

        container(content)
            .padding([10, 14])
            .style(move |_| theme::floating_toast(p))
            .into()
    }

    fn view(&self) -> Element<'_, Message> {
        let p = theme::palette(self.settings.theme);

        container(responsive(move |size: Size| {
            let m = LayoutMetrics::from_window_width(size.width);
            let top_nav = self.view_top_nav(p, m);

            let page_body: Element<'_, Message> = match self.active_tab {
                ActiveTab::Download => self.view_download_page(p, m),
                ActiveTab::Queue => self.view_queue_page(p, m),
                ActiveTab::History => self.view_history_page(p, m),
                ActiveTab::Settings => self.view_settings_page(p, m),
            };

            let base: Element<'_, Message> = column![top_nav, page_body]
                .width(Length::Fill)
                .height(Length::Fill)
                .into();

            if self.should_show_update_toast() {
                let toast_layer = container(self.view_update_toast(p))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .center_x(Length::Fill)
                    .align_bottom(Length::Fill)
                    .padding(Padding {
                        bottom: 24.0,
                        ..Padding::ZERO
                    });

                stack![base, toast_layer]
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
            } else {
                base
            }
        }))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| theme::root_bg(p))
        .into()
    }

    fn view_top_nav(&self, p: Palette, m: LayoutMetrics) -> Element<'_, Message> {
        let brand: Element<'_, Message> = if m.compact_header {
            icons::brand_logo(30.0).into()
        } else {
            row![
                icons::brand_logo(30.0),
                text("AVGet").size(16).font(BOLD_FONT).color(p.text_primary),
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .into()
        };

        let queue_count = self.pending_or_active_count();
        let queue_label = if queue_count > 0 {
            format!("Queue {queue_count}")
        } else {
            "Queue".to_string()
        };

        let nav_tabs = row![
            self.top_nav_tab(
                p,
                ActiveTab::Download,
                "Download".to_string(),
                icons::download(
                    18.0,
                    if self.active_tab == ActiveTab::Download {
                        p.text_primary
                    } else {
                        p.text_muted
                    }
                ),
            ),
            self.top_nav_tab(
                p,
                ActiveTab::Queue,
                queue_label,
                icons::queue(
                    18.0,
                    if self.active_tab == ActiveTab::Queue {
                        p.text_primary
                    } else {
                        p.text_muted
                    }
                ),
            ),
            self.top_nav_tab(
                p,
                ActiveTab::History,
                "History".to_string(),
                icons::history(
                    18.0,
                    if self.active_tab == ActiveTab::History {
                        p.text_primary
                    } else {
                        p.text_muted
                    }
                ),
            ),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let status_dot_color = if self.has_app_update()
            || self.app_updated_version.is_some()
            || (self.deps_checked && self.deps.missing_warning().is_some())
        {
            p.warning
        } else {
            p.success
        };

        let version_btn = button(
            row![
                container(Space::new().width(6).height(6))
                    .style(move |_| theme::dot(status_dot_color)),
                text(format!("v{CURRENT_VERSION}"))
                    .size(14)
                    .font(MONO_FONT)
                    .color(p.text_muted),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([6, 10])
        .style(theme::ghost_button(p))
        .on_press(Message::TabSelected(ActiveTab::Settings));

        let settings_active = self.active_tab == ActiveTab::Settings;
        let settings_btn = button(icons::settings(
            18.0,
            if settings_active {
                p.text_primary
            } else {
                p.text_muted
            },
        ))
        .padding([7, 9])
        .style(theme::nav_pill(p, settings_active))
        .on_press(Message::TabSelected(ActiveTab::Settings));

        let right_controls = row![version_btn, settings_btn]
            .spacing(4)
            .align_y(Alignment::Center);

        let bar_inner = row![
            container(brand).width(Length::Fill),
            container(nav_tabs).width(Length::Shrink),
            container(right_controls)
                .width(Length::Fill)
                .align_right(Length::Fill),
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .padding(Padding::from([12, m.page_padding]))
        .width(Length::Fixed(m.content_max_width));

        column![
            container(bar_inner)
                .width(Length::Fill)
                .center_x(Length::Fill)
                .style(move |_| theme::top_bar(p)),
            container(Space::new().height(1))
                .width(Length::Fill)
                .style(move |_| theme::divider(p)),
        ]
        .width(Length::Fill)
        .into()
    }

    fn top_nav_tab<'a>(
        &self,
        p: Palette,
        tab: ActiveTab,
        label: String,
        icon: iced::widget::svg::Svg<'a>,
    ) -> Element<'a, Message> {
        let active = self.active_tab == tab;
        button(
            row![
                icon,
                text(label)
                    .size(15)
                    .wrapping(text::Wrapping::None)
                    .color(if active { p.text_primary } else { p.text_muted }),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([7, 14])
        .width(Length::Shrink)
        .style(theme::nav_pill(p, active))
        .on_press(Message::TabSelected(tab))
        .into()
    }

    fn view_banners(&self, p: Palette) -> Element<'_, Message> {
        let mut col = column![].spacing(8).width(Length::Fill);

        if self.deps_checked
            && let Some(warning) = self.deps.missing_warning()
        {
            let mut actions = row![].spacing(8).align_y(Alignment::Center);

            if self.deps.yt_dlp.is_none() {
                let btn = if self.is_updating_yt_dlp {
                    button(text("Installing yt-dlp...").size(14))
                        .padding([6, 10])
                        .style(theme::subtle_button(p))
                } else {
                    let b = button(text("Install yt-dlp").size(14).font(BOLD_FONT))
                        .padding([6, 12])
                        .style(theme::cta_button(p));
                    if self.active_download_count() > 0 || self.is_fetching {
                        b
                    } else {
                        b.on_press(Message::UpdateYtDlpPressed)
                    }
                };
                actions = actions.push(btn);
            }

            if self.deps.ffmpeg.is_none() {
                let btn = if self.is_installing_ffmpeg {
                    button(text("Installing ffmpeg...").size(14))
                        .padding([6, 10])
                        .style(theme::subtle_button(p))
                } else {
                    let b = button(text("Install ffmpeg").size(14).font(BOLD_FONT))
                        .padding([6, 12])
                        .style(theme::cta_button(p));
                    if self.active_download_count() > 0 {
                        b
                    } else {
                        b.on_press(Message::InstallFfmpegPressed)
                    }
                };
                actions = actions.push(btn);
            }

            let banner_body = column![text(warning).size(14).color(p.warning), actions].spacing(8);

            col = col.push(
                container(banner_body)
                    .padding([10, 12])
                    .width(Length::Fill)
                    .style(move |_| theme::status_banner(p, p.warning)),
            );
        }

        if let Some(status) = &self.ffmpeg_status {
            let (msg, color) = match status {
                Ok(ok) => (ok.as_str(), p.success),
                Err(err) => (err.as_str(), p.danger),
            };
            col = col.push(
                container(text(msg).size(14).color(color))
                    .padding([10, 12])
                    .width(Length::Fill)
                    .style(move |_| theme::status_banner(p, color)),
            );
        }

        if let Some(status) = &self.update_status {
            let (msg, color) = match status {
                Ok(ok) => (ok.as_str(), p.success),
                Err(err) => (err.as_str(), p.danger),
            };
            col = col.push(
                container(text(msg).size(14).color(color))
                    .padding([10, 12])
                    .width(Length::Fill)
                    .style(move |_| theme::status_banner(p, color)),
            );
        }

        if let Some(err) = &self.error_message {
            col = col.push(
                container(text(err).size(14).color(p.danger))
                    .padding([10, 12])
                    .width(Length::Fill)
                    .style(move |_| theme::status_banner(p, p.danger)),
            );
        }

        if let Some(notice) = &self.action_notice {
            col = col.push(
                container(text(notice).size(14).color(p.warning))
                    .padding([10, 12])
                    .width(Length::Fill)
                    .style(move |_| theme::status_banner(p, p.warning)),
            );
        }

        col.into()
    }

    fn view_download_page(&self, p: Palette, m: LayoutMetrics) -> Element<'_, Message> {
        let input_box = container(
            row![
                icons::link(17.0, p.text_muted),
                text_input("Paste a video or playlist URL...", &self.url_input)
                    .on_input(Message::UrlChanged)
                    .on_submit(Message::FetchPressed)
                    .padding([8, 4])
                    .size(15)
                    .font(MONO_FONT)
                    .width(Length::Fill)
                    .style(theme::borderless_input(p)),
                button(icons::clipboard(17.0, p.text_muted))
                    .padding([6, 8])
                    .style(theme::ghost_button(p))
                    .on_press(Message::PasteClipboardPressed),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .padding([3, 12])
        .width(Length::Fill)
        .style(move |_| theme::card(p, 8.0));

        let fetch_btn: Element<'_, Message> = if self.is_fetching {
            button(text("Cancel").size(15).font(BOLD_FONT))
                .padding([10, 20])
                .style(theme::cta_button(p))
                .on_press(Message::CancelFetchPressed)
                .into()
        } else {
            let b = button(text("Fetch").size(15).font(BOLD_FONT))
                .padding([10, 22])
                .style(theme::subtle_button(p));
            if self.is_updating_yt_dlp {
                b.into()
            } else {
                b.on_press(Message::FetchPressed).into()
            }
        };

        let url_bar = row![input_box, fetch_btn]
            .spacing(10)
            .align_y(Alignment::Center)
            .width(Length::Fill);

        let mut col = column![url_bar]
            .spacing(14)
            .padding(Padding {
                top: 24.0,
                right: f32::from(m.page_padding),
                bottom: 28.0,
                left: f32::from(m.page_padding),
            })
            .width(Length::Fixed(m.content_max_width));

        if let Some(meta) = &self.metadata
            && meta.is_playlist_url
        {
            col = col.push(
                row![
                    icons::info(16.0, p.warning),
                    text("Playlist URL detected — downloading active video only (--no-playlist)")
                        .size(14)
                        .color(p.warning)
                        .width(Length::Fill),
                    button(
                        row![
                            icons::playlist(15.0, p.text_primary),
                            text("Load Playlist").size(13).font(BOLD_FONT),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .padding([5, 11])
                    .style(theme::subtle_button(p))
                    .on_press(Message::LoadPlaylistPressed),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .width(Length::Fill),
            );
        }

        col = col.push(self.view_banners(p));

        if self.is_fetching {
            col = col.push(self.view_fetching_skeleton(p, m));
        } else if let Some(pl) = &self.playlist {
            col = col.push(self.view_playlist_picker(p, m, pl));
        } else if let Some(meta) = &self.metadata {
            col = col.push(self.view_download_hero(p, m, meta));
        } else {
            col = col.push(
                container(
                    column![
                        icons::download(26.0, p.text_muted),
                        text("Ready to fetch")
                            .size(17)
                            .font(BOLD_FONT)
                            .color(p.text_primary),
                        text("Paste a video or playlist link above and click Fetch to choose format, resolution, and output folder.")
                            .size(15)
                            .color(p.text_muted),
                    ]
                    .spacing(8)
                    .align_x(Alignment::Center),
                )
                .padding([40, 24])
                .center_x(Length::Fill)
                .style(move |_| theme::card(p, 10.0)),
            );
        }

        // Recent Queue section at bottom (matching mockup 3)
        col = col.push(Space::new().height(6));
        col = col.push(self.view_recent_queue_section(p));

        scrollable(container(col).width(Length::Fill).center_x(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_fetching_skeleton(&self, p: Palette, m: LayoutMetrics) -> Element<'_, Message> {
        let pulse = 0.55 + 0.30 * ((self.spinner_tick as f32) * 0.14).sin().abs();
        let is_dark = self.settings.theme == AppTheme::Dark;

        let spinner = icons::spinner(44.0, self.spinner_tick, is_dark);

        let label = if self.is_fetching_playlist {
            "Loading playlist..."
        } else {
            "Fetching..."
        };

        let left_box = container(
            column![
                spinner,
                text(label).size(14).font(MONO_FONT).color(p.text_muted),
            ]
            .spacing(12)
            .align_x(Alignment::Center),
        )
        .center_x(Length::Fixed(m.thumb_width))
        .center_y(Length::Fixed(m.thumb_height))
        .style(move |_| theme::card(p, 10.0));

        let title_skeleton = row![
            container(Space::new().height(22))
                .width(Length::FillPortion(4))
                .style(move |_| theme::skeleton_block(p, pulse, 6.0)),
            Space::new().width(Length::FillPortion(1)),
        ]
        .width(Length::Fill);

        let sub_skeleton = row![
            container(Space::new().height(16))
                .width(Length::FillPortion(3))
                .style(move |_| theme::skeleton_block(p, pulse * 0.75, 5.0)),
            Space::new().width(Length::FillPortion(2)),
        ]
        .width(Length::Fill);

        let left_col =
            column![left_box, column![title_skeleton, sub_skeleton].spacing(7)].spacing(12);

        let skel = move |h: f32, r: f32, a: f32| {
            container(Space::new().height(h))
                .width(Length::Fill)
                .style(move |_| theme::skeleton_block(p, a, r))
        };

        let label_skel = move |w: f32| {
            container(Space::new().width(w).height(16))
                .style(move |_| theme::skeleton_block(p, pulse * 0.7, 4.0))
        };

        let right_card = container(
            column![
                column![label_skel(82.0), skel(43.0, 8.0, pulse)].spacing(7),
                column![
                    label_skel(54.0),
                    row![
                        skel(36.0, 7.0, pulse).width(Length::FillPortion(1)),
                        skel(36.0, 7.0, pulse).width(Length::FillPortion(1)),
                    ]
                    .spacing(8),
                ]
                .spacing(7),
                column![
                    row![
                        label_skel(76.0),
                        Space::new().width(Length::Fill),
                        label_skel(64.0),
                    ]
                    .align_y(Alignment::Center),
                    row![
                        skel(36.0, 7.0, pulse * 0.9).width(Length::FillPortion(1)),
                        skel(36.0, 7.0, pulse * 0.9).width(Length::FillPortion(1)),
                        skel(36.0, 7.0, pulse * 0.9).width(Length::FillPortion(1)),
                        skel(36.0, 7.0, pulse * 0.9).width(Length::FillPortion(1)),
                    ]
                    .spacing(6),
                ]
                .spacing(7),
                column![
                    row![
                        label_skel(56.0),
                        Space::new().width(Length::Fill),
                        label_skel(54.0),
                    ]
                    .align_y(Alignment::Center),
                    skel(38.0, 7.0, pulse * 0.85),
                ]
                .spacing(6),
                skel(44.0, 8.0, (pulse + 0.15).min(1.0)),
            ]
            .spacing(14)
            .width(Length::Fill),
        )
        .padding(18)
        .width(Length::Fill)
        .style(move |_| theme::card(p, 10.0));

        if m.split_download_hero {
            row![
                left_col.width(Length::Fixed(m.thumb_width)),
                right_card.width(Length::Fill),
            ]
            .spacing(22)
            .align_y(Alignment::Start)
            .width(Length::Fill)
            .into()
        } else {
            column![left_col, right_card]
                .spacing(18)
                .width(Length::Fill)
                .into()
        }
    }

    fn view_download_hero<'a>(
        &'a self,
        p: Palette,
        m: LayoutMetrics,
        meta: &'a VideoMetadata,
    ) -> Element<'a, Message> {
        // Left: 16:9 Thumbnail + duration overlay + title + metadata line
        let preview_base: Element<'a, Message> = if let Some(handle) = &self.thumbnail {
            container(
                image(handle.clone())
                    .width(Length::Fixed(m.thumb_width))
                    .height(Length::Fixed(m.thumb_height))
                    .content_fit(ContentFit::Contain),
            )
            .clip(true)
            .center_x(Length::Fixed(m.thumb_width))
            .center_y(Length::Fixed(m.thumb_height))
            .style(move |_| theme::surface_elevated(p, 10.0))
            .into()
        } else {
            container(icons::video(32.0, p.text_muted))
                .center_x(Length::Fixed(m.thumb_width))
                .center_y(Length::Fixed(m.thumb_height))
                .style(move |_| theme::surface_elevated(p, 10.0))
                .into()
        };

        let thumb_with_badge: Element<'a, Message> = if meta.duration_secs.is_some() {
            let duration_badge = container(
                text(format_duration(meta.duration_secs))
                    .size(13)
                    .font(MONO_BOLD_FONT)
                    .color(Color::WHITE),
            )
            .padding([3, 7])
            .style(|_| theme::duration_overlay());

            container(stack![
                preview_base,
                container(duration_badge)
                    .width(Length::Fixed(m.thumb_width))
                    .height(Length::Fixed(m.thumb_height))
                    .align_right(Length::Fixed(m.thumb_width))
                    .align_bottom(Length::Fixed(m.thumb_height))
                    .padding(10),
            ])
            .width(Length::Fixed(m.thumb_width))
            .height(Length::Fixed(m.thumb_height))
            .into()
        } else {
            preview_base
        };

        let mut subtitle_parts = vec![meta.channel.clone()];
        if let Some(max_res) = meta.available_resolutions.first() {
            subtitle_parts.push(format!("{} Max", max_res.short_label()));
        }
        if meta.has_stereo_audio {
            subtitle_parts.push("Stereo Audio".to_string());
        }

        let left_col = column![
            thumb_with_badge,
            column![
                text(&meta.title)
                    .size(19)
                    .font(BOLD_FONT)
                    .color(p.text_primary),
                text(subtitle_parts.join(" • "))
                    .size(14)
                    .font(MONO_FONT)
                    .color(p.text_muted),
            ]
            .spacing(5),
        ]
        .spacing(12);

        // Right: Options Card
        let video_active = self.mode == DownloadMode::VideoAudio;
        let audio_active = self.mode == DownloadMode::AudioOnly;

        let media_type_switch = container(
            row![
                button(
                    container(
                        row![
                            icons::video(
                                16.0,
                                if video_active {
                                    p.text_primary
                                } else {
                                    p.text_muted
                                }
                            ),
                            text("Video").size(15).font(if video_active {
                                BOLD_FONT
                            } else {
                                Font::DEFAULT
                            }),
                        ]
                        .spacing(7)
                        .align_y(Alignment::Center)
                    )
                    .center_x(Length::Fill)
                )
                .padding([7, 10])
                .width(Length::FillPortion(1))
                .style(theme::segment_button(p, video_active))
                .on_press(Message::ModeSelected(DownloadMode::VideoAudio)),
                button(
                    container(
                        row![
                            icons::waveform(
                                16.0,
                                16.0,
                                if audio_active {
                                    p.text_primary
                                } else {
                                    p.text_muted
                                }
                            ),
                            text("Audio").size(15).font(if audio_active {
                                BOLD_FONT
                            } else {
                                Font::DEFAULT
                            }),
                        ]
                        .spacing(7)
                        .align_y(Alignment::Center)
                    )
                    .center_x(Length::Fill)
                )
                .padding([7, 10])
                .width(Length::FillPortion(1))
                .style(theme::segment_button(p, audio_active))
                .on_press(Message::ModeSelected(DownloadMode::AudioOnly)),
            ]
            .spacing(4),
        )
        .padding(4)
        .width(Length::Fill)
        .style(move |_| theme::segment_group(p, 8.0));

        let mut options_col = column![
            column![
                text("Media Type").size(14).color(p.text_muted),
                media_type_switch,
            ]
            .spacing(7),
        ]
        .spacing(14)
        .width(Length::Fill);

        let est_label = meta
            .estimated_bytes(self.mode, self.resolution)
            .map(|b| format!("~{}", format_bytes(b)));

        match self.mode {
            DownloadMode::VideoAudio => {
                let mut fmt_row = row![].spacing(8).width(Length::Fill);
                for &fmt in VideoContainer::ALL {
                    let selected = self.video_container == fmt;
                    fmt_row = fmt_row.push(
                        button(
                            container(text(fmt.to_string()).size(14).font(if selected {
                                BOLD_FONT
                            } else {
                                Font::DEFAULT
                            }))
                            .center_x(Length::Fill),
                        )
                        .padding([8, 10])
                        .width(Length::FillPortion(1))
                        .style(theme::option_pill(p, selected))
                        .on_press(Message::VideoContainerSelected(fmt)),
                    );
                }

                options_col = options_col
                    .push(column![text("Format").size(14).color(p.text_muted), fmt_row].spacing(7));

                let mut res_header = row![
                    text("Resolution").size(14).color(p.text_muted),
                    Space::new().width(Length::Fill),
                ]
                .align_y(Alignment::Center);
                if let Some(est) = &est_label {
                    res_header = res_header.push(
                        text(est.clone())
                            .size(13)
                            .font(MONO_FONT)
                            .color(p.text_muted),
                    );
                }

                let mut res_row = row![].spacing(6).width(Length::Fill);
                for &res in &meta.available_resolutions {
                    let selected = self.resolution == res;
                    res_row = res_row.push(
                        button(
                            container(text(res.short_label()).size(14).font(if selected {
                                BOLD_FONT
                            } else {
                                Font::DEFAULT
                            }))
                            .center_x(Length::Fill),
                        )
                        .padding([8, 6])
                        .width(Length::FillPortion(1))
                        .style(theme::option_pill(p, selected))
                        .on_press(Message::ResolutionSelected(res)),
                    );
                }

                options_col = options_col.push(column![res_header, res_row].spacing(7));
            }
            DownloadMode::AudioOnly => {
                let mut fmt_header = row![
                    text("Format").size(14).color(p.text_muted),
                    Space::new().width(Length::Fill),
                ]
                .align_y(Alignment::Center);
                if let Some(est) = &est_label {
                    fmt_header = fmt_header.push(
                        text(est.clone())
                            .size(13)
                            .font(MONO_FONT)
                            .color(p.text_muted),
                    );
                }

                let mut fmt_row = row![].spacing(8).width(Length::Fill);
                for &fmt in AudioFormat::ALL {
                    let selected = self.audio_format == fmt;
                    fmt_row = fmt_row.push(
                        button(
                            container(text(fmt.to_string()).size(14).font(if selected {
                                BOLD_FONT
                            } else {
                                Font::DEFAULT
                            }))
                            .center_x(Length::Fill),
                        )
                        .padding([8, 8])
                        .width(Length::FillPortion(1))
                        .style(theme::option_pill(p, selected))
                        .on_press(Message::AudioFormatSelected(fmt)),
                    );
                }

                options_col = options_col.push(column![fmt_header, fmt_row].spacing(7));
            }
        }

        // Save to
        let save_header = row![
            text("Save to").size(14).color(p.text_muted),
            Space::new().width(Length::Fill),
            button(text("Change").size(14).color(p.text_primary))
                .padding([2, 6])
                .style(theme::ghost_button(p))
                .on_press(Message::PickOutputFolderPressed),
        ]
        .align_y(Alignment::Center);

        let save_box = container(
            row![
                icons::folder(16.0, p.text_muted),
                text(self.output_dir.to_string_lossy().into_owned())
                    .size(14)
                    .font(MONO_FONT)
                    .color(p.text_primary)
                    .width(Length::Fill),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([9, 10])
        .width(Length::Fill)
        .style(move |_| theme::input_well(p, 7.0));

        options_col = options_col.push(column![save_header, save_box].spacing(6));

        // Dynamic crimson CTA button (Download MP4 / Download MKV / Download MP3 / ...)
        let cta_label = match self.mode {
            DownloadMode::VideoAudio => format!("Download {}", self.video_container),
            DownloadMode::AudioOnly => format!("Download {}", self.audio_format),
        };

        let cta_btn = button(
            container(
                row![
                    icons::download(17.0, Color::WHITE),
                    text(cta_label).size(15).font(BOLD_FONT).color(Color::WHITE),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .center_x(Length::Fill),
        )
        .padding([11, 14])
        .width(Length::Fill)
        .style(theme::cta_button(p));

        let cta_el: Element<'a, Message> = if self.is_updating_yt_dlp {
            cta_btn.into()
        } else {
            cta_btn.on_press(Message::DownloadNowPressed).into()
        };
        options_col = options_col.push(cta_el);

        let right_card = container(options_col)
            .padding(18)
            .width(Length::Fill)
            .style(move |_| theme::card(p, 10.0));

        if m.split_download_hero {
            row![
                left_col.width(Length::Fixed(m.thumb_width)),
                right_card.width(Length::Fill),
            ]
            .spacing(22)
            .align_y(Alignment::Start)
            .width(Length::Fill)
            .into()
        } else {
            column![left_col, right_card]
                .spacing(18)
                .width(Length::Fill)
                .into()
        }
    }

    fn view_playlist_picker<'a>(
        &'a self,
        p: Palette,
        m: LayoutMetrics,
        pl: &'a PlaylistMetadata,
    ) -> Element<'a, Message> {
        let total = pl.entries.len();
        let selected_count = pl.entries.iter().filter(|e| e.selected).count();
        let all_selected = selected_count == total && total > 0;

        let count_text = if pl.truncated {
            format!("{selected_count} of {total} selected (first {MAX_PLAYLIST_ITEMS} shown)")
        } else {
            format!("{selected_count} of {total} selected")
        };

        let header = row![
            column![
                row![
                    icons::playlist(18.0, p.accent_dot),
                    text(&pl.title)
                        .size(18)
                        .font(BOLD_FONT)
                        .color(p.text_primary),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text(format!("{} • {count_text}", pl.channel))
                    .size(13)
                    .font(MONO_FONT)
                    .color(p.text_muted),
            ]
            .spacing(4)
            .width(Length::Fill),
            button(
                text(if all_selected {
                    "Deselect All"
                } else {
                    "Select All"
                })
                .size(13),
            )
            .padding([6, 12])
            .style(theme::subtle_button(p))
            .on_press(Message::SelectAllPlaylist(!all_selected)),
        ]
        .spacing(12)
        .align_y(Alignment::Center);

        let mut list = column![].width(Length::Fill);
        for (idx, entry) in pl.entries.iter().enumerate() {
            let checkbox: Element<'a, Message> = if entry.selected {
                container(icons::check(12.0, Color::WHITE))
                    .center_x(Length::Fixed(18.0))
                    .center_y(Length::Fixed(18.0))
                    .style(move |_| theme::checkbox_box(p, true))
                    .into()
            } else {
                container(Space::new().width(18).height(18))
                    .style(move |_| theme::checkbox_box(p, false))
                    .into()
            };

            const THUMB_W: f32 = 88.0;
            const THUMB_H: f32 = 50.0;

            let thumb_base: Element<'a, Message> =
                if let Some((handle, _)) = self.playlist_thumbnails.get(&idx) {
                    container(
                        image(handle.clone())
                            .width(Length::Fixed(THUMB_W))
                            .height(Length::Fixed(THUMB_H))
                            .content_fit(ContentFit::Cover),
                    )
                    .clip(true)
                    .width(Length::Fixed(THUMB_W))
                    .height(Length::Fixed(THUMB_H))
                    .style(move |_| theme::surface_elevated(p, 6.0))
                    .into()
                } else {
                    container(icons::video(18.0, p.text_muted))
                        .center_x(Length::Fixed(THUMB_W))
                        .center_y(Length::Fixed(THUMB_H))
                        .style(move |_| theme::surface_elevated(p, 6.0))
                        .into()
                };

            let thumb_el: Element<'a, Message> = if entry.duration_secs.is_some() {
                let dur_badge = container(
                    text(format_duration(entry.duration_secs))
                        .size(11)
                        .font(MONO_BOLD_FONT)
                        .color(Color::WHITE),
                )
                .padding([2, 5])
                .style(|_| theme::duration_overlay());

                container(stack![
                    thumb_base,
                    container(dur_badge)
                        .width(Length::Fixed(THUMB_W))
                        .height(Length::Fixed(THUMB_H))
                        .align_right(Length::Fixed(THUMB_W))
                        .align_bottom(Length::Fixed(THUMB_H))
                        .padding(4),
                ])
                .width(Length::Fixed(THUMB_W))
                .height(Length::Fixed(THUMB_H))
                .into()
            } else {
                thumb_base
            };

            let item_row = button(
                row![
                    checkbox,
                    text(format!("{:02}", idx + 1))
                        .size(13)
                        .font(MONO_FONT)
                        .color(p.text_muted),
                    thumb_el,
                    column![
                        text(&entry.title)
                            .size(14)
                            .font(BOLD_FONT)
                            .color(if entry.selected {
                                p.text_primary
                            } else {
                                p.text_muted
                            }),
                        text(&entry.channel).size(13).color(p.text_muted),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            )
            .padding([10, 12])
            .width(Length::Fill)
            .style(theme::ghost_button(p))
            .on_press(Message::TogglePlaylistItem(idx));

            list = list.push(item_row);
            if idx + 1 < total {
                list = list.push(
                    container(Space::new().height(1))
                        .width(Length::Fill)
                        .style(move |_| theme::divider(p)),
                );
            }
        }

        let list_card = container(
            scrollable(list)
                .width(Length::Fill)
                .height(Length::Fixed(370.0)),
        )
        .width(Length::Fill)
        .style(move |_| theme::card(p, 10.0));

        let left_col = column![header, list_card].spacing(12);

        // Right: Options Card for Playlist batch download
        let video_active = self.mode == DownloadMode::VideoAudio;
        let audio_active = self.mode == DownloadMode::AudioOnly;

        let media_type_switch = container(
            row![
                button(
                    container(
                        row![
                            icons::video(
                                16.0,
                                if video_active {
                                    p.text_primary
                                } else {
                                    p.text_muted
                                }
                            ),
                            text("Video").size(15).font(if video_active {
                                BOLD_FONT
                            } else {
                                Font::DEFAULT
                            }),
                        ]
                        .spacing(7)
                        .align_y(Alignment::Center)
                    )
                    .center_x(Length::Fill)
                )
                .padding([7, 10])
                .width(Length::FillPortion(1))
                .style(theme::segment_button(p, video_active))
                .on_press(Message::ModeSelected(DownloadMode::VideoAudio)),
                button(
                    container(
                        row![
                            icons::waveform(
                                16.0,
                                16.0,
                                if audio_active {
                                    p.text_primary
                                } else {
                                    p.text_muted
                                }
                            ),
                            text("Audio").size(15).font(if audio_active {
                                BOLD_FONT
                            } else {
                                Font::DEFAULT
                            }),
                        ]
                        .spacing(7)
                        .align_y(Alignment::Center)
                    )
                    .center_x(Length::Fill)
                )
                .padding([7, 10])
                .width(Length::FillPortion(1))
                .style(theme::segment_button(p, audio_active))
                .on_press(Message::ModeSelected(DownloadMode::AudioOnly)),
            ]
            .spacing(4),
        )
        .padding(4)
        .width(Length::Fill)
        .style(move |_| theme::segment_group(p, 8.0));

        let mut options_col = column![
            column![
                text("Media Type").size(14).color(p.text_muted),
                media_type_switch,
            ]
            .spacing(7),
        ]
        .spacing(14)
        .width(Length::Fill);

        const PLAYLIST_RESOLUTIONS: [Resolution; 5] = [
            Resolution::P2160,
            Resolution::P1080,
            Resolution::P720,
            Resolution::P480,
            Resolution::P360,
        ];

        match self.mode {
            DownloadMode::VideoAudio => {
                let mut fmt_row = row![].spacing(8).width(Length::Fill);
                for &fmt in VideoContainer::ALL {
                    let selected = self.video_container == fmt;
                    fmt_row = fmt_row.push(
                        button(
                            container(text(fmt.to_string()).size(14).font(if selected {
                                BOLD_FONT
                            } else {
                                Font::DEFAULT
                            }))
                            .center_x(Length::Fill),
                        )
                        .padding([8, 10])
                        .width(Length::FillPortion(1))
                        .style(theme::option_pill(p, selected))
                        .on_press(Message::VideoContainerSelected(fmt)),
                    );
                }

                options_col = options_col
                    .push(column![text("Format").size(14).color(p.text_muted), fmt_row].spacing(7));

                let mut res_row = row![].spacing(6).width(Length::Fill);
                for res in PLAYLIST_RESOLUTIONS {
                    let selected = self.resolution == res;
                    res_row = res_row.push(
                        button(
                            container(text(res.short_label()).size(14).font(if selected {
                                BOLD_FONT
                            } else {
                                Font::DEFAULT
                            }))
                            .center_x(Length::Fill),
                        )
                        .padding([8, 6])
                        .width(Length::FillPortion(1))
                        .style(theme::option_pill(p, selected))
                        .on_press(Message::ResolutionSelected(res)),
                    );
                }

                options_col = options_col.push(
                    column![text("Max Resolution").size(14).color(p.text_muted), res_row]
                        .spacing(7),
                );
            }
            DownloadMode::AudioOnly => {
                let mut fmt_row = row![].spacing(8).width(Length::Fill);
                for &fmt in AudioFormat::ALL {
                    let selected = self.audio_format == fmt;
                    fmt_row = fmt_row.push(
                        button(
                            container(text(fmt.to_string()).size(14).font(if selected {
                                BOLD_FONT
                            } else {
                                Font::DEFAULT
                            }))
                            .center_x(Length::Fill),
                        )
                        .padding([8, 8])
                        .width(Length::FillPortion(1))
                        .style(theme::option_pill(p, selected))
                        .on_press(Message::AudioFormatSelected(fmt)),
                    );
                }
                options_col = options_col
                    .push(column![text("Format").size(14).color(p.text_muted), fmt_row].spacing(7));
            }
        }

        let save_header = row![
            text("Save to").size(14).color(p.text_muted),
            Space::new().width(Length::Fill),
            button(text("Change").size(14).color(p.text_primary))
                .padding([2, 6])
                .style(theme::ghost_button(p))
                .on_press(Message::PickOutputFolderPressed),
        ]
        .align_y(Alignment::Center);

        let save_box = container(
            row![
                icons::folder(16.0, p.text_muted),
                text(self.output_dir.to_string_lossy().into_owned())
                    .size(14)
                    .font(MONO_FONT)
                    .color(p.text_primary)
                    .width(Length::Fill),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([9, 10])
        .width(Length::Fill)
        .style(move |_| theme::input_well(p, 7.0));

        options_col = options_col.push(column![save_header, save_box].spacing(6));

        let fmt_name = match self.mode {
            DownloadMode::VideoAudio => self.video_container.to_string(),
            DownloadMode::AudioOnly => self.audio_format.to_string(),
        };
        let cta_label = if selected_count == 1 {
            format!("Download 1 {fmt_name}")
        } else {
            format!("Download {selected_count} {fmt_name}s")
        };

        let cta_btn = button(
            container(
                row![
                    icons::download(17.0, Color::WHITE),
                    text(cta_label).size(15).font(BOLD_FONT).color(Color::WHITE),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .center_x(Length::Fill),
        )
        .padding([11, 14])
        .width(Length::Fill)
        .style(theme::cta_button(p));

        let cta_el: Element<'a, Message> = if self.is_updating_yt_dlp || selected_count == 0 {
            cta_btn.into()
        } else {
            cta_btn.on_press(Message::DownloadPlaylistPressed).into()
        };
        options_col = options_col.push(cta_el);

        let right_card = container(options_col)
            .padding(18)
            .width(Length::Fill)
            .style(move |_| theme::card(p, 10.0));

        if m.split_download_hero {
            row![
                left_col.width(Length::Fixed(m.thumb_width)),
                right_card.width(Length::Fill),
            ]
            .spacing(22)
            .align_y(Alignment::Start)
            .width(Length::Fill)
            .into()
        } else {
            column![left_col, right_card]
                .spacing(18)
                .width(Length::Fill)
                .into()
        }
    }

    fn view_recent_queue_section(&self, p: Palette) -> Element<'_, Message> {
        let active = self.active_download_count();
        let max_p = self.settings.max_concurrent_downloads;
        let completed = self.completed_queue_count();
        let has_finished = self.queue.iter().any(|q| q.status.is_finished());

        let mut header = row![
            text("Recent Queue")
                .size(16)
                .font(BOLD_FONT)
                .color(p.text_primary),
            text(format!(
                "{active} of {max_p} slots active • {completed} completed"
            ))
            .size(14)
            .font(MONO_FONT)
            .color(p.text_muted),
            Space::new().width(Length::Fill),
        ]
        .spacing(12)
        .align_y(Alignment::Center);

        if has_finished {
            header = header.push(
                button(text("Clear Finished").size(14).color(p.text_muted))
                    .padding([4, 8])
                    .style(theme::ghost_button(p))
                    .on_press(Message::ClearFinishedQueue),
            );
        }

        let mut col = column![
            container(Space::new().height(1))
                .width(Length::Fill)
                .style(move |_| theme::divider(p)),
            Space::new().height(6),
            header,
            Space::new().height(2),
            container(Space::new().height(1))
                .width(Length::Fill)
                .style(move |_| theme::divider(p)),
        ]
        .spacing(6)
        .width(Length::Fill);

        if self.queue.is_empty() {
            col = col.push(
                container(
                    text("No downloads in queue yet. Fetched downloads will appear here with live progress.")
                        .size(14)
                        .color(p.text_muted),
                )
                .padding([16, 4])
                .width(Length::Fill),
            );
        } else {
            let mut list = column![].width(Length::Fill);
            for item in self.queue.iter().take(5) {
                list = list.push(self.view_queue_row(p, item, false));
            }
            col = col.push(list);
        }

        col.into()
    }

    fn view_queue_row<'a>(
        &self,
        p: Palette,
        item: &'a QueueItem,
        show_delete_on_completed: bool,
    ) -> Element<'a, Message> {
        let thumb: Element<'a, Message> = if item.is_audio {
            container(icons::waveform(20.0, 18.0, p.text_muted))
                .center_x(Length::Fixed(64.0))
                .center_y(Length::Fixed(40.0))
                .style(move |_| theme::surface_elevated(p, 6.0))
                .into()
        } else if let Some(handle) = &item.thumbnail {
            container(
                image(handle.clone())
                    .width(Length::Fixed(64.0))
                    .height(Length::Fixed(40.0))
                    .content_fit(ContentFit::Cover),
            )
            .clip(true)
            .width(Length::Fixed(64.0))
            .height(Length::Fixed(40.0))
            .style(move |_| theme::surface_elevated(p, 6.0))
            .into()
        } else {
            container(icons::video(18.0, p.text_muted))
                .center_x(Length::Fixed(64.0))
                .center_y(Length::Fixed(40.0))
                .style(move |_| theme::surface_elevated(p, 6.0))
                .into()
        };

        let size_detail = match &item.status {
            QueueStatus::Downloading(prog) => match prog.total_bytes {
                Some(total) => format!(
                    " • {} / {}",
                    format_bytes(prog.downloaded_bytes),
                    format_bytes(total)
                ),
                None if prog.downloaded_bytes > 0 => {
                    format!(" • {}", format_bytes(prog.downloaded_bytes))
                }
                None => String::new(),
            },
            QueueStatus::Paused {
                progress: Some(prog),
            } => match prog.total_bytes {
                Some(total) => format!(
                    " • {} / {}",
                    format_bytes(prog.downloaded_bytes),
                    format_bytes(total)
                ),
                None if prog.downloaded_bytes > 0 => {
                    format!(" • {}", format_bytes(prog.downloaded_bytes))
                }
                None => String::new(),
            },
            QueueStatus::Completed {
                file_size_bytes: Some(sz),
                ..
            } => format!(" • {}", format_bytes(*sz)),
            QueueStatus::Queued
            | QueueStatus::Starting
            | QueueStatus::Paused { progress: None } => item
                .estimated_bytes
                .map(|b| format!(" • ~{}", format_bytes(b)))
                .unwrap_or_default(),
            _ => String::new(),
        };

        let mut info = column![
            text(&item.title)
                .size(15)
                .font(BOLD_FONT)
                .color(p.text_primary),
            text(format!("{}{}", item.format_label, size_detail))
                .size(14)
                .font(MONO_FONT)
                .color(p.text_muted),
        ]
        .spacing(4)
        .width(Length::Fill);

        let (right_section, bottom_bar): (Element<'a, Message>, Element<'a, Message>) =
            match &item.status {
                QueueStatus::Downloading(prog) => {
                    let pct = prog.percent.clamp(0.0, 100.0);
                    let stats = column![
                        text(format!("{} • {:.0}%", format_speed(prog.speed_bps), pct))
                            .size(14)
                            .font(MONO_BOLD_FONT)
                            .color(p.text_primary),
                        text(format!("{} remaining", format_eta(prog.eta_secs)))
                            .size(13)
                            .font(MONO_FONT)
                            .color(p.text_muted),
                    ]
                    .spacing(3)
                    .align_x(Alignment::End);

                    let actions = row![
                        stats,
                        Space::new().width(10),
                        button(icons::pause(17.0, p.text_muted))
                            .padding(6)
                            .style(theme::ghost_button(p))
                            .on_press(Message::PauseQueueItem(item.id)),
                        button(icons::close(17.0, p.text_muted))
                            .padding(6)
                            .style(theme::ghost_button(p))
                            .on_press(Message::CancelQueueItem(item.id)),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center);

                    let bar = progress_bar(0.0..=100.0, pct)
                        .girth(2.0)
                        .style(theme::hairline_progress(p, p.accent))
                        .into();
                    (actions.into(), bar)
                }
                QueueStatus::Starting => {
                    let actions = row![
                        text("Starting...")
                            .size(14)
                            .font(MONO_FONT)
                            .color(p.text_muted),
                        Space::new().width(10),
                        button(icons::pause(17.0, p.text_muted))
                            .padding(6)
                            .style(theme::ghost_button(p))
                            .on_press(Message::PauseQueueItem(item.id)),
                        button(icons::close(17.0, p.text_muted))
                            .padding(6)
                            .style(theme::ghost_button(p))
                            .on_press(Message::CancelQueueItem(item.id)),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center);

                    let bar = progress_bar(0.0..=100.0, 4.0)
                        .girth(2.0)
                        .style(theme::hairline_progress(p, p.accent))
                        .into();
                    (actions.into(), bar)
                }
                QueueStatus::Merging => {
                    let actions = row![
                        text("Merging...").size(14).font(MONO_FONT).color(p.warning),
                        Space::new().width(10),
                        button(icons::close(17.0, p.text_muted))
                            .padding(6)
                            .style(theme::ghost_button(p))
                            .on_press(Message::CancelQueueItem(item.id)),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center);

                    let bar = progress_bar(0.0..=100.0, 100.0)
                        .girth(2.0)
                        .style(theme::hairline_progress(p, p.warning))
                        .into();
                    (actions.into(), bar)
                }
                QueueStatus::Paused { progress } => {
                    let pct = progress.as_ref().map(|pr| pr.percent.clamp(0.0, 100.0));
                    let label = match pct {
                        Some(v) => format!("Paused • {v:.0}%"),
                        None => "Paused".to_string(),
                    };
                    let actions = row![
                        text(label).size(14).font(MONO_FONT).color(p.warning),
                        Space::new().width(10),
                        button(icons::play(17.0, p.text_muted))
                            .padding(6)
                            .style(theme::ghost_button(p))
                            .on_press(Message::ResumeQueueItem(item.id)),
                        button(icons::close(17.0, p.text_muted))
                            .padding(6)
                            .style(theme::ghost_button(p))
                            .on_press(Message::CancelQueueItem(item.id)),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center);

                    let bar: Element<'a, Message> = if let Some(v) = pct {
                        progress_bar(0.0..=100.0, v)
                            .girth(2.0)
                            .style(theme::hairline_progress(p, p.warning))
                            .into()
                    } else {
                        container(Space::new().height(1))
                            .width(Length::Fill)
                            .style(move |_| theme::divider(p))
                            .into()
                    };
                    (actions.into(), bar)
                }
                QueueStatus::Queued => {
                    let actions = row![
                        text("Queued").size(14).font(MONO_FONT).color(p.text_muted),
                        Space::new().width(10),
                        button(icons::play(17.0, p.text_muted))
                            .padding(6)
                            .style(theme::ghost_button(p))
                            .on_press(Message::ResumeQueueItem(item.id)),
                        button(icons::close(17.0, p.text_muted))
                            .padding(6)
                            .style(theme::ghost_button(p))
                            .on_press(Message::CancelQueueItem(item.id)),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center);

                    let line = container(Space::new().height(1))
                        .width(Length::Fill)
                        .style(move |_| theme::divider(p))
                        .into();
                    (actions.into(), line)
                }
                QueueStatus::Completed { file_path, .. } => {
                    let mut actions = row![
                        row![
                            container(Space::new().width(6).height(6))
                                .style(move |_| theme::dot(p.success)),
                            text("Completed").size(14).font(MONO_FONT).color(p.success),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                        Space::new().width(10),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center);

                    if let Some(fp) = file_path {
                        actions = actions.push(
                            button(icons::external(17.0, p.text_muted))
                                .padding(6)
                                .style(theme::ghost_button(p))
                                .on_press(Message::OpenPathPressed(fp.clone())),
                        );
                    }
                    actions = actions.push(
                        button(icons::folder(17.0, p.text_muted))
                            .padding(6)
                            .style(theme::ghost_button(p))
                            .on_press(Message::OpenPathPressed(item.options.output_dir.clone())),
                    );
                    if show_delete_on_completed {
                        actions = actions.push(
                            button(icons::trash(17.0, p.text_muted))
                                .padding(6)
                                .style(theme::ghost_button(p))
                                .on_press(Message::RemoveQueueItem(item.id)),
                        );
                    }

                    let line = container(Space::new().height(1))
                        .width(Length::Fill)
                        .style(move |_| theme::divider(p))
                        .into();
                    (actions.into(), line)
                }
                QueueStatus::Cancelled => {
                    let actions = row![
                        text("Cancelled").size(14).font(MONO_FONT).color(p.warning),
                        Space::new().width(10),
                        button(icons::retry(17.0, p.text_muted))
                            .padding(6)
                            .style(theme::ghost_button(p))
                            .on_press(Message::RetryQueueItem(item.id)),
                        button(icons::trash(17.0, p.text_muted))
                            .padding(6)
                            .style(theme::ghost_button(p))
                            .on_press(Message::RemoveQueueItem(item.id)),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center);

                    let line = container(Space::new().height(1))
                        .width(Length::Fill)
                        .style(move |_| theme::divider(p))
                        .into();
                    (actions.into(), line)
                }
                QueueStatus::Failed(err) => {
                    let first_line = err.lines().next().unwrap_or("Download failed.");
                    info = info.push(text(first_line).size(13).color(p.danger));

                    let actions = row![
                        text("Failed").size(14).font(MONO_FONT).color(p.danger),
                        Space::new().width(10),
                        button(icons::retry(17.0, p.text_muted))
                            .padding(6)
                            .style(theme::ghost_button(p))
                            .on_press(Message::RetryQueueItem(item.id)),
                        button(icons::trash(17.0, p.text_muted))
                            .padding(6)
                            .style(theme::ghost_button(p))
                            .on_press(Message::RemoveQueueItem(item.id)),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center);

                    let line = container(Space::new().height(1))
                        .width(Length::Fill)
                        .style(move |_| theme::divider(p))
                        .into();
                    (actions.into(), line)
                }
            };

        column![
            container(
                row![thumb, info, right_section]
                    .spacing(14)
                    .align_y(Alignment::Center),
            )
            .padding([12, 4])
            .width(Length::Fill),
            bottom_bar,
        ]
        .width(Length::Fill)
        .into()
    }

    fn view_queue_page(&self, p: Palette, m: LayoutMetrics) -> Element<'_, Message> {
        let active = self.active_download_count();
        let max_p = self.settings.max_concurrent_downloads;
        let has_finished = self.queue.iter().any(|q| q.status.is_finished());
        let has_pausable = self
            .queue
            .iter()
            .any(|q| q.status.is_active() || matches!(q.status, QueueStatus::Queued));
        let has_paused = self.queue.iter().any(|q| q.status.is_paused());

        let mut header_actions = row![].spacing(8).align_y(Alignment::Center);
        if has_pausable {
            header_actions = header_actions.push(
                button(
                    row![
                        icons::pause(15.0, p.text_primary),
                        text("Pause All").size(14).font(BOLD_FONT),
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center),
                )
                .padding([8, 12])
                .style(theme::subtle_button(p))
                .on_press(Message::PauseAllQueue),
            );
        } else if has_paused {
            header_actions = header_actions.push(
                button(
                    row![
                        icons::play(15.0, p.text_primary),
                        text("Resume All").size(14).font(BOLD_FONT),
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center),
                )
                .padding([8, 12])
                .style(theme::subtle_button(p))
                .on_press(Message::ResumeAllQueue),
            );
        }

        let clear_btn = button(text("Clear Finished").size(14))
            .padding([8, 12])
            .style(theme::outline_button(p));
        let clear_btn: Element<'_, Message> = if has_finished {
            clear_btn.on_press(Message::ClearFinishedQueue).into()
        } else {
            clear_btn.into()
        };
        header_actions = header_actions.push(clear_btn);

        let header = row![
            column![
                text("Download Queue")
                    .size(24)
                    .font(BOLD_FONT)
                    .color(p.text_primary),
                text(format!(
                    "{active} of {max_p} parallel slots active • {} total",
                    self.queue.len()
                ))
                .size(14)
                .font(MONO_FONT)
                .color(p.text_muted),
            ]
            .spacing(4)
            .width(Length::Fill),
            header_actions,
        ]
        .spacing(12)
        .align_y(Alignment::Center);

        let mut col = column![header, self.view_banners(p)]
            .spacing(16)
            .padding(Padding {
                top: 24.0,
                right: f32::from(m.page_padding),
                bottom: 28.0,
                left: f32::from(m.page_padding),
            })
            .width(Length::Fixed(m.content_max_width));

        if self.queue.is_empty() {
            col = col.push(
                container(
                    text("Queue is empty. Fetch a URL in the Download tab to add items.")
                        .size(15)
                        .color(p.text_muted),
                )
                .padding(24)
                .width(Length::Fill)
                .style(move |_| theme::card(p, 10.0)),
            );
        } else {
            let mut list = column![
                container(Space::new().height(1))
                    .width(Length::Fill)
                    .style(move |_| theme::divider(p)),
            ]
            .width(Length::Fill);

            for item in &self.queue {
                list = list.push(self.view_queue_row(p, item, true));
            }
            col = col.push(list);
        }

        // Footer bar (matching mockup 1)
        let speed_text = match self.total_active_speed_bps() {
            Some(bps) => format_speed(Some(bps)),
            None => "0 B/s".to_string(),
        };
        let rate_text = match validate_rate_limit(&self.settings.rate_limit) {
            Ok(Some(v)) => v,
            _ => "Unlimited".to_string(),
        };

        let footer = row![
            text(format!(
                "Total speed: {speed_text} • Rate limit: {rate_text}"
            ))
            .size(14)
            .font(MONO_FONT)
            .color(p.text_muted),
            Space::new().width(Length::Fill),
            text(
                self.settings
                    .default_output_dir
                    .to_string_lossy()
                    .into_owned()
            )
            .size(14)
            .font(MONO_FONT)
            .color(p.text_muted),
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .width(Length::Fill);

        col = col.push(footer);

        scrollable(container(col).width(Length::Fill).center_x(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_history_page(&self, p: Palette, m: LayoutMetrics) -> Element<'_, Message> {
        let total_bytes: u64 = self.history.iter().filter_map(|h| h.file_size_bytes).sum();
        let subtitle = if total_bytes > 0 {
            format!(
                "{} completed downloads • {} total",
                self.history.len(),
                format_bytes(total_bytes)
            )
        } else {
            format!("{} completed downloads", self.history.len())
        };

        let search_box = container(
            row![
                icons::search(16.0, p.text_muted),
                text_input("Filter history...", &self.history_filter)
                    .on_input(Message::HistoryFilterChanged)
                    .padding([6, 4])
                    .size(14)
                    .width(Length::Fill)
                    .style(theme::borderless_input(p)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([2, 10])
        .width(Length::Fixed(230.0))
        .style(move |_| theme::card(p, 7.0));

        let clear_btn = button(text("Clear History").size(14))
            .padding([8, 12])
            .style(theme::subtle_button(p));
        let clear_btn: Element<'_, Message> = if self.history.is_empty() {
            clear_btn.into()
        } else {
            clear_btn.on_press(Message::ClearHistory).into()
        };

        let right_tools = row![search_box, clear_btn]
            .spacing(8)
            .align_y(Alignment::Center);

        let header: Element<'_, Message> = if m.compact_settings {
            column![
                column![
                    text("Download History")
                        .size(24)
                        .font(BOLD_FONT)
                        .color(p.text_primary),
                    text(subtitle).size(14).font(MONO_FONT).color(p.text_muted),
                ]
                .spacing(4),
                right_tools,
            ]
            .spacing(12)
            .into()
        } else {
            row![
                column![
                    text("Download History")
                        .size(24)
                        .font(BOLD_FONT)
                        .color(p.text_primary),
                    text(subtitle).size(14).font(MONO_FONT).color(p.text_muted),
                ]
                .spacing(4)
                .width(Length::Fill),
                right_tools,
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .into()
        };

        let mut col = column![header, self.view_banners(p)]
            .spacing(16)
            .padding(Padding {
                top: 24.0,
                right: f32::from(m.page_padding),
                bottom: 28.0,
                left: f32::from(m.page_padding),
            })
            .width(Length::Fixed(m.content_max_width));

        let filtered = self.filtered_history();
        let now = now_unix_secs();

        if self.history.is_empty() {
            col = col.push(
                container(
                    text("No completed downloads yet.")
                        .size(15)
                        .color(p.text_muted),
                )
                .padding(24)
                .width(Length::Fill)
                .style(move |_| theme::card(p, 10.0)),
            );
        } else if filtered.is_empty() {
            col = col.push(
                container(
                    text(format!(
                        "No history entries match \"{}\".",
                        self.history_filter.trim()
                    ))
                    .size(15)
                    .color(p.text_muted),
                )
                .padding(24)
                .width(Length::Fill)
                .style(move |_| theme::card(p, 10.0)),
            );
        } else {
            let mut list = column![
                container(Space::new().height(1))
                    .width(Length::Fill)
                    .style(move |_| theme::divider(p)),
            ]
            .width(Length::Fill);

            for entry in filtered {
                let thumb: Element<'_, Message> = if entry.is_audio {
                    container(icons::waveform(20.0, 18.0, p.text_muted))
                        .center_x(Length::Fixed(64.0))
                        .center_y(Length::Fixed(40.0))
                        .style(move |_| theme::surface_elevated(p, 6.0))
                        .into()
                } else if let Some(handle) = self.history_thumbnails.get(&entry.id) {
                    container(
                        image(handle.clone())
                            .width(Length::Fixed(64.0))
                            .height(Length::Fixed(40.0))
                            .content_fit(ContentFit::Cover),
                    )
                    .clip(true)
                    .width(Length::Fixed(64.0))
                    .height(Length::Fixed(40.0))
                    .style(move |_| theme::surface_elevated(p, 6.0))
                    .into()
                } else {
                    container(icons::video(18.0, p.text_muted))
                        .center_x(Length::Fixed(64.0))
                        .center_y(Length::Fixed(40.0))
                        .style(move |_| theme::surface_elevated(p, 6.0))
                        .into()
                };

                let size_str = entry
                    .file_size_bytes
                    .map(|s| format!(" • {}", format_bytes(s)))
                    .unwrap_or_default();

                let info = column![
                    text(&entry.title)
                        .size(15)
                        .font(BOLD_FONT)
                        .color(p.text_primary),
                    text(format!(
                        "{} • {}{}",
                        entry.channel, entry.format_label, size_str
                    ))
                    .size(14)
                    .font(MONO_FONT)
                    .color(p.text_muted),
                ]
                .spacing(4)
                .width(Length::Fill);

                let mut actions = row![].spacing(4).align_y(Alignment::Center);
                if let Some(ts) = entry.completed_at_unix {
                    actions = actions.push(
                        text(format_relative_timestamp(ts, now))
                            .size(14)
                            .font(MONO_FONT)
                            .color(p.text_muted),
                    );
                    actions = actions.push(Space::new().width(10));
                }
                if let Some(fp) = &entry.file_path {
                    actions = actions.push(
                        button(icons::external(17.0, p.text_muted))
                            .padding(6)
                            .style(theme::ghost_button(p))
                            .on_press(Message::OpenPathPressed(fp.clone())),
                    );
                }
                actions = actions.push(
                    button(icons::folder(17.0, p.text_muted))
                        .padding(6)
                        .style(theme::ghost_button(p))
                        .on_press(Message::OpenPathPressed(entry.output_dir.clone())),
                );
                actions = actions.push(
                    button(icons::trash(17.0, p.text_muted))
                        .padding(6)
                        .style(theme::ghost_button(p))
                        .on_press(Message::DeleteHistoryItem(entry.id)),
                );

                list = list.push(
                    column![
                        container(
                            row![thumb, info, actions]
                                .spacing(14)
                                .align_y(Alignment::Center),
                        )
                        .padding([12, 4])
                        .width(Length::Fill),
                        container(Space::new().height(1))
                            .width(Length::Fill)
                            .style(move |_| theme::divider(p)),
                    ]
                    .width(Length::Fill),
                );
            }

            col = col.push(list);
        }

        // Footer bar (matching mockup 2)
        let footer = row![
            text("Stored locally • Auto-cleanup disabled")
                .size(14)
                .font(MONO_FONT)
                .color(p.text_muted),
            Space::new().width(Length::Fill),
            text(
                self.settings
                    .default_output_dir
                    .to_string_lossy()
                    .into_owned()
            )
            .size(14)
            .font(MONO_FONT)
            .color(p.text_muted),
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .width(Length::Fill);

        col = col.push(footer);

        scrollable(container(col).width(Length::Fill).center_x(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn settings_section_header<'a>(&self, p: Palette, title: &'a str) -> Element<'a, Message> {
        column![
            text(title).size(17).font(BOLD_FONT).color(p.text_muted),
            container(Space::new().height(1))
                .width(Length::Fill)
                .style(move |_| theme::divider(p)),
        ]
        .spacing(8)
        .width(Length::Fill)
        .into()
    }

    fn view_settings_page(&self, p: Palette, m: LayoutMetrics) -> Element<'_, Message> {
        let header = column![
            text("Settings")
                .size(24)
                .font(BOLD_FONT)
                .color(p.text_primary),
            text("Preferences are saved automatically.")
                .size(15)
                .color(p.text_muted),
        ]
        .spacing(4);

        // GENERAL -> Appearance
        let mut theme_segments = row![].spacing(4);
        for &t in AppTheme::ALL {
            let selected = self.settings.theme == t;
            theme_segments = theme_segments.push(
                button(text(t.to_string()).size(14).font(if selected {
                    BOLD_FONT
                } else {
                    Font::DEFAULT
                }))
                .padding([6, 14])
                .style(theme::segment_button(p, selected))
                .on_press(Message::ThemeSelected(t)),
            );
        }
        let theme_pill = container(theme_segments)
            .padding(3)
            .style(move |_| theme::segment_group(p, 8.0));

        let appearance_row: Element<'_, Message> = if m.compact_settings {
            column![
                column![
                    text("Appearance")
                        .size(16)
                        .font(BOLD_FONT)
                        .color(p.text_primary),
                    text("Switch between Dark and Light themes")
                        .size(14)
                        .color(p.text_muted),
                ]
                .spacing(3),
                theme_pill,
            ]
            .spacing(10)
            .into()
        } else {
            row![
                column![
                    text("Appearance")
                        .size(16)
                        .font(BOLD_FONT)
                        .color(p.text_primary),
                    text("Switch between Dark and Light themes")
                        .size(14)
                        .color(p.text_muted),
                ]
                .spacing(3)
                .width(Length::Fill),
                theme_pill,
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .into()
        };

        // GENERAL -> Desktop Notifications
        let notif_on = self.settings.desktop_notifications;
        let notif_pill = container(
            row![
                button(
                    text("On")
                        .size(14)
                        .font(if notif_on { BOLD_FONT } else { Font::DEFAULT })
                )
                .padding([6, 14])
                .style(theme::segment_button(p, notif_on))
                .on_press(Message::DesktopNotificationsToggled(true)),
                button(text("Off").size(14).font(if !notif_on {
                    BOLD_FONT
                } else {
                    Font::DEFAULT
                }))
                .padding([6, 14])
                .style(theme::segment_button(p, !notif_on))
                .on_press(Message::DesktopNotificationsToggled(false)),
            ]
            .spacing(4),
        )
        .padding(3)
        .style(move |_| theme::segment_group(p, 8.0));

        let notifications_row: Element<'_, Message> = if m.compact_settings {
            column![
                column![
                    text("Desktop Notifications")
                        .size(16)
                        .font(BOLD_FONT)
                        .color(p.text_primary),
                    text("Show a system notification when downloads finish")
                        .size(14)
                        .color(p.text_muted),
                ]
                .spacing(3),
                notif_pill,
            ]
            .spacing(10)
            .into()
        } else {
            row![
                column![
                    text("Desktop Notifications")
                        .size(16)
                        .font(BOLD_FONT)
                        .color(p.text_primary),
                    text("Show a system notification when downloads finish")
                        .size(14)
                        .color(p.text_muted),
                ]
                .spacing(3)
                .width(Length::Fill),
                notif_pill,
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .into()
        };

        // DOWNLOADS -> Default Output Folder
        let folder_block = column![
            row![
                text("Default Output Folder")
                    .size(16)
                    .font(BOLD_FONT)
                    .color(p.text_primary)
                    .width(Length::Fill),
                button(text("Choose Folder").size(14))
                    .padding([6, 12])
                    .style(theme::subtle_button(p))
                    .on_press(Message::PickDefaultFolderPressed),
            ]
            .align_y(Alignment::Center),
            container(
                row![
                    icons::folder(16.0, p.text_muted),
                    text(
                        self.settings
                            .default_output_dir
                            .to_string_lossy()
                            .into_owned()
                    )
                    .size(14)
                    .font(MONO_FONT)
                    .color(p.text_primary),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([10, 12])
            .width(Length::Fill)
            .style(move |_| theme::card(p, 8.0)),
        ]
        .spacing(10)
        .width(Length::Fill);

        // DOWNLOADS -> Max Parallel Downloads
        let mut parallel_segments = row![].spacing(2);
        for n in 1..=5 {
            let selected = self.settings.max_concurrent_downloads == n;
            parallel_segments = parallel_segments.push(
                button(text(n.to_string()).size(14).font(if selected {
                    BOLD_FONT
                } else {
                    Font::DEFAULT
                }))
                .padding([6, 12])
                .style(theme::segment_button(p, selected))
                .on_press(Message::MaxConcurrentSelected(n)),
            );
        }
        let parallel_pill = container(parallel_segments)
            .padding(3)
            .style(move |_| theme::segment_group(p, 8.0));

        let parallel_row: Element<'_, Message> = if m.compact_settings {
            column![
                column![
                    text("Max Parallel Downloads")
                        .size(16)
                        .font(BOLD_FONT)
                        .color(p.text_primary),
                    text("Limit simultaneous downloads running in the queue")
                        .size(14)
                        .color(p.text_muted),
                ]
                .spacing(3),
                parallel_pill,
            ]
            .spacing(10)
            .into()
        } else {
            row![
                column![
                    text("Max Parallel Downloads")
                        .size(16)
                        .font(BOLD_FONT)
                        .color(p.text_primary),
                    text("Limit simultaneous downloads running in the queue")
                        .size(14)
                        .color(p.text_muted),
                ]
                .spacing(3)
                .width(Length::Fill),
                parallel_pill,
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .into()
        };

        // DOWNLOADS -> Rate Limit
        let rate_input = text_input("Unlimited (e.g. 5M)", &self.settings.rate_limit)
            .on_input(Message::RateLimitChanged)
            .padding([8, 12])
            .size(14)
            .font(MONO_FONT)
            .width(Length::Fixed(210.0))
            .style(theme::boxed_input(p));

        let mut rate_info = column![
            text("Download Rate Limit")
                .size(16)
                .font(BOLD_FONT)
                .color(p.text_primary),
            text("Optional cap passed to yt-dlp (-r), leave empty for unlimited")
                .size(14)
                .color(p.text_muted),
        ]
        .spacing(3);
        if let Some(err) = &self.rate_limit_error {
            rate_info = rate_info.push(text(err).size(13).color(p.danger));
        }

        let rate_row: Element<'_, Message> = if m.compact_settings {
            column![rate_info, rate_input].spacing(10).into()
        } else {
            row![rate_info.width(Length::Fill), rate_input]
                .spacing(12)
                .align_y(Alignment::Center)
                .into()
        };

        // ENGINE & UPDATES -> yt-dlp
        let managed_dir = managed_bin_dir();

        let yt_dlp_right: Element<'_, Message> = if self.is_updating_yt_dlp {
            text("Updating...")
                .size(14)
                .font(MONO_FONT)
                .color(p.text_muted)
                .into()
        } else if self.deps.yt_dlp.is_none() {
            button(text("Install yt-dlp").size(14).font(BOLD_FONT))
                .padding([6, 12])
                .style(theme::cta_button(p))
                .on_press(Message::UpdateYtDlpPressed)
                .into()
        } else if self.is_yt_dlp_up_to_date() {
            row![
                container(Space::new().width(6).height(6)).style(move |_| theme::dot(p.success)),
                text("Up to date").size(14).font(MONO_FONT).color(p.success),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into()
        } else {
            let label = match &self.latest_yt_dlp_version {
                Some(v) => format!("Update to {v}"),
                None => "Update".to_string(),
            };
            let b = button(text(label).size(14).font(BOLD_FONT))
                .padding([6, 12])
                .style(theme::subtle_button(p));
            if self.active_download_count() > 0 || self.is_fetching {
                b.into()
            } else {
                b.on_press(Message::UpdateYtDlpPressed).into()
            }
        };

        let yt_dlp_ver_tag =
            self.yt_dlp_version
                .as_deref()
                .unwrap_or(if self.deps.yt_dlp.is_some() {
                    "Installed"
                } else {
                    "Missing"
                });
        let yt_dlp_path_str = self
            .deps
            .yt_dlp
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Not installed — required to fetch & download".to_string());

        let yt_dlp_row = row![
            column![
                row![
                    text("yt-dlp")
                        .size(16)
                        .font(BOLD_FONT)
                        .color(p.text_primary),
                    text(yt_dlp_ver_tag)
                        .size(14)
                        .font(MONO_FONT)
                        .color(p.text_muted),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text(yt_dlp_path_str)
                    .size(14)
                    .font(MONO_FONT)
                    .color(p.text_muted),
            ]
            .spacing(4)
            .width(Length::Fill),
            yt_dlp_right,
        ]
        .spacing(12)
        .align_y(Alignment::Center);

        // ENGINE & UPDATES -> ffmpeg
        let ffmpeg_right: Element<'_, Message> = if self.is_installing_ffmpeg {
            text("Installing...")
                .size(14)
                .font(MONO_FONT)
                .color(p.text_muted)
                .into()
        } else if self.deps.ffmpeg.is_some() {
            row![
                container(Space::new().width(6).height(6)).style(move |_| theme::dot(p.success)),
                text("Installed").size(14).font(MONO_FONT).color(p.success),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into()
        } else {
            let b = button(text("Install ffmpeg").size(14).font(BOLD_FONT))
                .padding([6, 12])
                .style(theme::cta_button(p));
            if self.active_download_count() > 0 {
                b.into()
            } else {
                b.on_press(Message::InstallFfmpegPressed).into()
            }
        };

        let ffmpeg_source = match (&self.deps.ffmpeg, managed_dir.as_deref()) {
            (Some(path), Some(dir)) if path.starts_with(dir) => "Managed binary",
            (Some(_), _) => "System binary",
            (None, _) => "Missing",
        };
        let ffmpeg_path_str = self
            .deps
            .ffmpeg
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Not installed — needed for HD merging & audio".to_string());

        let ffmpeg_row = row![
            column![
                row![
                    text("ffmpeg")
                        .size(16)
                        .font(BOLD_FONT)
                        .color(p.text_primary),
                    text(ffmpeg_source)
                        .size(14)
                        .font(MONO_FONT)
                        .color(p.text_muted),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text(ffmpeg_path_str)
                    .size(14)
                    .font(MONO_FONT)
                    .color(p.text_muted),
            ]
            .spacing(4)
            .width(Length::Fill),
            ffmpeg_right,
        ]
        .spacing(12)
        .align_y(Alignment::Center);

        // ENGINE & UPDATES -> Application Update
        let app_right: Element<'_, Message> = if let Some(ver) = &self.app_updated_version {
            row![
                row![
                    container(Space::new().width(6).height(6))
                        .style(move |_| theme::dot(p.success)),
                    text(format!("v{ver} ready"))
                        .size(14)
                        .font(MONO_FONT)
                        .color(p.success),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                button(text("Restart").size(14).font(BOLD_FONT))
                    .padding([6, 12])
                    .style(theme::cta_button(p))
                    .on_press(Message::RestartAppPressed),
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .into()
        } else if self.is_updating_app {
            text("Updating app...")
                .size(14)
                .font(MONO_FONT)
                .color(p.text_muted)
                .into()
        } else if self.has_app_update() {
            let latest = self.latest_app_version.as_deref().unwrap_or("latest");
            let label = match self.app_update_target {
                UpdateTarget::SelfReplace(_) => format!("Update to v{latest}"),
                UpdateTarget::ManualReleasePage => format!("Download v{latest}"),
            };
            let b = button(text(label).size(14).font(BOLD_FONT))
                .padding([6, 12])
                .style(theme::cta_button(p));
            let btn: Element<'_, Message> = if self.active_download_count() > 0 {
                b.into()
            } else {
                b.on_press(Message::UpdateAppPressed).into()
            };
            btn
        } else {
            let status_el: Element<'_, Message> = if self.is_checking_app_update {
                text("Checking...")
                    .size(14)
                    .font(MONO_FONT)
                    .color(p.text_muted)
                    .into()
            } else if self.latest_app_version.is_some() {
                row![
                    container(Space::new().width(6).height(6))
                        .style(move |_| theme::dot(p.success)),
                    text("Up to date").size(14).font(MONO_FONT).color(p.success),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .into()
            } else {
                Space::new().width(0).into()
            };

            let check_btn = button(text("Check").size(14))
                .padding([6, 12])
                .style(theme::subtle_button(p));
            let check_el: Element<'_, Message> = if self.is_checking_app_update {
                check_btn.into()
            } else {
                check_btn.on_press(Message::CheckAppUpdatePressed).into()
            };

            row![status_el, check_el]
                .spacing(10)
                .align_y(Alignment::Center)
                .into()
        };

        let mut app_info = column![
            text("Application Update")
                .size(16)
                .font(BOLD_FONT)
                .color(p.text_primary),
            text(format!("Installed version: v{CURRENT_VERSION}"))
                .size(14)
                .font(MONO_FONT)
                .color(p.text_muted),
        ]
        .spacing(4);

        if let Some(err) = &self.app_update_error {
            app_info = app_info.push(text(err).size(13).color(p.danger));
            app_info = app_info.push(
                button(text("Open Release Page").size(14))
                    .padding([5, 10])
                    .style(theme::subtle_button(p))
                    .on_press(Message::OpenUrlPressed(RELEASES_PAGE_URL.to_string())),
            );
        }

        let app_row = row![app_info.width(Length::Fill), app_right]
            .spacing(12)
            .align_y(Alignment::Center);

        let hr = || {
            container(Space::new().height(1))
                .width(Length::Fill)
                .style(move |_| theme::divider(p))
        };

        let col = column![
            header,
            self.view_banners(p),
            Space::new().height(4),
            self.settings_section_header(p, "GENERAL"),
            appearance_row,
            hr(),
            notifications_row,
            hr(),
            Space::new().height(8),
            self.settings_section_header(p, "DOWNLOADS"),
            folder_block,
            hr(),
            parallel_row,
            hr(),
            rate_row,
            hr(),
            Space::new().height(8),
            self.settings_section_header(p, "ENGINE & UPDATES"),
            yt_dlp_row,
            hr(),
            ffmpeg_row,
            hr(),
            app_row,
            hr(),
        ]
        .spacing(14)
        .padding(Padding {
            top: 24.0,
            right: f32::from(m.page_padding),
            bottom: 36.0,
            left: f32::from(m.page_padding),
        })
        .width(Length::Fixed(m.settings_max_width));

        scrollable(container(col).width(Length::Fill).center_x(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_meta(title: &str) -> VideoMetadata {
        VideoMetadata {
            title: title.to_string(),
            channel: "CodeCraft Studio".to_string(),
            duration_secs: Some(765),
            thumbnail_url: None,
            available_resolutions: vec![Resolution::P1080, Resolution::P720],
            estimated_video_bytes: vec![(Resolution::P1080, 64_200_000)],
            estimated_audio_bytes: Some(7_400_000),
            has_stereo_audio: true,
            is_playlist_url: false,
        }
    }

    #[test]
    fn invalid_url_sets_validation_error_without_fetching() {
        let mut app = App::test_ready();
        app.url_input = "bukan-url".to_string();
        let _ = app.update(Message::FetchPressed);
        assert!(app.error_message.is_some());
        assert!(!app.is_fetching);
    }

    #[test]
    fn stale_metadata_fetched_is_ignored_after_cancel_fetch() {
        let mut app = App::test_ready();
        app.is_fetching = true;
        app.fetch_job_id = 3;

        let _ = app.update(Message::CancelFetchPressed);
        assert!(!app.is_fetching);

        let _ = app.update(Message::MetadataFetched(3, Ok(sample_meta("Old"))));
        assert!(app.metadata.is_none());
    }

    #[test]
    fn yt_dlp_update_updates_active_binary_and_version() {
        let mut app = App::test_ready();
        app.is_updating_yt_dlp = true;
        app.error_message = Some("old error".to_string());

        let new_path = PathBuf::from("/home/user/.local/share/yt-downloader/bin/yt-dlp");
        let _ = app.update(Message::YtDlpUpdated(Ok((
            new_path.clone(),
            "2026.12.20".to_string(),
        ))));

        assert!(!app.is_updating_yt_dlp);
        assert_eq!(app.deps.yt_dlp, Some(new_path));
        assert_eq!(app.yt_dlp_version.as_deref(), Some("2026.12.20"));
        assert!(app.error_message.is_none());
        assert!(matches!(app.update_status, Some(Ok(_))));
    }

    #[test]
    fn editing_url_hides_previous_metadata_and_options() {
        let mut app = App::test_ready();
        app.url_input = "https://youtu.be/old".to_string();
        app.metadata = Some(sample_meta("Old Video"));

        let _ = app.update(Message::UrlChanged("https://youtu.be/new".to_string()));
        assert!(app.metadata.is_none());
    }

    #[test]
    fn yt_dlp_up_to_date_and_install_state_transitions() {
        let mut app = App::test_ready();
        app.deps.yt_dlp = None;
        app.yt_dlp_version = None;
        app.latest_yt_dlp_version = Some("2026.12.20".to_string());
        assert!(!app.is_yt_dlp_up_to_date());

        let new_path = PathBuf::from("/home/user/.local/share/yt-downloader/bin/yt-dlp");
        let _ = app.update(Message::YtDlpUpdated(Ok((
            new_path.clone(),
            "2026.12.20".to_string(),
        ))));
        assert_eq!(app.deps.yt_dlp, Some(new_path));
        assert!(app.is_yt_dlp_up_to_date());

        let _ = app.update(Message::LatestYtDlpVersionLoaded(Some(
            "2026.12.25".to_string(),
        )));
        assert!(!app.is_yt_dlp_up_to_date());
    }

    #[test]
    fn queue_respects_parallel_limit_and_promotes_next_on_cancel() {
        let mut app = App::test_ready();
        app.settings.max_concurrent_downloads = 1;

        app.url_input = "https://youtu.be/one".to_string();
        app.metadata = Some(sample_meta("First"));
        let _ = app.update(Message::DownloadNowPressed);

        app.url_input = "https://youtu.be/two".to_string();
        app.metadata = Some(sample_meta("Second"));
        let _ = app.update(Message::DownloadNowPressed);

        assert_eq!(app.queue.len(), 2);
        assert_eq!(app.active_download_count(), 1);
        let first_id = app.queue.iter().find(|q| q.title == "First").unwrap().id;
        let second_id = app.queue.iter().find(|q| q.title == "Second").unwrap().id;
        assert!(
            app.queue
                .iter()
                .find(|q| q.id == first_id)
                .unwrap()
                .status
                .is_active()
        );
        assert!(matches!(
            app.queue.iter().find(|q| q.id == second_id).unwrap().status,
            QueueStatus::Queued
        ));

        let _ = app.update(Message::CancelQueueItem(first_id));
        assert!(matches!(
            app.queue.iter().find(|q| q.id == first_id).unwrap().status,
            QueueStatus::Cancelled
        ));
        assert!(
            app.queue
                .iter()
                .find(|q| q.id == second_id)
                .unwrap()
                .status
                .is_active()
        );
    }

    #[test]
    fn pause_and_resume_queue_items_and_pause_all() {
        let mut app = App::test_ready();
        app.settings.max_concurrent_downloads = 1;

        app.url_input = "https://youtu.be/one".to_string();
        app.metadata = Some(sample_meta("First"));
        let _ = app.update(Message::DownloadNowPressed);

        app.url_input = "https://youtu.be/two".to_string();
        app.metadata = Some(sample_meta("Second"));
        let _ = app.update(Message::DownloadNowPressed);

        let first_id = app.queue.iter().find(|q| q.title == "First").unwrap().id;
        let second_id = app.queue.iter().find(|q| q.title == "Second").unwrap().id;

        // Pausing the active item frees its slot so Second starts
        let _ = app.update(Message::PauseQueueItem(first_id));
        assert!(
            app.queue
                .iter()
                .find(|q| q.id == first_id)
                .unwrap()
                .status
                .is_paused()
        );
        assert!(
            app.queue
                .iter()
                .find(|q| q.id == second_id)
                .unwrap()
                .status
                .is_active()
        );

        // Pause All pauses every remaining active/queued item
        let _ = app.update(Message::PauseAllQueue);
        assert_eq!(app.active_download_count(), 0);
        assert!(app.queue.iter().all(|q| q.status.is_paused()));

        // Resume All starts up to max_concurrent_downloads
        let _ = app.update(Message::ResumeAllQueue);
        assert_eq!(app.active_download_count(), 1);
    }

    #[test]
    fn completed_download_records_history_and_filters_by_query() {
        let mut app = App::test_ready();
        app.url_input = "https://youtu.be/abc".to_string();
        app.metadata = Some(sample_meta("Rust Async Deep Dive"));
        let _ = app.update(Message::DownloadNowPressed);

        let id = app.queue[0].id;
        let _ = app.update(Message::QueueDownloadEvent(
            id,
            DownloadEvent::Completed {
                file_path: Some(PathBuf::from("/tmp/Rust Async Deep Dive.mp4")),
                file_size_bytes: Some(8_400_000),
            },
        ));

        assert_eq!(app.history.len(), 1);
        assert_eq!(app.history[0].title, "Rust Async Deep Dive");
        assert!(app.history[0].completed_at_unix.is_some());

        let _ = app.update(Message::HistoryFilterChanged("async".to_string()));
        assert_eq!(app.filtered_history().len(), 1);

        let _ = app.update(Message::HistoryFilterChanged("nonexistent".to_string()));
        assert!(app.filtered_history().is_empty());

        // Late progress event after completion is ignored
        let _ = app.update(Message::QueueDownloadEvent(
            id,
            DownloadEvent::Progress(DownloadProgress {
                downloaded_bytes: 100,
                total_bytes: Some(1000),
                percent: 10.0,
                speed_bps: None,
                eta_secs: None,
            }),
        ));
        assert!(matches!(app.queue[0].status, QueueStatus::Completed { .. }));
    }

    #[test]
    fn responsive_layout_metrics_preserve_16_9_and_adapt_breakpoints() {
        let compact = LayoutMetrics::from_window_width(640.0);
        assert!(!compact.split_download_hero);
        assert!(compact.compact_header);
        assert!(((compact.thumb_width / compact.thumb_height) - (16.0 / 9.0)).abs() < 0.02);

        let standard = LayoutMetrics::from_window_width(1060.0);
        assert!(standard.split_download_hero);
        assert!(!standard.compact_header);
        assert_eq!(standard.content_max_width, 1040.0);
        assert_eq!(standard.settings_max_width, 720.0);
        assert!(((standard.thumb_width / standard.thumb_height) - (16.0 / 9.0)).abs() < 0.02);

        let fullscreen = LayoutMetrics::from_window_width(1920.0);
        assert!(fullscreen.split_download_hero);
        assert_eq!(fullscreen.content_max_width, 1040.0);
        assert_eq!(fullscreen.settings_max_width, 720.0);
        assert!(((fullscreen.thumb_width / fullscreen.thumb_height) - (16.0 / 9.0)).abs() < 0.02);
    }

    #[test]
    fn loads_embedded_window_icon() {
        assert!(load_window_icon().is_some());
    }

    #[test]
    fn ffmpeg_install_updates_dependency_and_clears_warning() {
        let mut app = App::test_ready();
        app.deps.ffmpeg = None;
        app.is_installing_ffmpeg = true;
        assert!(app.deps.missing_warning().is_some());

        let path = PathBuf::from("/home/user/.local/share/yt-downloader/bin/ffmpeg");
        let _ = app.update(Message::FfmpegInstalled(Ok(path.clone())));
        assert!(!app.is_installing_ffmpeg);
        assert_eq!(app.deps.ffmpeg, Some(path));
        assert!(app.deps.missing_warning().is_none());
        assert!(matches!(app.ffmpeg_status, Some(Ok(_))));
    }

    #[test]
    fn app_update_state_tracks_newer_version_and_completion() {
        let mut app = App::test_ready();
        assert!(!app.has_app_update());
        assert!(!app.should_show_update_toast());

        let _ = app.update(Message::LatestAppVersionLoaded(Some("9.9.9".to_string())));
        assert!(app.has_app_update());
        assert!(app.should_show_update_toast());

        let _ = app.update(Message::DismissUpdateToast);
        assert!(!app.should_show_update_toast());

        app.is_updating_app = true;
        let _ = app.update(Message::AppUpdated(Ok("9.9.9".to_string())));
        assert!(!app.is_updating_app);
        assert_eq!(app.app_updated_version.as_deref(), Some("9.9.9"));
        assert!(!app.has_app_update());
        assert!(app.should_show_update_toast());
    }

    #[test]
    fn audio_download_requires_ffmpeg_before_enqueueing() {
        let mut app = App::test_ready();
        app.deps.ffmpeg = None;
        app.mode = DownloadMode::AudioOnly;
        app.url_input = "https://youtu.be/abc".to_string();
        app.metadata = Some(sample_meta("Audio Test"));

        let _ = app.update(Message::DownloadNowPressed);
        assert!(app.queue.is_empty());
        assert!(
            app.error_message
                .as_deref()
                .unwrap_or("")
                .contains("ffmpeg")
        );
    }

    #[test]
    fn playlist_picker_toggles_and_enqueues_selected_items_in_order() {
        use crate::metadata::PlaylistEntry;

        let mut app = App::test_ready();
        app.settings.max_concurrent_downloads = 1;
        app.playlist = Some(PlaylistMetadata {
            title: "Rust Series".to_string(),
            channel: "CodeCraft".to_string(),
            entries: vec![
                PlaylistEntry {
                    title: "Part 1".to_string(),
                    channel: "CodeCraft".to_string(),
                    duration_secs: Some(120),
                    thumbnail_url: None,
                    url: "https://www.youtube.com/watch?v=part1".to_string(),
                    selected: true,
                },
                PlaylistEntry {
                    title: "Part 2".to_string(),
                    channel: "CodeCraft".to_string(),
                    duration_secs: Some(180),
                    thumbnail_url: None,
                    url: "https://www.youtube.com/watch?v=part2".to_string(),
                    selected: true,
                },
                PlaylistEntry {
                    title: "Part 3".to_string(),
                    channel: "CodeCraft".to_string(),
                    duration_secs: Some(240),
                    thumbnail_url: None,
                    url: "https://www.youtube.com/watch?v=part3".to_string(),
                    selected: true,
                },
            ],
            truncated: false,
        });

        let _ = app.update(Message::TogglePlaylistItem(1));
        assert!(!app.playlist.as_ref().unwrap().entries[1].selected);

        let _ = app.update(Message::DownloadPlaylistPressed);
        assert_eq!(app.queue.len(), 2);
        assert_eq!(app.active_download_count(), 1);
        // Entry #1 ("Part 1") starts first while "Part 3" stays queued
        assert!(
            app.queue
                .iter()
                .find(|q| q.title == "Part 1")
                .unwrap()
                .status
                .is_active()
        );
        assert!(matches!(
            app.queue
                .iter()
                .find(|q| q.title == "Part 3")
                .unwrap()
                .status,
            QueueStatus::Queued
        ));

        let _ = app.update(Message::SelectAllPlaylist(false));
        assert!(
            app.playlist
                .as_ref()
                .unwrap()
                .entries
                .iter()
                .all(|e| !e.selected)
        );
        let _ = app.update(Message::DesktopNotificationsToggled(false));
        assert!(!app.settings.desktop_notifications);
    }
}
