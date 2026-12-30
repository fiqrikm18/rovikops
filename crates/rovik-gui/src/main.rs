//! Rovik desktop client: project launcher, connection workspace, and
//! tmux-style split panes over SSH.
//!
//! The binary boots an iced daemon: the launcher window opens first, and
//! every opened project gets its own native window. All SSH work runs on the
//! daemon's tokio executor through the `bridge` module.

mod app;
mod bridge;
mod state;
mod terminal;
mod ui;
mod workspace;

use iced::Pixels;
use iced::font::Weight;

fn main() -> iced::Result {
    iced::daemon(app::boot, app::update, app::view)
        .title(app::title)
        .subscription(app::subscription)
        .theme(ui::theme::theme())
        // Settings must come before the font builders: `settings` replaces the
        // whole Settings value, including the font list.
        .settings(iced::Settings {
            default_text_size: Pixels(13.0),
            ..iced::Settings::default()
        })
        // IBM Plex Sans (variable weight axis) carries the UI chrome;
        // JetBrains Mono carries terminal grids and mono data.
        .font(include_bytes!("../assets/fonts/IBMPlexSansVariable.ttf"))
        .font(include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"))
        .font(include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf"))
        .font(include_bytes!("../assets/fonts/JetBrainsMono-Italic.ttf"))
        .font(include_bytes!(
            "../assets/fonts/JetBrainsMono-BoldItalic.ttf"
        ))
        // Lucide icon font (ISC, see assets/fonts/LUCIDE-LICENSE.txt): every
        // icon in the chrome is a glyph from this font, never a Unicode symbol.
        .font(iced_fonts::LUCIDE_FONT_BYTES)
        .default_font(ui::theme::ui_font(Weight::Normal))
        .run()
}
