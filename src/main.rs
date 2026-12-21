mod deps;
mod download;
mod metadata;
mod url;

use crate::deps::{
    Dependencies, detect_dependencies, fetch_latest_yt_dlp_version, get_yt_dlp_version,
    is_up_to_date, update_yt_dlp,
};
use crate::download::{
    DownloadEvent, DownloadProgress, classify_stderr_error, download_stream, format_bytes,
    format_eta, format_speed,
};
use crate::metadata::{
    AudioFormat, DownloadMode, DownloadOptions, Resolution, VideoContainer, VideoMetadata,
    build_download_args, fetch_metadata, fetch_thumbnail, format_duration,
};
use crate::url::validate_url;
use iced::task::Handle;
use iced::widget::{
    button, column, container, image, pick_list, progress_bar, row, scrollable, text, text_input,
};
use iced::{Alignment, Color, Element, Length, Task};
use std::path::PathBuf;

fn main() -> iced::Result {
    iced::application(App::new, App::update, App::view)
        .title("YouTube Downloader")
        .window_size((780.0, 640.0))
        .run()
}

#[derive(Debug, Clone, Default)]
enum DownloadState {
    #[default]
    Idle,
    Starting,
    Downloading(DownloadProgress),
    Merging,
    Completed,
    Cancelled,
    Failed(String),
}

struct App {
    deps: Dependencies,
    deps_checked: bool,
    yt_dlp_version: Option<String>,
    latest_yt_dlp_version: Option<String>,
    is_updating_yt_dlp: bool,
    update_status: Option<Result<String, String>>,
    url_input: String,
    is_fetching: bool,
    metadata: Option<VideoMetadata>,
    thumbnail: Option<image::Handle>,
    mode: DownloadMode,
    video_container: VideoContainer,
    audio_format: AudioFormat,
    resolution: Resolution,
    output_dir: PathBuf,
    download_state: DownloadState,
    error_message: Option<String>,
    active_job_id: u64,
    metadata_job_id: u64,
    active_task: Option<Handle>,
}

#[derive(Debug, Clone)]
enum Message {
    DepsDetected(Dependencies),
    YtDlpVersionLoaded(Option<String>),
    LatestYtDlpVersionLoaded(Option<String>),
    UpdateYtDlpPressed,
    YtDlpUpdated(Result<(PathBuf, String), String>),
    UrlChanged(String),
    FetchPressed,
    MetadataFetched(u64, Result<VideoMetadata, String>),
    ThumbnailLoaded(u64, Option<Vec<u8>>),
    ModeSelected(DownloadMode),
    VideoContainerSelected(VideoContainer),
    AudioFormatSelected(AudioFormat),
    ResolutionSelected(Resolution),
    PickFolderPressed,
    FolderPicked(Option<PathBuf>),
    DownloadPressed,
    DownloadEvent(u64, DownloadEvent),
    CancelPressed,
}

fn default_output_dir() -> PathBuf {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    if let Some(h) = home {
        let downloads = PathBuf::from(h).join("Downloads");
        if downloads.is_dir() {
            return downloads;
        }
        return PathBuf::from(
            std::env::var_os("HOME")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .unwrap_or_default(),
        );
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

impl App {
    fn new() -> (Self, Task<Message>) {
        let app = Self {
            deps: Dependencies::default(),
            deps_checked: false,
            yt_dlp_version: None,
            latest_yt_dlp_version: None,
            is_updating_yt_dlp: false,
            update_status: None,
            url_input: String::new(),
            is_fetching: false,
            metadata: None,
            thumbnail: None,
            mode: DownloadMode::VideoAudio,
            video_container: VideoContainer::Mp4,
            audio_format: AudioFormat::Mp3,
            resolution: Resolution::P1080,
            output_dir: default_output_dir(),
            download_state: DownloadState::Idle,
            error_message: None,
            active_job_id: 0,
            metadata_job_id: 0,
            active_task: None,
        };

        let task = Task::perform(
            async {
                tokio::task::spawn_blocking(detect_dependencies)
                    .await
                    .unwrap_or_else(|_| detect_dependencies())
            },
            Message::DepsDetected,
        );

        (app, task)
    }

    #[cfg(test)]
    fn test_ready() -> Self {
        Self {
            deps: Dependencies {
                yt_dlp: Some(PathBuf::from("/usr/bin/yt-dlp")),
                ffmpeg: Some(PathBuf::from("/usr/bin/ffmpeg")),
            },
            deps_checked: true,
            yt_dlp_version: Some("2026.12.06".to_string()),
            latest_yt_dlp_version: None,
            is_updating_yt_dlp: false,
            update_status: None,
            url_input: String::new(),
            is_fetching: false,
            metadata: None,
            thumbnail: None,
            mode: DownloadMode::VideoAudio,
            video_container: VideoContainer::Mp4,
            audio_format: AudioFormat::Mp3,
            resolution: Resolution::P1080,
            output_dir: PathBuf::from("/tmp"),
            download_state: DownloadState::Idle,
            error_message: None,
            active_job_id: 0,
            metadata_job_id: 0,
            active_task: None,
        }
    }

    fn is_downloading(&self) -> bool {
        matches!(
            self.download_state,
            DownloadState::Starting | DownloadState::Downloading(_) | DownloadState::Merging
        )
    }

    fn is_yt_dlp_up_to_date(&self) -> bool {
        self.deps.yt_dlp.is_some()
            && match (&self.yt_dlp_version, &self.latest_yt_dlp_version) {
                (Some(installed), Some(latest)) => is_up_to_date(installed, latest),
                _ => false,
            }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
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
                if self.is_updating_yt_dlp || self.is_downloading() || self.is_fetching {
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
            Message::UrlChanged(value) => {
                if !self.is_downloading() {
                    if value != self.url_input {
                        self.metadata = None;
                        self.thumbnail = None;
                        self.download_state = DownloadState::Idle;
                    }
                    self.url_input = value;
                    self.error_message = None;
                }
                Task::none()
            }
            Message::FetchPressed => {
                if self.is_downloading() || self.is_updating_yt_dlp {
                    return Task::none();
                }

                let Some(yt_dlp) = self.deps.yt_dlp.clone() else {
                    self.error_message =
                        Some("yt-dlp binary not found. Please install yt-dlp first.".to_string());
                    return Task::none();
                };

                let validated = match validate_url(&self.url_input) {
                    Ok(u) => u,
                    Err(err) => {
                        self.error_message = Some(err);
                        return Task::none();
                    }
                };

                self.url_input = validated.clone();
                self.error_message = None;
                self.is_fetching = true;
                self.metadata = None;
                self.thumbnail = None;
                self.download_state = DownloadState::Idle;

                self.active_job_id += 1;
                let job_id = self.active_job_id;
                self.metadata_job_id = job_id;

                let (task, handle) = Task::perform(fetch_metadata(yt_dlp, validated), move |res| {
                    Message::MetadataFetched(job_id, res)
                })
                .abortable();
                self.active_task = Some(handle.abort_on_drop());
                task
            }
            Message::MetadataFetched(job_id, result) => {
                if job_id != self.active_job_id {
                    return Task::none();
                }

                self.is_fetching = false;
                self.active_task = None;

                match result {
                    Ok(meta) => {
                        if let Some(&best) = meta.available_resolutions.first() {
                            self.resolution = best;
                        }
                        let thumb_url = meta.thumbnail_url.clone();
                        self.metadata = Some(meta);

                        if let Some(url) = thumb_url {
                            let meta_id = self.metadata_job_id;
                            return Task::perform(fetch_thumbnail(url), move |bytes| {
                                Message::ThumbnailLoaded(meta_id, bytes)
                            });
                        }
                    }
                    Err(raw_err) => {
                        self.error_message = Some(classify_stderr_error(&raw_err));
                    }
                }
                Task::none()
            }
            Message::ThumbnailLoaded(meta_id, bytes) => {
                if meta_id == self.metadata_job_id {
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
            Message::PickFolderPressed => {
                if self.is_downloading() {
                    return Task::none();
                }
                let start_dir = self.output_dir.clone();
                Task::perform(
                    async move {
                        let mut dialog = rfd::AsyncFileDialog::new();
                        if start_dir.is_dir() {
                            dialog = dialog.set_directory(&start_dir);
                        }
                        dialog.pick_folder().await.map(|h| h.path().to_path_buf())
                    },
                    Message::FolderPicked,
                )
            }
            Message::FolderPicked(picked) => {
                if let Some(dir) = picked {
                    self.output_dir = dir;
                }
                Task::none()
            }
            Message::DownloadPressed => {
                if self.is_downloading() || self.is_updating_yt_dlp {
                    return Task::none();
                }

                let Some(yt_dlp) = self.deps.yt_dlp.clone() else {
                    self.error_message =
                        Some("yt-dlp binary not found. Please install yt-dlp first.".to_string());
                    return Task::none();
                };

                let validated = match validate_url(&self.url_input) {
                    Ok(u) => u,
                    Err(err) => {
                        self.error_message = Some(err);
                        return Task::none();
                    }
                };

                let opts = DownloadOptions {
                    mode: self.mode,
                    video_container: self.video_container,
                    audio_format: self.audio_format,
                    resolution: self.resolution,
                    output_dir: self.output_dir.clone(),
                };
                let args = build_download_args(&validated, &opts, self.deps.ffmpeg.as_deref());

                self.error_message = None;
                self.is_fetching = false;
                self.download_state = DownloadState::Starting;

                self.active_job_id += 1;
                let job_id = self.active_job_id;

                let (task, handle) = Task::run(download_stream(yt_dlp, args), move |event| {
                    Message::DownloadEvent(job_id, event)
                })
                .abortable();
                self.active_task = Some(handle.abort_on_drop());
                task
            }
            Message::DownloadEvent(job_id, event) => {
                if job_id != self.active_job_id {
                    return Task::none();
                }

                match event {
                    DownloadEvent::Progress(progress) => {
                        self.download_state = DownloadState::Downloading(progress);
                    }
                    DownloadEvent::Merging => {
                        self.download_state = DownloadState::Merging;
                    }
                    DownloadEvent::Completed => {
                        self.download_state = DownloadState::Completed;
                        self.active_task = None;
                    }
                    DownloadEvent::Failed(err) => {
                        self.download_state = DownloadState::Failed(err);
                        self.active_task = None;
                    }
                }
                Task::none()
            }
            Message::CancelPressed => {
                let was_downloading = self.is_downloading();
                self.active_job_id += 1;
                self.active_task = None;
                self.is_fetching = false;
                if was_downloading {
                    self.download_state = DownloadState::Cancelled;
                }
                Task::none()
            }
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let yt_dlp_controls: Element<'_, Message> = if !self.deps_checked {
            text("Checking yt-dlp...").size(12).into()
        } else if self.is_updating_yt_dlp {
            let label = if self.deps.yt_dlp.is_none() {
                "Installing yt-dlp..."
            } else {
                "Updating yt-dlp..."
            };
            button(text(label)).style(button::secondary).into()
        } else if self.deps.yt_dlp.is_none() {
            let install_btn = button(text("Install yt-dlp")).style(button::primary);
            let install_btn = if self.is_downloading() || self.is_fetching {
                install_btn
            } else {
                install_btn.on_press(Message::UpdateYtDlpPressed)
            };
            row![
                text("yt-dlp not found")
                    .size(12)
                    .color(Color::from_rgb(0.95, 0.72, 0.25)),
                install_btn,
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .into()
        } else {
            let version_label = match &self.yt_dlp_version {
                Some(v) => format!("yt-dlp {v}"),
                None => "yt-dlp".to_string(),
            };

            let status_widget: Element<'_, Message> = if self.is_yt_dlp_up_to_date() {
                container(
                    text("Up to date")
                        .size(12)
                        .color(Color::from_rgb(0.35, 0.85, 0.45)),
                )
                .padding([5, 10])
                .style(container::bordered_box)
                .into()
            } else {
                let (label, primary) = match &self.latest_yt_dlp_version {
                    Some(latest) => (format!("Update to {latest}"), true),
                    None => ("Update yt-dlp".to_string(), false),
                };
                let b = if primary {
                    button(text(label)).style(button::primary)
                } else {
                    button(text(label)).style(button::secondary)
                };
                if self.is_downloading() || self.is_fetching {
                    b.into()
                } else {
                    b.on_press(Message::UpdateYtDlpPressed).into()
                }
            };

            row![text(version_label).size(12), status_widget]
                .spacing(10)
                .align_y(Alignment::Center)
                .into()
        };

        let header = row![
            column![
                text("YouTube Downloader").size(26),
                text("Rust + Iced desktop GUI for yt-dlp").size(13),
            ]
            .spacing(2)
            .width(Length::Fill),
            yt_dlp_controls,
        ]
        .align_y(Alignment::Center);

        let mut content = column![header].spacing(12).padding(20).max_width(740);

        if let Some(status) = &self.update_status {
            let (msg, color) = match status {
                Ok(ok) => (ok.as_str(), Color::from_rgb(0.35, 0.85, 0.45)),
                Err(err) => (err.as_str(), Color::from_rgb(0.95, 0.38, 0.38)),
            };
            content = content.push(
                container(text(msg).size(13).color(color))
                    .padding(10)
                    .width(Length::Fill)
                    .style(container::bordered_box),
            );
        }

        if self.deps_checked
            && let Some(warning) = self.deps.missing_warning()
        {
            content = content.push(
                container(
                    text(warning)
                        .size(13)
                        .color(Color::from_rgb(0.95, 0.72, 0.25)),
                )
                .padding(12)
                .width(Length::Fill)
                .style(container::bordered_box),
            );
        }

        // URL Input Row (FR-01)
        let fetch_btn = if self.is_fetching {
            button(text("Cancel"))
                .style(button::danger)
                .on_press(Message::CancelPressed)
        } else {
            let b = button(text("Fetch Info")).style(button::primary);
            if self.is_downloading() || self.is_updating_yt_dlp {
                b
            } else {
                b.on_press(Message::FetchPressed)
            }
        };

        let url_input = text_input("Paste a YouTube video or playlist URL...", &self.url_input)
            .on_input(Message::UrlChanged)
            .on_submit(Message::FetchPressed)
            .padding(10)
            .width(Length::Fill);

        content = content.push(
            row![url_input, fetch_btn]
                .spacing(10)
                .align_y(Alignment::Center),
        );

        if let Some(err) = &self.error_message {
            content = content.push(
                container(text(err).size(13).color(Color::from_rgb(0.95, 0.38, 0.38)))
                    .padding(10)
                    .width(Length::Fill)
                    .style(container::bordered_box),
            );
        }

        if self.is_fetching {
            content = content.push(text("Fetching video info...").size(13));
        }

        // Metadata Card, Options & Download Action (shown only after Fetch Info succeeds)
        if let Some(meta) = &self.metadata {
            let mut info_col = column![
                text(&meta.title).size(16),
                text(format!(
                    "Channel: {}  •  Duration: {}",
                    meta.channel,
                    format_duration(meta.duration_secs)
                ))
                .size(13),
            ]
            .spacing(6)
            .width(Length::Fill);

            if meta.is_playlist_url {
                info_col = info_col.push(
                    text("Note: Playlist URL detected — MVP mode downloads only the active video (--no-playlist).")
                        .size(12)
                        .color(Color::from_rgb(0.85, 0.75, 0.35)),
                );
            }

            let card_row = if let Some(handle) = &self.thumbnail {
                row![image(handle.clone()).width(180).height(101), info_col]
                    .spacing(14)
                    .align_y(Alignment::Center)
            } else {
                row![info_col]
            };

            content = content.push(
                container(card_row)
                    .padding(12)
                    .width(Length::Fill)
                    .style(container::bordered_box),
            );

            // Format & Resolution Options (FR-03)
            let resolutions = meta.available_resolutions.as_slice();

            let format_row = match self.mode {
                DownloadMode::VideoAudio => row![
                    column![
                        text("Type").size(12),
                        pick_list(DownloadMode::ALL, Some(self.mode), Message::ModeSelected)
                            .width(Length::Fill),
                    ]
                    .spacing(4)
                    .width(Length::FillPortion(2)),
                    column![
                        text("Format").size(12),
                        pick_list(
                            VideoContainer::ALL,
                            Some(self.video_container),
                            Message::VideoContainerSelected,
                        )
                        .width(Length::Fill),
                    ]
                    .spacing(4)
                    .width(Length::FillPortion(1)),
                    column![
                        text("Resolution").size(12),
                        pick_list(
                            resolutions,
                            Some(self.resolution),
                            Message::ResolutionSelected
                        )
                        .width(Length::Fill),
                    ]
                    .spacing(4)
                    .width(Length::FillPortion(2)),
                ]
                .spacing(10),
                DownloadMode::AudioOnly => row![
                    column![
                        text("Type").size(12),
                        pick_list(DownloadMode::ALL, Some(self.mode), Message::ModeSelected)
                            .width(Length::Fill),
                    ]
                    .spacing(4)
                    .width(Length::FillPortion(2)),
                    column![
                        text("Audio Format").size(12),
                        pick_list(
                            AudioFormat::ALL,
                            Some(self.audio_format),
                            Message::AudioFormatSelected,
                        )
                        .width(Length::Fill),
                    ]
                    .spacing(4)
                    .width(Length::FillPortion(3)),
                ]
                .spacing(10),
            };

            // Output Folder Picker (FR-04)
            let folder_btn = if self.is_downloading() {
                button(text("Choose Folder")).style(button::secondary)
            } else {
                button(text("Choose Folder"))
                    .style(button::secondary)
                    .on_press(Message::PickFolderPressed)
            };

            let folder_row = column![
                text("Output Folder").size(12),
                row![
                    container(text(self.output_dir.to_string_lossy().into_owned()).size(13))
                        .padding([8, 10])
                        .width(Length::Fill)
                        .style(container::bordered_box),
                    folder_btn,
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            ]
            .spacing(4);

            content = content.push(
                container(column![format_row, folder_row].spacing(12))
                    .padding(14)
                    .width(Length::Fill)
                    .style(container::bordered_box),
            );

            // Download / Cancel Action (FR-05 & FR-06)
            let action_row = if self.is_downloading() {
                row![
                    button(text("Cancel Download"))
                        .style(button::danger)
                        .on_press(Message::CancelPressed)
                ]
            } else {
                let can_download = !self.url_input.trim().is_empty()
                    && !self.is_fetching
                    && !self.is_updating_yt_dlp;
                let btn = button(text("Download")).style(button::primary);
                row![if can_download {
                    btn.on_press(Message::DownloadPressed)
                } else {
                    btn
                }]
            };
            content = content.push(action_row);
        }

        // Progress & Status Panel (FR-05)
        let status_panel: Option<Element<'_, Message>> = match &self.download_state {
            DownloadState::Idle => None,
            DownloadState::Starting => Some(
                container(
                    column![
                        text("Starting download...").size(14),
                        progress_bar(0.0..=100.0, 0.0),
                    ]
                    .spacing(8),
                )
                .padding(12)
                .width(Length::Fill)
                .style(container::bordered_box)
                .into(),
            ),
            DownloadState::Downloading(p) => {
                let size_text = match p.total_bytes {
                    Some(total) => format!(
                        "{} / {}",
                        format_bytes(p.downloaded_bytes),
                        format_bytes(total)
                    ),
                    None => format_bytes(p.downloaded_bytes),
                };
                Some(
                    container(
                        column![
                            row![
                                text(format!("Downloading... {:.1}%", p.percent)).size(14),
                                text(format!(
                                    "{size_text}  •  {}  •  ETA {}",
                                    format_speed(p.speed_bps),
                                    format_eta(p.eta_secs)
                                ))
                                .size(13),
                            ]
                            .spacing(12),
                            progress_bar(0.0..=100.0, p.percent),
                        ]
                        .spacing(8),
                    )
                    .padding(12)
                    .width(Length::Fill)
                    .style(container::bordered_box)
                    .into(),
                )
            }
            DownloadState::Merging => Some(
                container(
                    column![
                        text("Merging / converting media with ffmpeg...").size(14),
                        progress_bar(0.0..=100.0, 100.0),
                    ]
                    .spacing(8),
                )
                .padding(12)
                .width(Length::Fill)
                .style(container::bordered_box)
                .into(),
            ),
            DownloadState::Completed => Some(
                container(
                    column![
                        text("Download complete!")
                            .size(14)
                            .color(Color::from_rgb(0.35, 0.85, 0.45)),
                        text(format!("Saved to: {}", self.output_dir.to_string_lossy())).size(12),
                        progress_bar(0.0..=100.0, 100.0),
                    ]
                    .spacing(6),
                )
                .padding(12)
                .width(Length::Fill)
                .style(container::bordered_box)
                .into(),
            ),
            DownloadState::Cancelled => Some(
                container(
                    text("Download cancelled.")
                        .size(13)
                        .color(Color::from_rgb(0.95, 0.72, 0.25)),
                )
                .padding(12)
                .width(Length::Fill)
                .style(container::bordered_box)
                .into(),
            ),
            DownloadState::Failed(err) => Some(
                container(text(err).size(13).color(Color::from_rgb(0.95, 0.38, 0.38)))
                    .padding(12)
                    .width(Length::Fill)
                    .style(container::bordered_box)
                    .into(),
            ),
        };

        if let Some(panel) = status_panel {
            content = content.push(panel);
        }

        scrollable(
            container(content)
                .width(Length::Fill)
                .center_x(Length::Fill),
        )
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_url_sets_validation_error_without_fetching() {
        let mut app = App::test_ready();
        app.url_input = "bukan-url".to_string();
        let _ = app.update(Message::FetchPressed);
        assert!(app.error_message.is_some());
        assert!(!app.is_fetching);
    }

    #[test]
    fn stale_download_event_is_ignored_after_cancel() {
        let mut app = App::test_ready();
        app.active_job_id = 2;
        app.download_state = DownloadState::Downloading(DownloadProgress {
            downloaded_bytes: 100,
            total_bytes: Some(1000),
            percent: 10.0,
            speed_bps: None,
            eta_secs: None,
        });
        let _ = app.update(Message::CancelPressed);
        assert!(matches!(app.download_state, DownloadState::Cancelled));

        let _ = app.update(Message::DownloadEvent(
            2,
            DownloadEvent::Progress(DownloadProgress {
                downloaded_bytes: 500,
                total_bytes: Some(1000),
                percent: 50.0,
                speed_bps: None,
                eta_secs: None,
            }),
        ));
        assert!(matches!(app.download_state, DownloadState::Cancelled));
    }

    #[test]
    fn stale_metadata_fetched_is_ignored_and_cancel_stops_fetching_without_download_cancelled() {
        let mut app = App::test_ready();
        app.is_fetching = true;
        app.active_job_id = 3;
        app.download_state = DownloadState::Idle;

        // Cancel during fetch should reset is_fetching without setting DownloadState::Cancelled
        let _ = app.update(Message::CancelPressed);
        assert!(!app.is_fetching);
        assert!(matches!(app.download_state, DownloadState::Idle));

        // Stale MetadataFetched from job 3 must be ignored
        let fake_meta = VideoMetadata {
            title: "Old".to_string(),
            channel: "Ch".to_string(),
            duration_secs: Some(10),
            thumbnail_url: None,
            available_resolutions: vec![Resolution::P720],
            is_playlist_url: false,
        };
        let _ = app.update(Message::MetadataFetched(3, Ok(fake_meta)));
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
        app.metadata = Some(VideoMetadata {
            title: "Old Video".to_string(),
            channel: "Ch".to_string(),
            duration_secs: Some(60),
            thumbnail_url: None,
            available_resolutions: vec![Resolution::P1080],
            is_playlist_url: false,
        });

        let _ = app.update(Message::UrlChanged("https://youtu.be/new".to_string()));
        assert!(app.metadata.is_none());
        assert!(matches!(app.download_state, DownloadState::Idle));
    }

    #[test]
    fn yt_dlp_up_to_date_and_install_state_transitions() {
        let mut app = App::test_ready();
        app.deps.yt_dlp = None;
        app.yt_dlp_version = None;
        app.latest_yt_dlp_version = Some("2026.12.20".to_string());
        assert!(!app.is_yt_dlp_up_to_date());

        // Installing missing yt-dlp marks it as up to date
        let new_path = PathBuf::from("/home/user/.local/share/yt-downloader/bin/yt-dlp");
        let _ = app.update(Message::YtDlpUpdated(Ok((
            new_path.clone(),
            "2026.12.20".to_string(),
        ))));
        assert_eq!(app.deps.yt_dlp, Some(new_path));
        assert!(app.is_yt_dlp_up_to_date());

        // Newer upstream release flips up-to-date back to false
        let _ = app.update(Message::LatestYtDlpVersionLoaded(Some(
            "2026.12.25".to_string(),
        )));
        assert!(!app.is_yt_dlp_up_to_date());
    }
}
