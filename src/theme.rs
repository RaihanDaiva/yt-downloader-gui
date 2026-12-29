use crate::storage::AppTheme;
use iced::widget::{button, container, progress_bar, text_input};
use iced::{Background, Border, Color, Shadow, Theme, Vector};

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg: Color,
    pub header: Color,
    pub surface: Color,
    pub surface_elevated: Color,
    pub border: Color,
    pub border_subtle: Color,
    pub text_primary: Color,
    pub text_muted: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_dot: Color,
    pub accent_tint: Color,
    pub accent_border: Color,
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
            bg: rgb(0x11, 0x12, 0x14),
            header: rgb(0x11, 0x12, 0x14),
            surface: rgb(0x17, 0x18, 0x1C),
            surface_elevated: rgb(0x22, 0x24, 0x29),
            border: rgb(0x2A, 0x2D, 0x34),
            border_subtle: rgb(0x20, 0x22, 0x28),
            text_primary: rgb(0xED, 0xEF, 0xF3),
            text_muted: rgb(0x83, 0x88, 0x94),
            accent: rgb(0xC9, 0x2A, 0x35),
            accent_hover: rgb(0xDC, 0x35, 0x45),
            accent_dot: rgb(0xE5, 0x48, 0x52),
            accent_tint: rgba(0xC9, 0x2A, 0x35, 0.17),
            accent_border: rgba(0xE0, 0x45, 0x50, 0.58),
            success: rgb(0x2E, 0xCC, 0x8F),
            warning: rgb(0xE5, 0xA0, 0x33),
            danger: rgb(0xF0, 0x64, 0x64),
            track: rgb(0x20, 0x22, 0x28),
        },
        AppTheme::Light => Palette {
            bg: rgb(0xF7, 0xF8, 0xFA),
            header: rgb(0xFF, 0xFF, 0xFF),
            surface: rgb(0xFF, 0xFF, 0xFF),
            surface_elevated: rgb(0xEC, 0xEE, 0xF2),
            border: rgb(0xD5, 0xD9, 0xE0),
            border_subtle: rgb(0xE5, 0xE8, 0xEE),
            text_primary: rgb(0x13, 0x15, 0x1A),
            text_muted: rgb(0x63, 0x69, 0x75),
            accent: rgb(0xC9, 0x2A, 0x35),
            accent_hover: rgb(0xB5, 0x23, 0x2D),
            accent_dot: rgb(0xD9, 0x32, 0x3E),
            accent_tint: rgba(0xC9, 0x2A, 0x35, 0.11),
            accent_border: rgba(0xC9, 0x2A, 0x35, 0.48),
            success: rgb(0x10, 0x9E, 0x6B),
            warning: rgb(0xC9, 0x7A, 0x0A),
            danger: rgb(0xDC, 0x26, 0x26),
            track: rgb(0xE2, 0xE5, 0xEC),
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

pub fn top_bar(p: Palette) -> container::Style {
    container::Style {
        background: Some(Background::Color(p.header)),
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

pub fn input_well(p: Palette, radius: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(p.bg)),
        border: Border {
            color: p.border,
            width: 1.0,
            radius: radius.into(),
        },
        text_color: Some(p.text_primary),
        ..Default::default()
    }
}

pub fn segment_group(p: Palette, radius: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(p.bg)),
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

pub fn duration_overlay() -> container::Style {
    container::Style {
        background: Some(Background::Color(rgba(0x09, 0x0A, 0x0C, 0.86))),
        border: Border {
            color: rgba(0xFF, 0xFF, 0xFF, 0.12),
            width: 1.0,
            radius: 5.0.into(),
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
            color: Color { a: 0.42, ..tint },
            width: 1.0,
            radius: 8.0.into(),
        },
        text_color: Some(p.text_primary),
        ..Default::default()
    }
}

pub fn nav_pill(p: Palette, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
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
                radius: 7.0.into(),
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
                radius: 8.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn pill_cta_button(p: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = match status {
            button::Status::Hovered | button::Status::Pressed => p.accent_hover,
            button::Status::Disabled => p.surface,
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
                radius: 999.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn floating_toast(p: Palette) -> container::Style {
    container::Style {
        background: Some(Background::Color(p.surface_elevated)),
        border: Border {
            color: p.border,
            width: 1.0,
            radius: 12.0.into(),
        },
        shadow: Shadow {
            color: rgba(0x00, 0x00, 0x00, 0.45),
            offset: Vector::new(0.0, 8.0),
            blur_radius: 22.0,
        },
        text_color: Some(p.text_primary),
        ..Default::default()
    }
}

pub fn checkbox_box(p: Palette, checked: bool) -> container::Style {
    container::Style {
        background: Some(Background::Color(if checked { p.accent } else { p.bg })),
        border: Border {
            color: if checked { p.accent } else { p.border },
            width: 1.5,
            radius: 5.0.into(),
        },
        ..Default::default()
    }
}

pub fn skeleton_block(p: Palette, alpha: f32, radius: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color {
            a: alpha,
            ..p.surface_elevated
        })),
        border: Border {
            radius: radius.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn option_pill(p: Palette, selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = if selected {
            p.accent_tint
        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            Color {
                a: 0.6,
                ..p.surface_elevated
            }
        } else {
            p.bg
        };

        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if selected {
                p.text_primary
            } else {
                p.text_muted
            },
            border: Border {
                color: if selected {
                    p.accent_border
                } else {
                    p.border_subtle
                },
                width: 1.0,
                radius: 7.0.into(),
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
            Some(Background::Color(p.accent_tint))
        } else if matches!(status, button::Status::Hovered) {
            Some(Background::Color(Color {
                a: 0.45,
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
                    p.accent_border
                } else {
                    Color::TRANSPARENT
                },
                width: if selected { 1.0 } else { 0.0 },
                radius: 6.0.into(),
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
            text_color: if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                p.text_primary
            } else {
                p.text_muted
            },
            border: Border {
                radius: 6.0.into(),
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
            button::Status::Disabled => p.surface,
            button::Status::Active => p.surface_elevated,
        };
        let text = if matches!(status, button::Status::Disabled) {
            p.text_muted
        } else {
            p.text_primary
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: text,
            border: Border {
                color: p.border,
                width: 1.0,
                radius: 7.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn outline_button(p: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = match status {
            button::Status::Hovered | button::Status::Pressed => p.surface_elevated,
            _ => p.surface,
        };
        let text = if matches!(status, button::Status::Disabled) {
            p.text_muted
        } else {
            p.text_primary
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: text,
            border: Border {
                color: p.border,
                width: 1.0,
                radius: 7.0.into(),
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
            text_input::Status::Focused { .. } => p.text_muted,
            _ => p.border,
        };
        text_input::Style {
            background: Background::Color(p.surface),
            border: Border {
                color: border_color,
                width: 1.0,
                radius: 7.0.into(),
            },
            icon: p.text_muted,
            placeholder: p.text_muted,
            value: p.text_primary,
            selection: p.accent_tint,
        }
    }
}

pub fn hairline_progress(p: Palette, bar_color: Color) -> impl Fn(&Theme) -> progress_bar::Style {
    move |_theme| progress_bar::Style {
        background: Background::Color(p.track),
        bar: Background::Color(bar_color),
        border: Border {
            radius: 0.0.into(),
            ..Default::default()
        },
    }
}
