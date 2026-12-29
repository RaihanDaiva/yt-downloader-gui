use iced::widget::svg;
use iced::{Color, Length};
use std::sync::OnceLock;

const BRAND_SVG: &[u8] = include_bytes!("../assets/icon.svg");

const DOWNLOAD_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
  <path d="M12 4V15M12 15L7.5 10.5M12 15L16.5 10.5M4 19H20" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##;

const QUEUE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
  <circle cx="12" cy="12" r="8.5" stroke="#FFFFFF" stroke-width="2"/>
  <path d="M12 8V14.5M12 14.5L9 11.5M12 14.5L15 11.5" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##;

const HISTORY_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
  <path d="M4 12A8 8 0 1 0 6.3 6.3L4 8.5M4 4.5V8.5H8" stroke="#FFFFFF" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>
  <path d="M12 8V12.2L15 14" stroke="#FFFFFF" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##;

const SETTINGS_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
  <circle cx="12" cy="12" r="3" stroke="#FFFFFF" stroke-width="1.8"/>
  <path d="M19.4 15A1.65 1.65 0 0 0 19.73 16.82L19.79 16.88A2 2 0 1 1 16.96 19.71L16.9 19.65A1.65 1.65 0 0 0 15.08 19.32A1.65 1.65 0 0 0 14.08 20.83V21A2 2 0 1 1 10.08 21V20.91A1.65 1.65 0 0 0 9 19.4A1.65 1.65 0 0 0 7.18 19.73L7.12 19.79A2 2 0 1 1 4.29 16.96L4.35 16.9A1.65 1.65 0 0 0 4.68 15.08A1.65 1.65 0 0 0 3.17 14.08H3A2 2 0 1 1 3 10.08H3.09A1.65 1.65 0 0 0 4.6 9A1.65 1.65 0 0 0 4.27 7.18L4.21 7.12A2 2 0 1 1 7.04 4.29L7.1 4.35A1.65 1.65 0 0 0 8.92 4.68H9A1.65 1.65 0 0 0 10 3.17V3A2 2 0 1 1 14 3V3.09A1.65 1.65 0 0 0 15 4.6A1.65 1.65 0 0 0 16.82 4.27L16.88 4.21A2 2 0 1 1 19.71 7.04L19.65 7.1A1.65 1.65 0 0 0 19.32 8.92V9A1.65 1.65 0 0 0 20.83 10H21A2 2 0 1 1 21 14H20.91A1.65 1.65 0 0 0 19.4 15Z" stroke="#FFFFFF" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##;

const LINK_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
  <path d="M10 14L14 10M8.5 16.5L6.5 18.5A3.54 3.54 0 0 1 1.5 13.5L4.5 10.5A3.54 3.54 0 0 1 9.5 10.5M15.5 7.5L17.5 5.5A3.54 3.54 0 0 1 22.5 10.5L19.5 13.5A3.54 3.54 0 0 1 14.5 13.5" stroke="#FFFFFF" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##;

const CLIPBOARD_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
  <rect x="6" y="5" width="12" height="16" rx="2" stroke="#FFFFFF" stroke-width="1.8"/>
  <path d="M9 5V4A1 1 0 0 1 10 3H14A1 1 0 0 1 15 4V5" stroke="#FFFFFF" stroke-width="1.8" stroke-linecap="round"/>
</svg>"##;

const FOLDER_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
  <path d="M3 7A2 2 0 0 1 5 5H9.5L11.5 7.5H19A2 2 0 0 1 21 9.5V17A2 2 0 0 1 19 19H5A2 2 0 0 1 3 17V7Z" stroke="#FFFFFF" stroke-width="1.8" stroke-linejoin="round"/>
</svg>"##;

const VIDEO_SVG: &[u8] =
    br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
  <rect x="3" y="5" width="18" height="14" rx="2" stroke="#FFFFFF" stroke-width="1.8"/>
  <path d="M3 9H21M8 5L10 9M14 5L16 9" stroke="#FFFFFF" stroke-width="1.6" stroke-linecap="round"/>
</svg>"##;

const WAVEFORM_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
  <path d="M4 12V12.01M8 9V15M12 5V19M16 8V16M20 11V13" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round"/>
</svg>"##;

const EXTERNAL_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
  <path d="M14 5H19V10M19 5L11 13M18 14V18A1 1 0 0 1 17 19H6A1 1 0 0 1 5 18V7A1 1 0 0 1 6 6H10" stroke="#FFFFFF" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##;

const TRASH_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
  <path d="M4 7H20M9 7V5A1 1 0 0 1 10 4H14A1 1 0 0 1 15 5V7M6 7L7 19A1 1 0 0 0 8 20H16A1 1 0 0 0 17 19L18 7" stroke="#FFFFFF" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##;

const PAUSE_SVG: &[u8] =
    br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
  <rect x="6" y="5" width="4" height="14" rx="1" stroke="#FFFFFF" stroke-width="1.8"/>
  <rect x="14" y="5" width="4" height="14" rx="1" stroke="#FFFFFF" stroke-width="1.8"/>
</svg>"##;

const PLAY_SVG: &[u8] =
    br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
  <path d="M8 5.5L19 12L8 18.5V5.5Z" stroke="#FFFFFF" stroke-width="1.8" stroke-linejoin="round"/>
</svg>"##;

const CLOSE_SVG: &[u8] =
    br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
  <path d="M7 7L17 17M17 7L7 17" stroke="#FFFFFF" stroke-width="1.8" stroke-linecap="round"/>
</svg>"##;

const SEARCH_SVG: &[u8] =
    br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
  <circle cx="11" cy="11" r="6.5" stroke="#FFFFFF" stroke-width="1.8"/>
  <path d="M16 16L20 20" stroke="#FFFFFF" stroke-width="1.8" stroke-linecap="round"/>
</svg>"##;

const INFO_SVG: &[u8] =
    br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
  <circle cx="12" cy="12" r="9" stroke="#FFFFFF" stroke-width="1.8"/>
  <path d="M12 11V16M12 8H12.01" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round"/>
</svg>"##;

const RETRY_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
  <path d="M20 12A8 8 0 1 1 17.7 6.3L20 8.5M20 4.5V8.5H16" stroke="#FFFFFF" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##;

const CHECK_SVG: &[u8] =
    br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
  <path d="M5 12.5L9.5 17L19 7.5" stroke="#FFFFFF" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##;

const PLAYLIST_SVG: &[u8] =
    br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none">
  <path d="M4 6H16M4 11H16M4 16H11" stroke="#FFFFFF" stroke-width="1.9" stroke-linecap="round"/>
  <path d="M15.5 14.5L20 17L15.5 19.5V14.5Z" stroke="#FFFFFF" stroke-width="1.7" stroke-linejoin="round"/>
</svg>"##;

const SPINNER_FRAMES: usize = 24;

fn build_spinner_frames(ring_hex: &str, arc_hex: &str) -> Vec<svg::Handle> {
    (0..SPINNER_FRAMES)
        .map(|i| {
            let deg = i * (360 / SPINNER_FRAMES);
            let doc = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" fill="none">
  <circle cx="32" cy="32" r="26" stroke="{ring_hex}" stroke-width="4.2"/>
  <path d="M 17.09 10.70 A 26 26 0 0 1 46.91 10.70" stroke="{arc_hex}" stroke-width="4.5" stroke-linecap="round" transform="rotate({deg} 32 32)"/>
</svg>"##
            );
            svg::Handle::from_memory(doc.into_bytes())
        })
        .collect()
}

fn tinted(bytes: &'static [u8], size: f32, color: Color) -> svg::Svg<'static> {
    svg(svg::Handle::from_memory(bytes))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(move |_theme, _status| svg::Style { color: Some(color) })
}

pub fn brand_logo(size: f32) -> svg::Svg<'static> {
    svg(svg::Handle::from_memory(BRAND_SVG))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
}

pub fn download(size: f32, color: Color) -> svg::Svg<'static> {
    tinted(DOWNLOAD_SVG, size, color)
}

pub fn queue(size: f32, color: Color) -> svg::Svg<'static> {
    tinted(QUEUE_SVG, size, color)
}

pub fn history(size: f32, color: Color) -> svg::Svg<'static> {
    tinted(HISTORY_SVG, size, color)
}

pub fn settings(size: f32, color: Color) -> svg::Svg<'static> {
    tinted(SETTINGS_SVG, size, color)
}

pub fn link(size: f32, color: Color) -> svg::Svg<'static> {
    tinted(LINK_SVG, size, color)
}

pub fn clipboard(size: f32, color: Color) -> svg::Svg<'static> {
    tinted(CLIPBOARD_SVG, size, color)
}

pub fn folder(size: f32, color: Color) -> svg::Svg<'static> {
    tinted(FOLDER_SVG, size, color)
}

pub fn video(size: f32, color: Color) -> svg::Svg<'static> {
    tinted(VIDEO_SVG, size, color)
}

pub fn waveform(width: f32, height: f32, color: Color) -> svg::Svg<'static> {
    svg(svg::Handle::from_memory(WAVEFORM_SVG))
        .width(Length::Fixed(width))
        .height(Length::Fixed(height))
        .style(move |_theme, _status| svg::Style { color: Some(color) })
}

pub fn external(size: f32, color: Color) -> svg::Svg<'static> {
    tinted(EXTERNAL_SVG, size, color)
}

pub fn trash(size: f32, color: Color) -> svg::Svg<'static> {
    tinted(TRASH_SVG, size, color)
}

pub fn pause(size: f32, color: Color) -> svg::Svg<'static> {
    tinted(PAUSE_SVG, size, color)
}

pub fn play(size: f32, color: Color) -> svg::Svg<'static> {
    tinted(PLAY_SVG, size, color)
}

pub fn close(size: f32, color: Color) -> svg::Svg<'static> {
    tinted(CLOSE_SVG, size, color)
}

pub fn search(size: f32, color: Color) -> svg::Svg<'static> {
    tinted(SEARCH_SVG, size, color)
}

pub fn info(size: f32, color: Color) -> svg::Svg<'static> {
    tinted(INFO_SVG, size, color)
}

pub fn retry(size: f32, color: Color) -> svg::Svg<'static> {
    tinted(RETRY_SVG, size, color)
}

pub fn check(size: f32, color: Color) -> svg::Svg<'static> {
    tinted(CHECK_SVG, size, color)
}

pub fn playlist(size: f32, color: Color) -> svg::Svg<'static> {
    tinted(PLAYLIST_SVG, size, color)
}

pub fn spinner(size: f32, frame: u32, is_dark: bool) -> svg::Svg<'static> {
    static DARK_FRAMES: OnceLock<Vec<svg::Handle>> = OnceLock::new();
    static LIGHT_FRAMES: OnceLock<Vec<svg::Handle>> = OnceLock::new();

    let frames = if is_dark {
        DARK_FRAMES.get_or_init(|| build_spinner_frames("#2A2D34", "#E54852"))
    } else {
        LIGHT_FRAMES.get_or_init(|| build_spinner_frames("#D5D9E0", "#C92A35"))
    };

    let idx = (frame as usize) % frames.len();
    svg(frames[idx].clone())
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
}
