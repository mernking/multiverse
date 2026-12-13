//! Multiverse — desktop application entry point.
//!
//! Iced workspace shell around the shared creative engine: a full-window
//! canvas with floating tool, layer and colour panels, Concepts-style.
//!
//! Launch sequence: a small frameless transparent window shows the app
//! icon rotating (the splash intro in `view.rs`); when it settles, the
//! same window is resized, decorated and centred into the main window.

mod canvas_view;
mod copic;
mod icons;
mod message;
mod radial;
mod state;
mod subscription;
mod theme;
mod thumb;
mod update;
mod view;

use state::AppState;

/// Decode the bundled PNG into a window icon (taskbar/dock icon).
fn app_window_icon() -> Option<iced::window::Icon> {
    iced::window::icon::from_file_data(include_bytes!("../../../resources/icon.png"), None).ok()
}

pub fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .init();

    iced::application(AppState::new, update::update, view::view)
        .title("Multiverse")
        .theme(theme::theme)
        .subscription(subscription::subscription)
        .style(|state: &AppState, _theme: &iced::Theme| {
            if state.splash.is_some() {
                // Fully transparent splash window (icon floats over the desktop)
                iced::theme::Style {
                    background_color: iced::Color::TRANSPARENT,
                    text_color: iced::Color::TRANSPARENT,
                }
            } else {
                iced::theme::Style {
                    background_color: iced::Color::WHITE,
                    text_color: iced::Color::BLACK,
                }
            }
        })
        .window(iced::window::Settings {
            size: iced::Size::new(360.0, 360.0),
            position: iced::window::Position::Centered,
            decorations: false,
            transparent: true,
            resizable: false,
            icon: app_window_icon(),
            ..Default::default()
        })
        .run()
}
