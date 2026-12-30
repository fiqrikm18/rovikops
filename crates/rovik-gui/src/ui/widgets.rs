//! Shared interactive helpers: icon-only buttons with hover tooltips and
//! shortcut hints, keycap chips, status dots, and standard text buttons.
//!
//! Every secondary or utility action in the window builds from these helpers,
//! so icon sizing, hit-target geometry, tooltip styling, and hover/pressed/
//! disabled tints stay identical across the toolbar, sidebar, tabs, panes,
//! jobs tool window, and overlays.

use std::time::Duration;

use iced::widget::text::Wrapping;
use iced::widget::tooltip::{Position, Tooltip};
use iced::widget::{button, container, row, text};
use iced::{Alignment, Color, Element, Fill, Length, Padding, Theme};

use crate::ui::icons::{self, Glyph};
use crate::ui::theme;

/// How an icon-only button is tinted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconTone {
    /// Quiet neutral action.
    Neutral,
    /// Destructive action: danger text and a danger-tinted hover.
    Danger,
}

impl IconTone {
    fn style(self) -> fn(&Theme, button::Status) -> button::Style {
        match self {
            Self::Neutral => theme::ghost_button,
            Self::Danger => theme::danger_text_button,
        }
    }
}

/// Tooltip delay shared by every icon-only control, long enough that sweeping
/// the pointer across a toolbar does not flash labels.
const TOOLTIP_DELAY: Duration = Duration::from_millis(350);

/// Horizontal padding for primary actions (16 px, two grid steps).
const PRIMARY_PAD_X: f32 = 16.0;
/// Horizontal padding for secondary and ghost actions (12 px, one grid step).
const SECONDARY_PAD_X: f32 = 12.0;
/// Vertical padding shared by every text button (8 px, one grid step).
const TEXT_BUTTON_PAD_Y: f32 = 8.0;

/// A square, enabled icon-only button with a hover tooltip and optional
/// shortcut hint.
pub fn icon_button<'a, M: Clone + 'a>(
    glyph: Glyph,
    message: M,
    label: &str,
    shortcut: Option<&str>,
    tone: IconTone,
    size: f32,
) -> Element<'a, M> {
    icon_button_maybe(glyph, Some(message), label, shortcut, tone, size)
}

/// A square icon-only button; `None` renders the disabled style and ignores
/// clicks while keeping the hover tooltip.
///
/// The glyph is centred inside a fixed-size, zero-padding hit target so icons
/// stay optically aligned regardless of glyph bounds. `size` is the square
/// hit-target edge (`theme::COMPACT_BUTTON` or `theme::TOOLBAR_BUTTON`).
pub fn icon_button_maybe<'a, M: Clone + 'a>(
    glyph: Glyph,
    message: Option<M>,
    label: &str,
    shortcut: Option<&str>,
    tone: IconTone,
    size: f32,
) -> Element<'a, M> {
    let glyph_size = (size * 0.5).round().clamp(12.0, 16.0);
    let icon = container(icons::raw(glyph, glyph_size))
        .width(Fill)
        .height(Fill)
        .center_x(Fill)
        .center_y(Fill);
    let button = button(icon)
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .padding(0)
        .style(tone.style())
        .on_press_maybe(message);
    with_tooltip(button, label, shortcut, Position::Bottom)
}

/// A square button for the left tool-window stripe: a 2 px accent rail when
/// selected plus a glyph-centred hit target and right-side tooltip.
pub fn tool_window_button<'a, M: Clone + 'a>(
    glyph: Glyph,
    selected: bool,
    message: M,
    label: &str,
) -> Element<'a, M> {
    let indicator = container("")
        .width(Length::Fixed(2.0))
        .height(Fill)
        .style(theme::panel(if selected {
            theme::ACCENT
        } else {
            Color::TRANSPARENT
        }));
    let icon = container(icons::raw(glyph, 16.0))
        .width(Fill)
        .height(Fill)
        .center_x(Fill)
        .center_y(Fill);
    let target = button(icon)
        .width(Length::Fixed(theme::TOOL_WINDOW_STRIPE_WIDTH - 2.0))
        .height(Length::Fixed(theme::TOOL_WINDOW_STRIPE_WIDTH))
        .padding(0)
        .style(theme::tool_window_button(selected))
        .on_press(message);
    let stripe_row = row![indicator, target]
        .width(Length::Fixed(theme::TOOL_WINDOW_STRIPE_WIDTH))
        .height(Length::Fixed(theme::TOOL_WINDOW_STRIPE_WIDTH))
        .align_y(Alignment::Center);
    with_tooltip(stripe_row, label, None, Position::Right)
}

/// A 40 px rounded badge carrying a single glyph, shared by every centered
/// empty, disconnected, or loading state.
pub fn icon_badge<'a, M: 'a>(glyph: Glyph, color: Color) -> Element<'a, M> {
    const SIZE: f32 = 40.0;
    container(icons::icon(glyph, 18.0, color))
        .width(Length::Fixed(SIZE))
        .height(Length::Fixed(SIZE))
        .center_x(Length::Fixed(SIZE))
        .center_y(Length::Fixed(SIZE))
        .style(theme::icon_badge)
        .into()
}

/// A standard primary action button: solid accent fill, medium label.
pub fn primary_button<'a, M: Clone + 'a>(label: &str, message: M) -> Element<'a, M> {
    button(text(label.to_owned()).size(12.5).font(theme::ui_medium()))
        .style(theme::primary_button)
        .padding(Padding::from([TEXT_BUTTON_PAD_Y, PRIMARY_PAD_X]))
        .on_press(message)
        .into()
}

/// A standard secondary button: raised surface with a hairline border.
pub fn secondary_button<'a, M: Clone + 'a>(label: &str, message: M) -> Element<'a, M> {
    button(text(label.to_owned()).size(12.5))
        .style(theme::secondary_button)
        .padding(Padding::from([TEXT_BUTTON_PAD_Y, SECONDARY_PAD_X]))
        .on_press(message)
        .into()
}

/// A standard quiet button: transparent until hovered.
pub fn ghost_button<'a, M: Clone + 'a>(label: &str, message: M) -> Element<'a, M> {
    button(text(label.to_owned()).size(12.5))
        .style(theme::ghost_button)
        .padding(Padding::from([TEXT_BUTTON_PAD_Y, SECONDARY_PAD_X]))
        .on_press(message)
        .into()
}

/// An inline error banner with a danger-tinted fill, matching hairline, and a
/// warning icon. The message wraps rather than overflowing narrow dialogs.
pub fn error_message<'a, M: 'a>(message: &str) -> Element<'a, M> {
    let content = row![
        icons::icon(Glyph::Failed, 13.0, theme::DANGER),
        text(message.to_owned())
            .size(11.5)
            .color(theme::DANGER)
            .wrapping(Wrapping::WordOrGlyph)
            .width(Fill),
    ]
    .spacing(theme::SPACE_2)
    .align_y(Alignment::Center);
    container(content)
        .width(Fill)
        .padding(Padding::from([theme::SPACE_2, theme::SPACE_3]))
        .style(theme::error_banner)
        .into()
}

/// Wrap `content` in the shared dark tooltip; a shortcut is rendered as a
/// keycap chip beside the label.
pub fn with_tooltip<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    label: &str,
    shortcut: Option<&str>,
    position: Position,
) -> Element<'a, M> {
    let mut tip = row![text(label.to_owned()).size(11.0).color(theme::TEXT)].spacing(8.0);
    if let Some(shortcut) = shortcut {
        tip = tip.push(kbd(shortcut));
    }
    Tooltip::new(content, tip, position)
        .gap(6)
        .padding(6.0)
        .delay(TOOLTIP_DELAY)
        .style(theme::tooltip_panel)
        .into()
}

/// A keycap chip for shortcut hints: monospace on a sunken hairline pill.
pub fn kbd<'a, M: 'a>(label: &str) -> Element<'a, M> {
    container(
        text(label.to_owned())
            .size(10.0)
            .font(theme::mono_font())
            .color(theme::TEXT_MUTED),
    )
    .padding([2.0, 5.0])
    .style(theme::kbd_panel)
    .into()
}

/// A keycap chip carrying a Lucide glyph, for arrow-navigation hints.
pub fn kbd_glyph<'a, M: 'a>(glyph: Glyph) -> Element<'a, M> {
    container(icons::raw(glyph, 10.0).color(theme::TEXT_MUTED))
        .padding([2.0, 5.0])
        .style(theme::kbd_panel)
        .into()
}

/// A filled status dot, centred in a fixed `size` square so rows with and
/// without a tag align on the same baseline.
pub fn status_dot<'a, M: 'a>(color: Color, size: f32) -> Element<'a, M> {
    let diameter = (size * 0.5).max(4.0);
    let dot = container("")
        .width(Length::Fixed(diameter))
        .height(Length::Fixed(diameter))
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(color)),
            border: iced::Border {
                radius: theme::RADIUS_FULL.into(),
                ..iced::Border::default()
            },
            ..container::Style::default()
        });
    container(dot)
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .center_x(Length::Fixed(size))
        .center_y(Length::Fixed(size))
        .into()
}
