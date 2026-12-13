//! Visual styling for the Creative Engine desktop shell.
//!
//! Light, paper-toned workspace inspired by Concepts: cream canvas, soft
//! white floating panels, dark round tool wheel with light glyph icons.

use iced::widget::{button, container, svg};
use iced::{Background, Border, Color, Theme};

/// Canvas paper colour (warm cream, Concepts-like)
pub const PAPER: Color = Color::from_rgb(0.968, 0.949, 0.906);
/// Subtle grid line colour on paper
pub const PAPER_GRID: Color = Color::from_rgba(0.72, 0.67, 0.55, 0.35);

/// Floating panel background (soft translucent white)
pub const PANEL_BG: Color = Color::from_rgba(0.99, 0.98, 0.95, 0.97);
/// Panel border colour
pub const PANEL_BORDER: Color = Color::from_rgba(0.88, 0.85, 0.77, 1.0);

/// Primary text colour on light panels
pub const TEXT: Color = Color::from_rgb8(0x37, 0x33, 0x2C);
/// Muted text
pub const TEXT_MUTED: Color = Color::from_rgb8(0x8A, 0x85, 0x7A);

/// Accent for active tools and selection highlights
pub const ACCENT: Color = Color::from_rgb8(0x3B, 0x82, 0xF6);
/// Tool wheel body (dark charcoal, like the Concepts wheel)
pub const WHEEL_BG: Color = Color::from_rgb8(0x2F, 0x2B, 0x26);
/// Tool wheel glyph colour
pub const WHEEL_GLYPH: Color = Color::from_rgb8(0xF5, 0xF1, 0xE8);
/// MorningDAW-style wedge highlight for the hovered/active radial slot
pub const WHEEL_ACCENT: Color = Color::from_rgb8(0xE8, 0x8A, 0x2E);
/// Radial wheel disc background (the pie the slots sit on)
pub const WHEEL_DISC: Color = Color::from_rgba(0.16, 0.15, 0.14, 0.97);

/// Default theme: light paper workspace
pub fn theme(_state: &crate::state::AppState) -> Theme {
    Theme::Light
}

/// Style for floating workspace panels
pub fn panel_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(PANEL_BG)),
        border: Border {
            color: PANEL_BORDER,
            width: 1.0,
            radius: 10.0.into(),
        },
        text_color: Some(TEXT),
        shadow: iced::Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.08),
            offset: iced::Vector::new(0.0, 2.0),
            blur_radius: 8.0,
        },
        snap: false,
    }
}

/// Style for the round dark radial-wheel slot buttons
pub fn wheel_slot_style(
    active: bool,
    hovered: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, _status| {
        if active || hovered {
            button::Style {
                background: Some(Background::Color(WHEEL_ACCENT)),
                text_color: Color::WHITE,
                border: Border {
                    color: Color::WHITE,
                    width: 2.0,
                    radius: 20.0.into(),
                },
                shadow: Default::default(),
                snap: false,
            }
        } else {
            button::Style {
                background: Some(Background::Color(WHEEL_BG)),
                text_color: WHEEL_GLYPH,
                border: Border {
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.25),
                    width: 1.0,
                    radius: 20.0.into(),
                },
                shadow: iced::Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, 0.15),
                    offset: iced::Vector::new(0.0, 2.0),
                    blur_radius: 6.0,
                },
                snap: false,
            }
        }
    }
}

/// Style for round accent-highlighted buttons — replaced by inline styles in
/// view.rs; kept removed to avoid dead code.

/// Style for the round dark hub of the tool wheel (draggable, so it is a
/// container rather than a button)
pub fn wheel_hub_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(WHEEL_BG)),
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.25),
            width: 1.0,
            radius: 26.0.into(),
        },
        text_color: Some(WHEEL_GLYPH),
        shadow: iced::Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.18),
            offset: iced::Vector::new(0.0, 2.0),
            blur_radius: 6.0,
        },
        snap: false,
    }
}

/// Colourize a bundled Lucide glyph (they use `currentColor`)
pub fn icon_style(color: Color) -> impl Fn(&Theme, svg::Status) -> svg::Style {
    move |_theme, _status| svg::Style { color: Some(color) }
}

/// Convert a domain colour into an iced colour
pub fn to_iced(color: creative_domain::Color) -> Color {
    Color {
        r: color.r,
        g: color.g,
        b: color.b,
        a: color.a,
    }
}

/// Panel header style
pub fn panel_header_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.95, 0.93, 0.88, 0.95))),
        border: Border {
            color: PANEL_BORDER,
            width: 1.0,
            radius: 0.0.into(),
        },
        text_color: Some(TEXT),
        shadow: iced::Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.05),
            offset: iced::Vector::new(0.0, 1.0),
            blur_radius: 4.0,
        },
        snap: false,
    }
}

/// Panel section style (for selected properties)
pub fn panel_section_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.93, 0.90, 0.85, 0.9))),
        border: Border {
            color: PANEL_BORDER,
            width: 1.0,
            radius: 0.0.into(),
        },
        text_color: Some(TEXT),
        shadow: Default::default(),
        snap: false,
    }
}

/// Panel footer style (for bottom toolbar)
pub fn panel_footer_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.95, 0.93, 0.88, 0.95))),
        border: Border {
            color: PANEL_BORDER,
            width: 1.0,
            radius: 0.0.into(),
        },
        text_color: Some(TEXT),
        shadow: iced::Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.05),
            offset: iced::Vector::new(0.0, -1.0),
            blur_radius: 4.0,
        },
        snap: false,
    }
}

/// Error color for destructive actions
pub const ERROR: Color = Color::from_rgb8(0xE0, 0x3E, 0x3E);
