#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod deps;
mod download;
mod icons;
mod metadata;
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
    AudioFormat, DownloadMode, DownloadOptions, Resolution, VideoContainer, VideoMetadata,
    build_download_args, fetch_metadata, fetch_thumbnail, format_duration,
};
use crate::storage::{
    AppSettings, AppTheme, HistoryEntry, load_history, load_settings, open_path, open_url,
    save_history, save_settings, validate_rate_limit,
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
use iced::{Alignment, Color, ContentFit, Element, Length, Padding, Size, Task, Theme, window};
use std::path::PathBuf;

const APP_ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

const BOLD_FONT: Font = Font {
    weight: Weight::Semibold,
    ..Font::DEFAULT
};

fn load_window_icon() -> Option<window::Icon> {
    window::icon::from_file_data(APP_ICON_PNG, None).ok()
}

fn window_settings() -> window::Settings {
    window::Settings {
        size: Size::new(1040.0, 680.0),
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
    sidebar_width: f32,
    content_max_width: f32,
    split_download_columns: bool,
    stack_format_chips: bool,
    compact_settings: bool,
    thumb_width: f32,
    thumb_height: f32,
    page_padding: u16,
}

impl LayoutMetrics {
    fn from_window_width(total_width: f32) -> Self {
        let total = total_width.max(480.0);
        let sidebar_width = if total < 900.0 {
            172.0
        } else if total > 1360.0 {
            216.0
        } else {
            196.0
        };

        let main_width = (total - sidebar_width).max(300.0);
        let split_download_columns = total >= 900.0;
        let content_max_width = if total > 1360.0 { 1240.0 } else { main_width };
        let page_padding: u16 = if total < 900.0 {
            16
        } else if total > 1360.0 {
            28
        } else {
            20
        };

        let pad_x = f32::from(page_padding) * 2.0;
        let left_available = if split_download_columns {
            // Left pane gets 12/(12+9) of the centered workspace
            (content_max_width * (12.0 / 21.0) - pad_x).max(260.0)
        } else {
            (content_max_width - pad_x).max(260.0)
        };

        let thumb_width = left_available.clamp(260.0, 620.0).floor();
        let thumb_height = (thumb_width * 9.0 / 16.0).round();

        Self {
            sidebar_width,
            content_max_width,
            split_download_columns,
            stack_format_chips: left_available < 470.0,
            compact_settings: main_width < 680.0,
            thumb_width,
            thumb_height,
            page_padding,
        }
    }
}

fn main() -> iced::Result {
    iced::application(App::new, App::update, App::view)
        .title("YouTube Downloader")
        .theme(App::theme)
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

    fn is_pending_or_active(&self) -> bool {
        matches!(self, Self::Queued) || self.is_active()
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
    thumbnail: Option<image::Handle>,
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
    is_updating_app: bool,
    app_updated_version: Option<String>,
    app_update_error: Option<String>,

    url_input: String,
    is_fetching: bool,
    fetch_job_id: u64,
    fetch_handle: Option<Handle>,
    metadata: Option<VideoMetadata>,
    thumbnail: Option<image::Handle>,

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
    LatestAppVersionLoaded(Option<String>),
    UpdateAppPressed,
    AppUpdated(Result<String, String>),
    RestartAppPressed,
    OpenUrlPressed(String),

    UrlChanged(String),
    PasteClipboardPressed,
    ClipboardLoaded(Option<String>),
    FetchPressed,
    CancelFetchPressed,
    MetadataFetched(u64, Result<VideoMetadata, String>),
    ThumbnailLoaded(u64, Option<Vec<u8>>),

    ModeSelected(DownloadMode),
    VideoContainerSelected(VideoContainer),
    AudioFormatSelected(AudioFormat),
    ResolutionSelected(Resolution),
    PickOutputFolderPressed,
    OutputFolderPicked(Option<PathBuf>),
    DownloadNowPressed,

    QueueDownloadEvent(u64, DownloadEvent),
    CancelQueueItem(u64),
    RetryQueueItem(u64),
    RemoveQueueItem(u64),
    ClearFinishedQueue,

    OpenPathPressed(PathBuf),
    DeleteHistoryItem(u64),
    ClearHistory,

    ThemeSelected(AppTheme),
    PickDefaultFolderPressed,
    DefaultFolderPicked(Option<PathBuf>),
    MaxConcurrentSelected(usize),
    RateLimitChanged(String),
}

impl App {
    fn new() -> (Self, Task<Message>) {
        cleanup_old_windows_binary();
        let settings = load_settings();
        let history = load_history();
        let next_item_id = history.iter().map(|h| h.id).max().unwrap_or(0) + 1;
        let output_dir = settings.default_output_dir.clone();

        let app = Self {
            active_tab: ActiveTab::Download,
            settings,
            rate_limit_error: None,
            history,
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
            is_updating_app: false,
            app_updated_version: None,
            app_update_error: None,
            url_input: String::new(),
            is_fetching: false,
            fetch_job_id: 0,
            fetch_handle: None,
            metadata: None,
            thumbnail: None,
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
            max_concurrent_downloads: 2,
            rate_limit: String::new(),
        };
        Self {
            active_tab: ActiveTab::Download,
            output_dir: settings.default_output_dir.clone(),
            settings,
            rate_limit_error: None,
            history: Vec::new(),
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
            is_updating_app: false,
            app_updated_version: None,
            app_update_error: None,
            url_input: String::new(),
            is_fetching: false,
            fetch_job_id: 0,
            fetch_handle: None,
            metadata: None,
            thumbnail: None,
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

    fn active_download_count(&self) -> usize {
        self.queue.iter().filter(|q| q.status.is_active()).count()
    }

    fn pending_or_active_count(&self) -> usize {
        self.queue
            .iter()
            .filter(|q| q.status.is_pending_or_active())
            .count()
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
            Message::LatestAppVersionLoaded(ver) => {
                if ver.is_some() {
                    self.latest_app_version = ver;
                }
                Task::none()
            }
            Message::UpdateAppPressed => {
                if self.is_updating_app || self.active_download_count() > 0 {
                    return Task::none();
                }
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
            Message::OpenUrlPressed(url) => {
                if let Err(err) = open_url(&url) {
                    self.action_notice = Some(err);
                }
                Task::none()
            }
            Message::UrlChanged(value) => {
                if value != self.url_input {
                    self.metadata = None;
                    self.thumbnail = None;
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
                            self.thumbnail = None;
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
                self.thumbnail = None;

                self.fetch_job_id += 1;
                let job_id = self.fetch_job_id;

                let (task, handle) = Task::perform(fetch_metadata(yt_dlp, validated), move |res| {
                    Message::MetadataFetched(job_id, res)
                })
                .abortable();
                self.fetch_handle = Some(handle.abort_on_drop());
                task
            }
            Message::CancelFetchPressed => {
                self.fetch_job_id += 1;
                self.fetch_handle = None;
                self.is_fetching = false;
                Task::none()
            }
            Message::MetadataFetched(job_id, result) => {
                if job_id != self.fetch_job_id {
                    return Task::none();
                }

                self.is_fetching = false;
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
            Message::ThumbnailLoaded(job_id, bytes) => {
                if job_id == self.fetch_job_id {
                    self.thumbnail = bytes.map(image::Handle::from_bytes);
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
                        thumbnail: self.thumbnail.clone(),
                        is_audio: matches!(self.mode, DownloadMode::AudioOnly),
                        options,
                        status: QueueStatus::Queued,
                        handle: None,
                    },
                );

                self.error_message = None;
                self.start_pending_downloads()
            }
            Message::QueueDownloadEvent(item_id, event) => {
                let mut completed_entry: Option<HistoryEntry> = None;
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
                            completed_entry = Some(HistoryEntry {
                                id: item.id,
                                title: item.title.clone(),
                                channel: item.channel.clone(),
                                url: item.url.clone(),
                                format_label: item.format_label.clone(),
                                output_dir: item.options.output_dir.clone(),
                                file_path,
                                file_size_bytes,
                                is_audio: item.is_audio,
                            });
                        }
                        DownloadEvent::Failed(err) => {
                            item.status = QueueStatus::Failed(err);
                            item.handle = None;
                            slot_freed = true;
                        }
                    }
                }

                if let Some(entry) = completed_entry {
                    self.history.insert(0, entry);
                    self.persist_history();
                }

                if slot_freed {
                    self.start_pending_downloads()
                } else {
                    Task::none()
                }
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
            Message::OpenPathPressed(path) => {
                match open_path(&path) {
                    Ok(()) => self.action_notice = None,
                    Err(err) => self.action_notice = Some(err),
                }
                Task::none()
            }
            Message::DeleteHistoryItem(id) => {
                self.history.retain(|h| h.id != id);
                self.persist_history();
                Task::none()
            }
            Message::ClearHistory => {
                self.history.clear();
                self.persist_history();
                Task::none()
            }
            Message::ThemeSelected(theme) => {
                self.settings.theme = theme;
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
                        }
                        dialog.pick_folder().await.map(|h| h.path().to_path_buf())
                    },
                    Message::DefaultFolderPicked,
                )
            }
            Message::DefaultFolderPicked(picked) => {
                if let Some(dir) = picked {
                    self.settings.default_output_dir = dir.clone();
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

    fn view(&self) -> Element<'_, Message> {
        let p = theme::palette(self.settings.theme);

        container(responsive(move |size: Size| {
            let m = LayoutMetrics::from_window_width(size.width);
            let sidebar = self.view_sidebar(p, m);

            let main_body: Element<'_, Message> = match self.active_tab {
                ActiveTab::Download => self.view_download_page(p, m),
                ActiveTab::Queue => self.view_queue_page(p, m),
                ActiveTab::History => self.view_history_page(p, m),
                ActiveTab::Settings => self.view_settings_page(p, m),
            };

            row![sidebar, main_body]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        }))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| theme::root_bg(p))
        .into()
    }

    fn view_sidebar(&self, p: Palette, m: LayoutMetrics) -> Element<'_, Message> {
        let brand = column![
            icons::brand_logo(40.0),
            text("YT-DLP / RUST")
                .size(11)
                .color(p.text_muted)
                .font(BOLD_FONT),
        ]
        .spacing(8)
        .align_x(Alignment::Center)
        .width(Length::Fill);

        let queue_count = self.pending_or_active_count();
        let history_count = self.history.len();

        let nav = column![
            self.nav_item(
                p,
                ActiveTab::Download,
                "Download",
                icons::download(
                    16.0,
                    if self.active_tab == ActiveTab::Download {
                        p.text_primary
                    } else {
                        p.text_muted
                    }
                ),
                None,
                true,
            ),
            self.nav_item(
                p,
                ActiveTab::Queue,
                "Queue",
                icons::queue(
                    16.0,
                    if self.active_tab == ActiveTab::Queue {
                        p.text_primary
                    } else {
                        p.text_muted
                    }
                ),
                (queue_count > 0).then_some(queue_count),
                false,
            ),
            self.nav_item(
                p,
                ActiveTab::History,
                "History",
                icons::history(
                    16.0,
                    if self.active_tab == ActiveTab::History {
                        p.text_primary
                    } else {
                        p.text_muted
                    }
                ),
                (history_count > 0).then_some(history_count),
                false,
            ),
            self.nav_item(
                p,
                ActiveTab::Settings,
                "Settings",
                icons::settings(
                    16.0,
                    if self.active_tab == ActiveTab::Settings {
                        p.text_primary
                    } else {
                        p.text_muted
                    }
                ),
                None,
                self.has_app_update() || self.app_updated_version.is_some(),
            ),
        ]
        .spacing(6)
        .width(Length::Fill);

        let inner = column![
            Space::new().height(10),
            brand,
            Space::new().height(22),
            nav,
            Space::new().height(Length::Fill),
        ]
        .padding(Padding::from([16, 14]))
        .width(Length::Fixed(m.sidebar_width))
        .height(Length::Fill);

        container(inner)
            .width(Length::Fixed(m.sidebar_width))
            .height(Length::Fill)
            .style(move |_| theme::sidebar(p))
            .into()
    }

    fn nav_item<'a>(
        &self,
        p: Palette,
        tab: ActiveTab,
        label: &'a str,
        icon: iced::widget::svg::Svg<'a>,
        badge: Option<usize>,
        show_active_dot: bool,
    ) -> Element<'a, Message> {
        let active = self.active_tab == tab;
        let mut r = row![
            icon,
            text(label)
                .size(14)
                .color(if active { p.text_primary } else { p.text_muted }),
            Space::new().width(Length::Fill),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        if let Some(count) = badge {
            r = r.push(
                container(text(count.to_string()).size(11).color(p.text_muted))
                    .padding([2, 7])
                    .style(move |_| theme::badge_pill(p)),
            );
        } else if (active && show_active_dot) || (tab == ActiveTab::Settings && show_active_dot) {
            r = r.push(
                container(Space::new().width(7).height(7)).style(move |_| theme::dot(p.accent)),
            );
        }

        button(r)
            .padding([10, 12])
            .width(Length::Fill)
            .style(theme::nav_button(p, active))
            .on_press(Message::TabSelected(tab))
            .into()
    }

    fn view_top_url_bar(&self, p: Palette, m: LayoutMetrics) -> Element<'_, Message> {
        let input_box = container(
            row![
                icons::link(16.0, p.text_muted),
                text_input("Paste a YouTube video or playlist URL...", &self.url_input)
                    .on_input(Message::UrlChanged)
                    .on_submit(Message::FetchPressed)
                    .padding([8, 4])
                    .size(14)
                    .width(Length::Fill)
                    .style(theme::borderless_input(p)),
                button(icons::clipboard(16.0, p.text_muted))
                    .padding([6, 8])
                    .style(theme::ghost_button(p))
                    .on_press(Message::PasteClipboardPressed),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .padding([4, 12])
        .width(Length::Fill)
        .style(move |_| theme::card(p, 10.0));

        let action_btn: Element<'_, Message> = if self.is_fetching {
            button(text("Cancel").size(14).font(BOLD_FONT))
                .padding([10, 22])
                .style(theme::cta_button(p))
                .on_press(Message::CancelFetchPressed)
                .into()
        } else {
            let b = button(text("Fetch").size(14).font(BOLD_FONT))
                .padding([10, 24])
                .style(theme::fetch_button(p));
            if self.is_updating_yt_dlp {
                b.into()
            } else {
                b.on_press(Message::FetchPressed).into()
            }
        };

        let bar = row![input_box, action_btn]
            .spacing(12)
            .align_y(Alignment::Center)
            .padding(Padding::from([16, m.page_padding]))
            .width(Length::Fixed(m.content_max_width));

        column![
            container(bar).width(Length::Fill).center_x(Length::Fill),
            container(Space::new().height(1))
                .width(Length::Fill)
                .style(move |_| theme::divider(p)),
        ]
        .width(Length::Fill)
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
                    button(text("Installing yt-dlp...").size(12))
                        .padding([6, 10])
                        .style(theme::subtle_button(p))
                } else {
                    let b = button(text("Install yt-dlp").size(12).font(BOLD_FONT))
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
                    button(text("Installing ffmpeg...").size(12))
                        .padding([6, 10])
                        .style(theme::subtle_button(p))
                } else {
                    let b = button(text("Install ffmpeg").size(12).font(BOLD_FONT))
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

            let banner_body = column![text(warning).size(12).color(p.warning), actions].spacing(8);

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
                container(text(msg).size(12).color(color))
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
                container(text(msg).size(12).color(color))
                    .padding([10, 12])
                    .width(Length::Fill)
                    .style(move |_| theme::status_banner(p, color)),
            );
        }

        if let Some(err) = &self.error_message {
            col = col.push(
                container(text(err).size(12).color(p.danger))
                    .padding([10, 12])
                    .width(Length::Fill)
                    .style(move |_| theme::status_banner(p, p.danger)),
            );
        }

        if let Some(notice) = &self.action_notice {
            col = col.push(
                container(text(notice).size(12).color(p.warning))
                    .padding([10, 12])
                    .width(Length::Fill)
                    .style(move |_| theme::status_banner(p, p.warning)),
            );
        }

        col.into()
    }

    fn view_download_page(&self, p: Palette, m: LayoutMetrics) -> Element<'_, Message> {
        let top_bar = self.view_top_url_bar(p, m);
        let left_panel = self.view_download_left(p, m);
        let right_panel = self.view_active_queue_sidebar(p, m);

        let body: Element<'_, Message> = if m.split_download_columns {
            let split = row![
                scrollable(left_panel)
                    .width(Length::FillPortion(12))
                    .height(Length::Fill),
                container(Space::new().width(1))
                    .height(Length::Fill)
                    .style(move |_| theme::divider(p)),
                scrollable(right_panel)
                    .width(Length::FillPortion(9))
                    .height(Length::Fill),
            ]
            .width(Length::Fixed(m.content_max_width))
            .height(Length::Fill);

            container(split)
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .into()
        } else {
            let stacked = column![
                left_panel,
                container(Space::new().height(1))
                    .width(Length::Fill)
                    .style(move |_| theme::divider(p)),
                right_panel,
            ]
            .width(Length::Fill);

            scrollable(stacked)
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        };

        column![top_bar, body]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_download_left(&self, p: Palette, m: LayoutMetrics) -> Element<'_, Message> {
        let mut col = column![self.view_banners(p)]
            .spacing(16)
            .padding(m.page_padding)
            .width(Length::Fill);

        if self.is_fetching {
            col = col.push(
                container(
                    column![
                        text("Fetching video info...")
                            .size(15)
                            .font(BOLD_FONT)
                            .color(p.text_primary),
                        text("Reading metadata and available formats from yt-dlp.")
                            .size(13)
                            .color(p.text_muted),
                    ]
                    .spacing(6),
                )
                .padding(24)
                .width(Length::Fill)
                .style(move |_| theme::card(p, 12.0)),
            );
            return col.into();
        }

        // Options, metadata card, folder picker, and Download Now stay hidden until Fetch succeeds
        let Some(meta) = &self.metadata else {
            col = col.push(
                container(
                    column![
                        icons::download(28.0, p.text_muted),
                        text("Ready to fetch")
                            .size(16)
                            .font(BOLD_FONT)
                            .color(p.text_primary),
                        text("Paste a YouTube link above and click Fetch to choose resolution, format, and output folder.")
                            .size(13)
                            .color(p.text_muted),
                    ]
                    .spacing(8)
                    .align_x(Alignment::Center),
                )
                .padding([42, 24])
                .center_x(Length::Fill)
                .style(move |_| theme::card(p, 12.0)),
            );
            return col.into();
        };

        // Responsive 16:9 Thumbnail with bottom-right duration overlay badge (never crops on fullscreen)
        let duration_badge = container(
            text(format_duration(meta.duration_secs))
                .size(12)
                .font(BOLD_FONT)
                .color(Color::WHITE),
        )
        .padding([3, 8])
        .style(|_| theme::duration_overlay());

        let preview_base: Element<'_, Message> = if let Some(handle) = &self.thumbnail {
            container(
                image(handle.clone())
                    .width(Length::Fixed(m.thumb_width))
                    .height(Length::Fixed(m.thumb_height))
                    .content_fit(ContentFit::Contain),
            )
            .clip(true)
            .center_x(Length::Fixed(m.thumb_width))
            .center_y(Length::Fixed(m.thumb_height))
            .style(move |_| theme::surface_elevated(p, 12.0))
            .into()
        } else {
            container(icons::download(32.0, p.text_muted))
                .center_x(Length::Fixed(m.thumb_width))
                .center_y(Length::Fixed(m.thumb_height))
                .style(move |_| theme::surface_elevated(p, 12.0))
                .into()
        };

        let thumb_with_badge = container(stack![
            preview_base,
            container(duration_badge)
                .width(Length::Fixed(m.thumb_width))
                .height(Length::Fixed(m.thumb_height))
                .align_right(Length::Fixed(m.thumb_width))
                .align_bottom(Length::Fixed(m.thumb_height))
                .padding(10),
        ])
        .width(Length::Fixed(m.thumb_width))
        .height(Length::Fixed(m.thumb_height));

        col = col.push(thumb_with_badge);

        // Title + Channel
        let mut meta_text = column![
            text(&meta.title)
                .size(17)
                .font(BOLD_FONT)
                .color(p.text_primary),
            text(&meta.channel).size(13).color(p.text_muted),
        ]
        .spacing(4);

        if meta.is_playlist_url {
            meta_text = meta_text.push(
                text("Playlist URL detected — downloading active video only (--no-playlist).")
                    .size(12)
                    .color(p.warning),
            );
        }
        col = col.push(meta_text);

        // Segmented mode switch: Video | Audio (no Subtitles tab)
        let mode_switch = container(
            row![
                button(text("Video").size(13).font(BOLD_FONT))
                    .padding([6, 16])
                    .style(theme::segment_button(
                        p,
                        self.mode == DownloadMode::VideoAudio
                    ))
                    .on_press(Message::ModeSelected(DownloadMode::VideoAudio)),
                button(text("Audio").size(13).font(BOLD_FONT))
                    .padding([6, 16])
                    .style(theme::segment_button(
                        p,
                        self.mode == DownloadMode::AudioOnly
                    ))
                    .on_press(Message::ModeSelected(DownloadMode::AudioOnly)),
            ]
            .spacing(4),
        )
        .padding(4)
        .style(move |_| theme::card(p, 10.0));
        col = col.push(mode_switch);

        // Resolution & Format Chips
        let chips_row: Element<'_, Message> = match self.mode {
            DownloadMode::VideoAudio => {
                let mut res_row = row![].spacing(6).align_y(Alignment::Center);
                for &res in &meta.available_resolutions {
                    let selected = self.resolution == res;
                    let label: Element<'_, Message> = if selected {
                        row![
                            container(Space::new().width(6).height(6))
                                .style(move |_| theme::dot(p.accent)),
                            text(res.short_label()).size(12).font(BOLD_FONT),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center)
                        .into()
                    } else {
                        text(res.short_label()).size(12).into()
                    };
                    res_row = res_row.push(
                        button(label)
                            .padding([7, 11])
                            .style(theme::chip_button(p, selected))
                            .on_press(Message::ResolutionSelected(res)),
                    );
                }

                let mut fmt_row = row![].spacing(6).align_y(Alignment::Center);
                for &fmt in VideoContainer::ALL {
                    let selected = self.video_container == fmt;
                    fmt_row = fmt_row.push(
                        button(text(fmt.to_string()).size(12).font(if selected {
                            BOLD_FONT
                        } else {
                            Font::DEFAULT
                        }))
                        .padding([7, 12])
                        .style(theme::chip_button(p, selected))
                        .on_press(Message::VideoContainerSelected(fmt)),
                    );
                }

                if m.stack_format_chips {
                    column![res_row, fmt_row].spacing(8).into()
                } else {
                    row![
                        res_row,
                        container(Space::new().width(1).height(22))
                            .style(move |_| theme::divider(p)),
                        fmt_row,
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center)
                    .into()
                }
            }
            DownloadMode::AudioOnly => {
                let mut fmt_row = row![].spacing(8).align_y(Alignment::Center);
                for &fmt in AudioFormat::ALL {
                    let selected = self.audio_format == fmt;
                    let label: Element<'_, Message> = if selected {
                        row![
                            container(Space::new().width(6).height(6))
                                .style(move |_| theme::dot(p.accent)),
                            text(fmt.to_string()).size(12).font(BOLD_FONT),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center)
                        .into()
                    } else {
                        text(fmt.to_string()).size(12).into()
                    };
                    fmt_row = fmt_row.push(
                        button(label)
                            .padding([7, 14])
                            .style(theme::chip_button(p, selected))
                            .on_press(Message::AudioFormatSelected(fmt)),
                    );
                }
                fmt_row.into()
            }
        };
        col = col.push(chips_row);

        // Compact Output Folder Bar
        let folder_bar = container(
            row![
                icons::folder(16.0, p.text_muted),
                text(self.output_dir.to_string_lossy().into_owned())
                    .size(13)
                    .color(p.text_primary)
                    .width(Length::Fill),
                button(text("Change").size(12).color(p.text_muted))
                    .padding([4, 8])
                    .style(theme::ghost_button(p))
                    .on_press(Message::PickOutputFolderPressed),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .padding([9, 12])
        .width(Length::Fill)
        .style(move |_| theme::card(p, 10.0));
        col = col.push(folder_bar);

        // Full-width coral Download Now CTA
        let cta_content = row![
            icons::download(16.0, Color::WHITE),
            text("Download Now")
                .size(14)
                .font(BOLD_FONT)
                .color(Color::WHITE),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let cta = button(container(cta_content).center_x(Length::Fill))
            .padding([12, 16])
            .width(Length::Fill)
            .style(theme::cta_button(p));

        let cta: Element<'_, Message> = if self.is_updating_yt_dlp {
            cta.into()
        } else {
            cta.on_press(Message::DownloadNowPressed).into()
        };
        col = col.push(cta);

        col.into()
    }

    fn view_active_queue_sidebar(&self, p: Palette, m: LayoutMetrics) -> Element<'_, Message> {
        let count = self.queue.len();
        let count_label = if count == 1 {
            "1 item".to_string()
        } else {
            format!("{count} items")
        };

        let header = row![
            text("ACTIVE QUEUE")
                .size(12)
                .font(BOLD_FONT)
                .color(p.text_muted),
            Space::new().width(Length::Fill),
            text(count_label).size(12).color(p.text_muted),
        ]
        .align_y(Alignment::Center);

        let mut col = column![header]
            .spacing(12)
            .padding(m.page_padding)
            .width(Length::Fill);

        if self.queue.is_empty() {
            col = col.push(
                container(
                    column![
                        text("No downloads in queue")
                            .size(14)
                            .font(BOLD_FONT)
                            .color(p.text_primary),
                        text("Items you download will appear here with live progress and quick folder actions.")
                            .size(12)
                            .color(p.text_muted),
                    ]
                    .spacing(6),
                )
                .padding(18)
                .width(Length::Fill)
                .style(move |_| theme::card(p, 12.0)),
            );
            return col.into();
        }

        for item in &self.queue {
            col = col.push(self.view_queue_card(p, item, false));
        }

        col.into()
    }

    fn view_queue_card<'a>(
        &self,
        p: Palette,
        item: &'a QueueItem,
        show_extra_controls: bool,
    ) -> Element<'a, Message> {
        let thumb: Element<'a, Message> = if item.is_audio {
            container(icons::waveform(42.0, 28.0, p.text_muted))
                .center_x(Length::Fixed(72.0))
                .center_y(Length::Fixed(52.0))
                .style(move |_| theme::surface_elevated(p, 8.0))
                .into()
        } else if let Some(handle) = &item.thumbnail {
            container(
                image(handle.clone())
                    .width(Length::Fixed(72.0))
                    .height(Length::Fixed(52.0))
                    .content_fit(ContentFit::Cover),
            )
            .clip(true)
            .width(Length::Fixed(72.0))
            .height(Length::Fixed(52.0))
            .style(move |_| theme::surface_elevated(p, 8.0))
            .into()
        } else {
            container(icons::download(20.0, p.text_muted))
                .center_x(Length::Fixed(72.0))
                .center_y(Length::Fixed(52.0))
                .style(move |_| theme::surface_elevated(p, 8.0))
                .into()
        };

        let mut details = column![
            text(&item.title)
                .size(13)
                .font(BOLD_FONT)
                .color(p.text_primary),
            text(&item.format_label).size(11).color(p.text_muted),
        ]
        .spacing(4)
        .width(Length::Fill);

        let right_action: Element<'a, Message> = match &item.status {
            QueueStatus::Queued => {
                details = details.push(text("Waiting in queue...").size(11).color(p.text_muted));
                button(icons::close_circle(18.0, p.text_muted))
                    .padding(4)
                    .style(theme::ghost_button(p))
                    .on_press(Message::CancelQueueItem(item.id))
                    .into()
            }
            QueueStatus::Starting => {
                details = details.push(
                    progress_bar(0.0..=100.0, 0.0)
                        .girth(5.0)
                        .style(theme::coral_progress(p)),
                );
                details = details.push(text("Starting...").size(11).color(p.text_muted));
                button(icons::close_circle(18.0, p.text_muted))
                    .padding(4)
                    .style(theme::ghost_button(p))
                    .on_press(Message::CancelQueueItem(item.id))
                    .into()
            }
            QueueStatus::Downloading(prog) => {
                details = details.push(
                    progress_bar(0.0..=100.0, prog.percent)
                        .girth(5.0)
                        .style(theme::coral_progress(p)),
                );
                details = details.push(
                    text(format!(
                        "{} • {} left",
                        format_speed(prog.speed_bps),
                        format_eta(prog.eta_secs)
                    ))
                    .size(11)
                    .color(p.text_muted),
                );
                button(icons::close_circle(18.0, p.text_muted))
                    .padding(4)
                    .style(theme::ghost_button(p))
                    .on_press(Message::CancelQueueItem(item.id))
                    .into()
            }
            QueueStatus::Merging => {
                details = details.push(
                    progress_bar(0.0..=100.0, 100.0)
                        .girth(5.0)
                        .style(theme::coral_progress(p)),
                );
                details = details.push(text("Merging with ffmpeg...").size(11).color(p.warning));
                button(icons::close_circle(18.0, p.text_muted))
                    .padding(4)
                    .style(theme::ghost_button(p))
                    .on_press(Message::CancelQueueItem(item.id))
                    .into()
            }
            QueueStatus::Completed {
                file_path,
                file_size_bytes,
            } => {
                let status_str = match file_size_bytes {
                    Some(sz) => format!("Completed • {}", format_bytes(*sz)),
                    None => "Completed".to_string(),
                };
                details = details.push(
                    row![
                        icons::check_circle(14.0, p.success),
                        text(status_str).size(11).color(p.success),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                );

                let open_dir = item.options.output_dir.clone();
                let mut actions = row![
                    button(icons::folder(17.0, p.text_muted))
                        .padding(5)
                        .style(theme::ghost_button(p))
                        .on_press(Message::OpenPathPressed(open_dir)),
                ]
                .spacing(4);

                if show_extra_controls {
                    if let Some(fp) = file_path {
                        actions = actions.push(
                            button(icons::external(16.0, p.text_muted))
                                .padding(5)
                                .style(theme::ghost_button(p))
                                .on_press(Message::OpenPathPressed(fp.clone())),
                        );
                    }
                    actions = actions.push(
                        button(icons::trash(16.0, p.text_muted))
                            .padding(5)
                            .style(theme::ghost_button(p))
                            .on_press(Message::RemoveQueueItem(item.id)),
                    );
                }

                actions.into()
            }
            QueueStatus::Cancelled => {
                details = details.push(text("Cancelled").size(11).color(p.warning));
                row![
                    button(text("Retry").size(11))
                        .padding([4, 8])
                        .style(theme::subtle_button(p))
                        .on_press(Message::RetryQueueItem(item.id)),
                    button(icons::trash(15.0, p.text_muted))
                        .padding(4)
                        .style(theme::ghost_button(p))
                        .on_press(Message::RemoveQueueItem(item.id)),
                ]
                .spacing(4)
                .into()
            }
            QueueStatus::Failed(err) => {
                let first_line = err.lines().next().unwrap_or("Download failed.");
                details = details.push(text(first_line).size(11).color(p.danger));
                row![
                    button(text("Retry").size(11))
                        .padding([4, 8])
                        .style(theme::subtle_button(p))
                        .on_press(Message::RetryQueueItem(item.id)),
                    button(icons::trash(15.0, p.text_muted))
                        .padding(4)
                        .style(theme::ghost_button(p))
                        .on_press(Message::RemoveQueueItem(item.id)),
                ]
                .spacing(4)
                .into()
            }
        };

        container(
            row![thumb, details, right_action]
                .spacing(12)
                .align_y(Alignment::Center),
        )
        .padding(12)
        .width(Length::Fill)
        .style(move |_| theme::card(p, 12.0))
        .into()
    }

    fn view_queue_page(&self, p: Palette, m: LayoutMetrics) -> Element<'_, Message> {
        let active = self.active_download_count();
        let max_p = self.settings.max_concurrent_downloads;
        let has_finished = self.queue.iter().any(|q| q.status.is_finished());

        let mut header = row![
            column![
                text("Download Queue")
                    .size(22)
                    .font(BOLD_FONT)
                    .color(p.text_primary),
                text(format!(
                    "{active} of {max_p} parallel slots active • {} total",
                    self.queue.len()
                ))
                .size(13)
                .color(p.text_muted),
            ]
            .spacing(4)
            .width(Length::Fill),
        ]
        .align_y(Alignment::Center);

        if has_finished {
            header = header.push(
                button(text("Clear Finished").size(12))
                    .padding([8, 12])
                    .style(theme::subtle_button(p))
                    .on_press(Message::ClearFinishedQueue),
            );
        }

        let mut col = column![header, self.view_banners(p)]
            .spacing(14)
            .padding(m.page_padding)
            .width(Length::Fixed(m.content_max_width));

        if self.queue.is_empty() {
            col = col.push(
                container(
                    text("Queue is empty. Fetch a URL in the Download tab to add items.")
                        .size(13)
                        .color(p.text_muted),
                )
                .padding(24)
                .width(Length::Fill)
                .style(move |_| theme::card(p, 12.0)),
            );
        } else {
            for item in &self.queue {
                col = col.push(self.view_queue_card(p, item, true));
            }
        }

        scrollable(container(col).width(Length::Fill).center_x(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_history_page(&self, p: Palette, m: LayoutMetrics) -> Element<'_, Message> {
        let mut header = row![
            column![
                text("Download History")
                    .size(22)
                    .font(BOLD_FONT)
                    .color(p.text_primary),
                text(format!("{} completed downloads", self.history.len()))
                    .size(13)
                    .color(p.text_muted),
            ]
            .spacing(4)
            .width(Length::Fill),
        ]
        .align_y(Alignment::Center);

        if !self.history.is_empty() {
            header = header.push(
                button(text("Clear History").size(12))
                    .padding([8, 12])
                    .style(theme::subtle_button(p))
                    .on_press(Message::ClearHistory),
            );
        }

        let mut col = column![header, self.view_banners(p)]
            .spacing(12)
            .padding(m.page_padding)
            .width(Length::Fixed(m.content_max_width));

        if self.history.is_empty() {
            col = col.push(
                container(
                    text("No completed downloads yet.")
                        .size(13)
                        .color(p.text_muted),
                )
                .padding(24)
                .width(Length::Fill)
                .style(move |_| theme::card(p, 12.0)),
            );
        } else {
            for entry in &self.history {
                let icon_box = container(if entry.is_audio {
                    icons::waveform(34.0, 22.0, p.text_muted)
                } else {
                    icons::download(18.0, p.accent)
                })
                .center_x(Length::Fixed(52.0))
                .center_y(Length::Fixed(44.0))
                .style(move |_| theme::surface_elevated(p, 8.0));

                let size_str = entry
                    .file_size_bytes
                    .map(|s| format!(" • {}", format_bytes(s)))
                    .unwrap_or_default();

                let info = column![
                    text(&entry.title)
                        .size(14)
                        .font(BOLD_FONT)
                        .color(p.text_primary),
                    text(format!(
                        "{} • {}{}",
                        entry.channel, entry.format_label, size_str
                    ))
                    .size(12)
                    .color(p.text_muted),
                ]
                .spacing(4)
                .width(Length::Fill);

                let mut actions = row![].spacing(6).align_y(Alignment::Center);
                if let Some(fp) = &entry.file_path {
                    actions = actions.push(
                        button(
                            row![icons::external(14.0, p.text_primary), text("Open").size(12)]
                                .spacing(6)
                                .align_y(Alignment::Center),
                        )
                        .padding([6, 10])
                        .style(theme::subtle_button(p))
                        .on_press(Message::OpenPathPressed(fp.clone())),
                    );
                }
                actions = actions.push(
                    button(icons::folder(16.0, p.text_muted))
                        .padding(6)
                        .style(theme::ghost_button(p))
                        .on_press(Message::OpenPathPressed(entry.output_dir.clone())),
                );
                actions = actions.push(
                    button(icons::trash(16.0, p.text_muted))
                        .padding(6)
                        .style(theme::ghost_button(p))
                        .on_press(Message::DeleteHistoryItem(entry.id)),
                );

                col = col.push(
                    container(
                        row![icon_box, info, actions]
                            .spacing(12)
                            .align_y(Alignment::Center),
                    )
                    .padding(12)
                    .width(Length::Fill)
                    .style(move |_| theme::card(p, 12.0)),
                );
            }
        }

        scrollable(container(col).width(Length::Fill).center_x(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_settings_page(&self, p: Palette, m: LayoutMetrics) -> Element<'_, Message> {
        let header = column![
            text("Settings")
                .size(22)
                .font(BOLD_FONT)
                .color(p.text_primary),
            text("Preferences are saved automatically.")
                .size(13)
                .color(p.text_muted),
        ]
        .spacing(4);

        // Theme card
        let mut theme_row = row![].spacing(8);
        for &t in AppTheme::ALL {
            let selected = self.settings.theme == t;
            theme_row = theme_row.push(
                button(text(t.to_string()).size(13).font(if selected {
                    BOLD_FONT
                } else {
                    Font::DEFAULT
                }))
                .padding([8, 18])
                .style(theme::chip_button(p, selected))
                .on_press(Message::ThemeSelected(t)),
            );
        }

        let theme_info = column![
            text("Appearance")
                .size(14)
                .font(BOLD_FONT)
                .color(p.text_primary),
            text("Switch between Dark and Light themes.")
                .size(12)
                .color(p.text_muted),
        ]
        .spacing(3);

        let theme_card_body: Element<'_, Message> = if m.compact_settings {
            column![theme_info, theme_row].spacing(10).into()
        } else {
            row![theme_info.width(Length::Fill), theme_row]
                .align_y(Alignment::Center)
                .into()
        };

        let theme_card = container(theme_card_body)
            .padding(16)
            .width(Length::Fill)
            .style(move |_| theme::card(p, 12.0));

        // Default Output Folder card
        let folder_card = container(
            column![
                text("Default Output Folder")
                    .size(14)
                    .font(BOLD_FONT)
                    .color(p.text_primary),
                row![
                    container(
                        text(
                            self.settings
                                .default_output_dir
                                .to_string_lossy()
                                .into_owned()
                        )
                        .size(13)
                        .color(p.text_primary)
                    )
                    .padding([8, 12])
                    .width(Length::Fill)
                    .style(move |_| theme::surface_elevated(p, 8.0)),
                    button(text("Choose Folder").size(13))
                        .padding([8, 14])
                        .style(theme::subtle_button(p))
                        .on_press(Message::PickDefaultFolderPressed),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            ]
            .spacing(10),
        )
        .padding(16)
        .width(Length::Fill)
        .style(move |_| theme::card(p, 12.0));

        // Max Parallel Downloads card
        let mut parallel_row = row![].spacing(8);
        for n in 1..=5 {
            let selected = self.settings.max_concurrent_downloads == n;
            parallel_row = parallel_row.push(
                button(text(n.to_string()).size(13).font(if selected {
                    BOLD_FONT
                } else {
                    Font::DEFAULT
                }))
                .padding([7, 14])
                .style(theme::chip_button(p, selected))
                .on_press(Message::MaxConcurrentSelected(n)),
            );
        }

        let parallel_info = column![
            text("Max Parallel Downloads")
                .size(14)
                .font(BOLD_FONT)
                .color(p.text_primary),
            text("Limit simultaneous downloads running in the queue.")
                .size(12)
                .color(p.text_muted),
        ]
        .spacing(3);

        let parallel_body: Element<'_, Message> = if m.compact_settings {
            column![parallel_info, parallel_row].spacing(10).into()
        } else {
            row![parallel_info.width(Length::Fill), parallel_row]
                .align_y(Alignment::Center)
                .into()
        };

        let parallel_card = container(parallel_body)
            .padding(16)
            .width(Length::Fill)
            .style(move |_| theme::card(p, 12.0));

        // Rate limit card
        let mut rate_col = column![
            text("Download Rate Limit")
                .size(14)
                .font(BOLD_FONT)
                .color(p.text_primary),
            text("Optional cap passed to yt-dlp (-r), e.g. 5M or 500K. Leave empty for unlimited.")
                .size(12)
                .color(p.text_muted),
            text_input("Unlimited (e.g. 5M, 500K)", &self.settings.rate_limit)
                .on_input(Message::RateLimitChanged)
                .padding([8, 12])
                .size(13)
                .width(Length::Fixed(240.0))
                .style(theme::boxed_input(p)),
        ]
        .spacing(8);
        if let Some(err) = &self.rate_limit_error {
            rate_col = rate_col.push(text(err).size(12).color(p.danger));
        }

        let rate_card = container(rate_col)
            .padding(16)
            .width(Length::Fill)
            .style(move |_| theme::card(p, 12.0));

        // Media binary status tiles: yt-dlp & ffmpeg (2 columns on desktop, stacked when compact)
        let managed_dir = managed_bin_dir();

        let yt_dlp_action: Element<'_, Message> = if self.is_updating_yt_dlp {
            button(text("Updating...").size(12))
                .padding([5, 10])
                .style(theme::subtle_button(p))
                .into()
        } else if self.deps.yt_dlp.is_none() {
            button(text("Install yt-dlp").size(12).font(BOLD_FONT))
                .padding([5, 12])
                .style(theme::cta_button(p))
                .on_press(Message::UpdateYtDlpPressed)
                .into()
        } else if self.is_yt_dlp_up_to_date() {
            container(text("Up to date").size(11).color(p.success))
                .padding([4, 10])
                .style(move |_| theme::status_banner(p, p.success))
                .into()
        } else {
            let label = match &self.latest_yt_dlp_version {
                Some(v) => format!("Update to {v}"),
                None => "Update".to_string(),
            };
            let b = button(text(label).size(12).font(BOLD_FONT))
                .padding([5, 12])
                .style(theme::cta_button(p));
            if self.active_download_count() > 0 || self.is_fetching {
                b.into()
            } else {
                b.on_press(Message::UpdateYtDlpPressed).into()
            }
        };

        let yt_dlp_dot = if self.deps.yt_dlp.is_some() {
            p.success
        } else {
            p.warning
        };
        let yt_dlp_sub = match (&self.deps.yt_dlp, &self.yt_dlp_version) {
            (Some(_), Some(ver)) => format!("Version {ver}"),
            (Some(_), None) => "Installed".to_string(),
            (None, _) => "Not installed — required to fetch & download".to_string(),
        };
        let mut yt_dlp_col = column![
            row![
                container(Space::new().width(7).height(7)).style(move |_| theme::dot(yt_dlp_dot)),
                text("yt-dlp")
                    .size(14)
                    .font(BOLD_FONT)
                    .color(p.text_primary),
                Space::new().width(Length::Fill),
                yt_dlp_action,
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            text(yt_dlp_sub).size(12).color(p.text_muted),
        ]
        .spacing(6);

        if let Some(path) = &self.deps.yt_dlp {
            yt_dlp_col = yt_dlp_col.push(
                text(path.to_string_lossy().into_owned())
                    .size(11)
                    .color(p.text_muted),
            );
        }

        let yt_dlp_card = container(yt_dlp_col)
            .padding(16)
            .style(move |_| theme::card(p, 12.0));

        let ffmpeg_action: Element<'_, Message> = if self.is_installing_ffmpeg {
            button(text("Installing...").size(12))
                .padding([5, 10])
                .style(theme::subtle_button(p))
                .into()
        } else if self.deps.ffmpeg.is_some() {
            container(text("Installed").size(11).color(p.success))
                .padding([4, 10])
                .style(move |_| theme::status_banner(p, p.success))
                .into()
        } else {
            let b = button(text("Install ffmpeg").size(12).font(BOLD_FONT))
                .padding([5, 12])
                .style(theme::cta_button(p));
            if self.active_download_count() > 0 {
                b.into()
            } else {
                b.on_press(Message::InstallFfmpegPressed).into()
            }
        };

        let ffmpeg_dot = if self.deps.ffmpeg.is_some() {
            p.success
        } else {
            p.warning
        };
        let ffmpeg_sub = match (&self.deps.ffmpeg, managed_dir.as_deref()) {
            (Some(path), Some(dir)) if path.starts_with(dir) => "Managed binary",
            (Some(_), _) => "System binary",
            (None, _) => "Not installed — needed for HD & audio",
        };
        let mut ffmpeg_col = column![
            row![
                container(Space::new().width(7).height(7)).style(move |_| theme::dot(ffmpeg_dot)),
                text("ffmpeg")
                    .size(14)
                    .font(BOLD_FONT)
                    .color(p.text_primary),
                Space::new().width(Length::Fill),
                ffmpeg_action,
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            text(ffmpeg_sub).size(12).color(p.text_muted),
        ]
        .spacing(6);

        if let Some(path) = &self.deps.ffmpeg {
            ffmpeg_col = ffmpeg_col.push(
                text(path.to_string_lossy().into_owned())
                    .size(11)
                    .color(p.text_muted),
            );
        }

        let ffmpeg_card = container(ffmpeg_col)
            .padding(16)
            .style(move |_| theme::card(p, 12.0));

        let deps_card: Element<'_, Message> = if m.compact_settings {
            column![
                yt_dlp_card.width(Length::Fill),
                ffmpeg_card.width(Length::Fill),
            ]
            .spacing(12)
            .into()
        } else {
            row![
                yt_dlp_card.width(Length::FillPortion(1)),
                ffmpeg_card.width(Length::FillPortion(1)),
            ]
            .spacing(14)
            .into()
        };

        // Application Update card
        let app_update_action: Element<'_, Message> = if let Some(ver) = &self.app_updated_version {
            row![
                text(format!("Updated to v{ver}")).size(12).color(p.success),
                button(text("Restart Now").size(13).font(BOLD_FONT))
                    .padding([8, 14])
                    .style(theme::cta_button(p))
                    .on_press(Message::RestartAppPressed),
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .into()
        } else if self.is_updating_app {
            button(text("Updating app...").size(13))
                .padding([8, 14])
                .style(theme::subtle_button(p))
                .into()
        } else if self.has_app_update() {
            let latest = self.latest_app_version.as_deref().unwrap_or("latest");
            let label = match self.app_update_target {
                UpdateTarget::SelfReplace(_) => format!("Update to v{latest}"),
                UpdateTarget::ManualReleasePage => format!("Download v{latest}"),
            };
            let b = button(text(label).size(13).font(BOLD_FONT))
                .padding([8, 14])
                .style(theme::cta_button(p));
            if self.active_download_count() > 0 {
                b.into()
            } else {
                b.on_press(Message::UpdateAppPressed).into()
            }
        } else if self.latest_app_version.is_some() {
            container(text("Up to date").size(12).color(p.success))
                .padding([6, 12])
                .style(move |_| theme::status_banner(p, p.success))
                .into()
        } else {
            button(text("Releases").size(12))
                .padding([7, 12])
                .style(theme::subtle_button(p))
                .on_press(Message::OpenUrlPressed(RELEASES_PAGE_URL.to_string()))
                .into()
        };

        let mut app_info = column![
            text("Application Update")
                .size(14)
                .font(BOLD_FONT)
                .color(p.text_primary),
            text(format!("Installed version: v{CURRENT_VERSION}"))
                .size(12)
                .color(p.text_muted),
        ]
        .spacing(4);

        if let Some(err) = &self.app_update_error {
            app_info = app_info.push(text(err).size(12).color(p.danger));
            app_info = app_info.push(
                button(text("Open Release Page").size(12))
                    .padding([6, 10])
                    .style(theme::subtle_button(p))
                    .on_press(Message::OpenUrlPressed(RELEASES_PAGE_URL.to_string())),
            );
        }

        let app_update_body: Element<'_, Message> = if m.compact_settings {
            column![app_info, app_update_action].spacing(10).into()
        } else {
            row![app_info.width(Length::Fill), app_update_action]
                .spacing(10)
                .align_y(Alignment::Center)
                .into()
        };

        let app_update_card = container(app_update_body)
            .padding(16)
            .width(Length::Fill)
            .style(move |_| theme::card(p, 12.0));

        let col = column![
            header,
            self.view_banners(p),
            theme_card,
            folder_card,
            parallel_card,
            rate_card,
            deps_card,
            app_update_card,
        ]
        .spacing(14)
        .padding(m.page_padding)
        .width(Length::Fixed(m.content_max_width));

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
        // Item 1 (older) is Starting, Item 2 (newer) is Queued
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

        // Cancelling the active download promotes the queued item immediately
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
    fn completed_download_records_history_and_ignores_stale_events() {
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
        assert_eq!(app.history[0].file_size_bytes, Some(8_400_000));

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
        let compact = LayoutMetrics::from_window_width(800.0);
        assert!(!compact.split_download_columns);
        assert_eq!(compact.sidebar_width, 172.0);
        assert!(((compact.thumb_width / compact.thumb_height) - (16.0 / 9.0)).abs() < 0.02);

        let standard = LayoutMetrics::from_window_width(1040.0);
        assert!(standard.split_download_columns);
        assert_eq!(standard.sidebar_width, 196.0);
        assert!(((standard.thumb_width / standard.thumb_height) - (16.0 / 9.0)).abs() < 0.02);

        let fullscreen = LayoutMetrics::from_window_width(1920.0);
        assert!(fullscreen.split_download_columns);
        assert_eq!(fullscreen.content_max_width, 1240.0);
        assert!(fullscreen.thumb_width <= 620.0);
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

        let _ = app.update(Message::LatestAppVersionLoaded(Some("9.9.9".to_string())));
        assert!(app.has_app_update());

        app.is_updating_app = true;
        let _ = app.update(Message::AppUpdated(Ok("9.9.9".to_string())));
        assert!(!app.is_updating_app);
        assert_eq!(app.app_updated_version.as_deref(), Some("9.9.9"));
        assert!(!app.has_app_update());
    }

    #[test]
    fn audio_download_requires_ffmpeg_before_enqueueing() {
        let mut app = App::test_ready();
        app.deps.ffmpeg = None;
        app.url_input = "https://youtu.be/abc".to_string();
        app.metadata = Some(sample_meta("Track"));
        app.mode = DownloadMode::AudioOnly;

        let _ = app.update(Message::DownloadNowPressed);
        assert!(app.queue.is_empty());
        assert!(
            app.error_message
                .as_deref()
                .is_some_and(|m| m.contains("ffmpeg"))
        );
    }
}
