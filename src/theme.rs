use crate::storage::AppTheme;
use iced::widget::{button, container, progress_bar, text_input};
use iced::{Background, Border, Color, Theme};

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg: Color,
    pub sidebar: Color,
    pub surface: Color,
    pub surface_elevated: Color,
    pub border: Color,
    pub border_subtle: Color,
    pub text_primary: Color,
    pub text_muted: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_tint: Color,
    pub fetch_bg: Color,
    pub fetch_hover: Color,
    pub fetch_text: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
    pub track: Color,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
}

const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color::from_rgba(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a)
}

pub fn palette(theme: AppTheme) -> Palette {
    match theme {
        AppTheme::Dark => Palette {
            bg: rgb(0x0E, 0x11, 0x17),
            sidebar: rgb(0x12, 0x15, 0x1C),
            surface: rgb(0x16, 0x1B, 0x22),
            surface_elevated: rgb(0x1E, 0x24, 0x2E),
            border: rgb(0x28, 0x2F, 0x3A),
            border_subtle: rgb(0x1E, 0x24, 0x2D),
            text_primary: rgb(0xF0, 0xF6, 0xFC),
            text_muted: rgb(0x8B, 0x94, 0x9E),
            accent: rgb(0xFF, 0x4B, 0x3E),
            accent_hover: rgb(0xFF, 0x62, 0x57),
            accent_tint: rgba(0xFF, 0x4B, 0x3E, 0.14),
            fetch_bg: rgb(0xF5, 0xF7, 0xFA),
            fetch_hover: rgb(0xE2, 0xE8, 0xF0),
            fetch_text: rgb(0x0E, 0x11, 0x17),
            success: rgb(0x34, 0xD3, 0x99),
            warning: rgb(0xF5, 0x9E, 0x0B),
            danger: rgb(0xF8, 0x71, 0x71),
            track: rgb(0x26, 0x2C, 0x36),
        },
        AppTheme::Light => Palette {
            bg: rgb(0xF6, 0xF8, 0xFA),
            sidebar: rgb(0xFF, 0xFF, 0xFF),
            surface: rgb(0xFF, 0xFF, 0xFF),
            surface_elevated: rgb(0xEE, 0xF1, 0xF6),
            border: rgb(0xD4, 0xDB, 0xE5),
            border_subtle: rgb(0xE5, 0xEA, 0xF0),
            text_primary: rgb(0x11, 0x18, 0x27),
            text_muted: rgb(0x5B, 0x65, 0x74),
            accent: rgb(0xE5, 0x42, 0x36),
            accent_hover: rgb(0xF2, 0x53, 0x48),
            accent_tint: rgba(0xE5, 0x42, 0x36, 0.10),
            fetch_bg: rgb(0x11, 0x18, 0x27),
            fetch_hover: rgb(0x26, 0x30, 0x42),
            fetch_text: rgb(0xFF, 0xFF, 0xFF),
            success: rgb(0x05, 0x96, 0x69),
            warning: rgb(0xD9, 0x77, 0x06),
            danger: rgb(0xDC, 0x26, 0x26),
            track: rgb(0xE2, 0xE8, 0xF0),
        },
    }
}

pub fn iced_theme(theme: AppTheme) -> Theme {
    match theme {
        AppTheme::Dark => Theme::Dark,
        AppTheme::Light => Theme::Light,
    }
}

pub fn root_bg(p: Palette) -> container::Style {
    container::Style {
        background: Some(Background::Color(p.bg)),
        text_color: Some(p.text_primary),
        ..Default::default()
    }
}

pub fn sidebar(p: Palette) -> container::Style {
    container::Style {
        background: Some(Background::Color(p.sidebar)),
        border: Border {
            color: p.border_subtle,
            width: 1.0,
            radius: 0.0.into(),
        },
        text_color: Some(p.text_primary),
        ..Default::default()
    }
}

pub fn card(p: Palette, radius: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(p.surface)),
        border: Border {
            color: p.border,
            width: 1.0,
            radius: radius.into(),
        },
        text_color: Some(p.text_primary),
        ..Default::default()
    }
}

pub fn surface_elevated(p: Palette, radius: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(p.surface_elevated)),
        border: Border {
            color: p.border,
            width: 1.0,
            radius: radius.into(),
        },
        text_color: Some(p.text_primary),
        ..Default::default()
    }
}

pub fn divider(p: Palette) -> container::Style {
    container::Style {
        background: Some(Background::Color(p.border_subtle)),
        ..Default::default()
    }
}

pub fn badge_pill(p: Palette) -> container::Style {
    container::Style {
        background: Some(Background::Color(p.surface_elevated)),
        border: Border {
            color: p.border,
            width: 1.0,
            radius: 999.0.into(),
        },
        text_color: Some(p.text_muted),
        ..Default::default()
    }
}

pub fn duration_overlay() -> container::Style {
    container::Style {
        background: Some(Background::Color(rgba(0x0A, 0x0D, 0x12, 0.84))),
        border: Border {
            color: rgba(0xFF, 0xFF, 0xFF, 0.12),
            width: 1.0,
            radius: 6.0.into(),
        },
        text_color: Some(Color::WHITE),
        ..Default::default()
    }
}

pub fn dot(color: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        border: Border {
            radius: 999.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn status_banner(p: Palette, tint: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color { a: 0.10, ..tint })),
        border: Border {
            color: Color { a: 0.45, ..tint },
            width: 1.0,
            radius: 10.0.into(),
        },
        text_color: Some(p.text_primary),
        ..Default::default()
    }
}

pub fn nav_button(p: Palette, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = if active {
            Some(Background::Color(p.surface_elevated))
        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            Some(Background::Color(Color {
                a: 0.55,
                ..p.surface_elevated
            }))
        } else {
            None
        };

        button::Style {
            background: bg,
            text_color: if active { p.text_primary } else { p.text_muted },
            border: Border {
                color: if active { p.border } else { Color::TRANSPARENT },
                width: if active { 1.0 } else { 0.0 },
                radius: 8.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn fetch_button(p: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = match status {
            button::Status::Hovered | button::Status::Pressed => p.fetch_hover,
            button::Status::Disabled => p.surface_elevated,
            button::Status::Active => p.fetch_bg,
        };
        let text = if matches!(status, button::Status::Disabled) {
            p.text_muted
        } else {
            p.fetch_text
        };

        button::Style {
            background: Some(Background::Color(bg)),
            text_color: text,
            border: Border {
                radius: 10.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn cta_button(p: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = match status {
            button::Status::Hovered | button::Status::Pressed => p.accent_hover,
            button::Status::Disabled => p.surface_elevated,
            button::Status::Active => p.accent,
        };
        let text = if matches!(status, button::Status::Disabled) {
            p.text_muted
        } else {
            Color::WHITE
        };

        button::Style {
            background: Some(Background::Color(bg)),
            text_color: text,
            border: Border {
                radius: 10.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn chip_button(p: Palette, selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = if selected {
            p.accent_tint
        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            p.surface_elevated
        } else {
            p.surface
        };

        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if selected {
                p.text_primary
            } else {
                p.text_muted
            },
            border: Border {
                color: if selected { p.accent } else { p.border },
                width: 1.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn segment_button(
    p: Palette,
    selected: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = if selected {
            Some(Background::Color(p.surface_elevated))
        } else if matches!(status, button::Status::Hovered) {
            Some(Background::Color(Color {
                a: 0.4,
                ..p.surface_elevated
            }))
        } else {
            None
        };

        button::Style {
            background: bg,
            text_color: if selected {
                p.text_primary
            } else {
                p.text_muted
            },
            border: Border {
                color: if selected {
                    p.border
                } else {
                    Color::TRANSPARENT
                },
                width: if selected { 1.0 } else { 0.0 },
                radius: 7.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn ghost_button(p: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            Some(Background::Color(p.surface_elevated))
        } else {
            None
        };
        button::Style {
            background: bg,
            text_color: p.text_muted,
            border: Border {
                radius: 7.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn subtle_button(p: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = match status {
            button::Status::Hovered | button::Status::Pressed => p.border,
            _ => p.surface_elevated,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: p.text_primary,
            border: Border {
                color: p.border,
                width: 1.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn borderless_input(p: Palette) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_theme, _status| text_input::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 0.0.into(),
        },
        icon: p.text_muted,
        placeholder: p.text_muted,
        value: p.text_primary,
        selection: p.accent_tint,
    }
}

pub fn boxed_input(p: Palette) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_theme, status| {
        let border_color = match status {
            text_input::Status::Focused { .. } => p.accent,
            _ => p.border,
        };
        text_input::Style {
            background: Background::Color(p.bg),
            border: Border {
                color: border_color,
                width: 1.0,
                radius: 8.0.into(),
            },
            icon: p.text_muted,
            placeholder: p.text_muted,
            value: p.text_primary,
            selection: p.accent_tint,
        }
    }
}

pub fn coral_progress(p: Palette) -> impl Fn(&Theme) -> progress_bar::Style {
    move |_theme| progress_bar::Style {
        background: Background::Color(p.track),
        bar: Background::Color(p.accent),
        border: Border {
            radius: 999.0.into(),
            ..Default::default()
        },
    }
}
