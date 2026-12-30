//! The pane grid: split-tree rendering, pane title bars, and empty-pane
//! bodies. Splitting, dragging, and resizing are pane-grid interactions that
//! arrive as [`ProjectMessage`]s.

use iced::widget::pane_grid::{Axis, Content, Controls, Pane, PaneGrid, TitleBar};
use iced::widget::{button, column, container, row, text};
use iced::{Alignment, Element, Fill, Length, Padding, window};

use crate::app::{Message, ProjectMessage};
use crate::state::{PaletteAction, ProjectState};
use crate::terminal::TermStatus;
use crate::ui::icons::{self, Glyph};
use crate::ui::terminal;
use crate::ui::theme::{self, PANE_SPACING, TERM_BACKGROUND};
use crate::ui::widgets::{self, IconTone};
use crate::workspace::{PaneContent, PaneSlot};

/// The active tab's pane grid, inset from the viewport edge by the standard
/// pane gutter and painted on the canvas base.
pub fn view(p: &ProjectState, window_id: window::Id) -> Element<'_, Message> {
    let Some(tab) = p.tab() else {
        return container("").width(Fill).height(Fill).into();
    };

    // The title bar has no explicit height in iced; padding the compact
    // controls down to PANE_TITLE_HEIGHT keeps every pane header on one rhythm.
    let title_padding_y = (theme::PANE_TITLE_HEIGHT - theme::COMPACT_BUTTON) / 2.0;
    let grid = PaneGrid::new(&tab.panes, move |pane, slot, maximized| {
        let focused = tab.focused == Some(pane);
        let content = match &slot.content {
            PaneContent::Empty { target } => {
                empty_body(target.as_deref(), slot.id, focused, window_id)
            }
            PaneContent::SshTerminal(session) => {
                terminal::view(session, slot.id, focused, window_id)
            }
        };
        Content::new(content).title_bar(
            TitleBar::new(pane_title(slot))
                .controls(Controls::new(pane_controls(pane, maximized, window_id)))
                .always_show_controls()
                .padding(Padding {
                    top: title_padding_y,
                    right: theme::SPACE_2,
                    bottom: title_padding_y,
                    left: 10.0,
                })
                .style(theme::pane_title_bar),
        )
    })
    .spacing(PANE_SPACING)
    .min_size(120.0)
    .style(theme::pane_grid_style)
    .on_click(move |pane| Message::Project(window_id, ProjectMessage::PaneClicked(pane)))
    .on_drag(move |event| Message::Project(window_id, ProjectMessage::PaneDragged(event)))
    .on_resize(PANE_SPACING + 6.0, move |event| {
        Message::Project(window_id, ProjectMessage::PaneResized(event))
    })
    .width(Fill)
    .height(Fill);

    container(grid)
        .width(Fill)
        .height(Fill)
        .padding(PANE_SPACING)
        .style(theme::panel(theme::BACKGROUND))
        .into()
}

/// The title bar content: a status icon, the pane label, and (when a saved
/// connection renamed the session) the literal target in muted monospace.
fn pane_title(slot: &PaneSlot) -> Element<'_, Message> {
    let (glyph, glyph_color, title, target) = match &slot.content {
        PaneContent::Empty { target } => (
            Glyph::Disconnected,
            theme::TEXT_FAINT,
            target.clone().unwrap_or_else(|| String::from("Empty pane")),
            None,
        ),
        PaneContent::SshTerminal(session) => {
            let (glyph, color) = match session.status {
                TermStatus::Connected => (Glyph::Connected, theme::SUCCESS),
                TermStatus::Connecting => (Glyph::Connecting, theme::WARNING),
                TermStatus::Failed(_) => (Glyph::Failed, theme::DANGER),
                TermStatus::Closed => (Glyph::Disconnected, theme::TEXT_MUTED),
            };
            match &session.saved {
                Some(saved) => (
                    glyph,
                    color,
                    saved.name.clone(),
                    Some(session.target.clone()),
                ),
                None => (glyph, color, session.target.clone(), None),
            }
        }
    };

    let mut content = row![
        icons::icon(glyph, 12.0, glyph_color),
        text(theme::truncate(&title, 40))
            .size(12.0)
            .font(theme::ui_medium())
            .color(theme::TEXT),
    ]
    .spacing(6.0)
    .align_y(Alignment::Center);
    if let Some(target) = target {
        content = content.push(
            text(theme::truncate(&target, 32))
                .size(10.5)
                .font(theme::mono_font())
                .color(theme::TEXT_MUTED),
        );
    }
    content.into()
}

/// The title bar's split, zoom/restore, and close controls: icon-only buttons
/// with tooltips and keyboard shortcut hints.
fn pane_controls(pane: Pane, maximized: bool, window_id: window::Id) -> Element<'static, Message> {
    let split_right = widgets::icon_button(
        Glyph::SplitRight,
        Message::Project(
            window_id,
            ProjectMessage::SplitPane {
                pane,
                axis: Axis::Vertical,
            },
        ),
        "Split right",
        PaletteAction::SplitRight.shortcut_hint(),
        IconTone::Neutral,
        theme::COMPACT_BUTTON,
    );
    let split_bottom = widgets::icon_button(
        Glyph::SplitBottom,
        Message::Project(
            window_id,
            ProjectMessage::SplitPane {
                pane,
                axis: Axis::Horizontal,
            },
        ),
        "Split bottom",
        PaletteAction::SplitBottom.shortcut_hint(),
        IconTone::Neutral,
        theme::COMPACT_BUTTON,
    );
    let zoom = widgets::icon_button(
        if maximized {
            Glyph::Restore
        } else {
            Glyph::Maximize
        },
        Message::Project(window_id, ProjectMessage::ZoomPane(pane)),
        if maximized {
            "Restore pane"
        } else {
            "Zoom pane"
        },
        PaletteAction::Zoom.shortcut_hint(),
        IconTone::Neutral,
        theme::COMPACT_BUTTON,
    );
    let close = widgets::icon_button(
        Glyph::Close,
        Message::Project(window_id, ProjectMessage::PaneClose(pane)),
        "Close pane",
        PaletteAction::ClosePane.shortcut_hint(),
        IconTone::Danger,
        theme::COMPACT_BUTTON,
    );

    row![split_right, split_bottom, zoom, close]
        .spacing(2.0)
        .align_y(Alignment::Center)
        .into()
}

/// The empty/disconnected pane body: a centered badge, title, monospace
/// target hint, one-line explanation, and a single primary Connect action.
fn empty_body<'a>(
    target: Option<&'a str>,
    slot: crate::workspace::PaneId,
    focused: bool,
    window_id: window::Id,
) -> Element<'a, Message> {
    let badge = container(icons::icon(Glyph::Disconnected, 20.0, theme::TEXT_MUTED))
        .width(Length::Fixed(44.0))
        .height(Length::Fixed(44.0))
        .center_x(Length::Fixed(44.0))
        .center_y(Length::Fixed(44.0))
        .style(theme::icon_badge);

    let title = if target.is_some() {
        "Not connected"
    } else {
        "Empty pane"
    };
    let hint = if target.is_some() {
        "Reconnect to this host or pick another connection."
    } else {
        "Pick a connection to open a terminal in this pane."
    };

    let mut content = column![
        badge,
        text(title)
            .size(14.0)
            .font(theme::ui_medium())
            .color(theme::TEXT),
    ]
    .spacing(theme::SPACE_2)
    .align_x(Alignment::Center);

    if let Some(target) = target {
        content = content.push(
            text(theme::truncate(target, 48))
                .size(12.0)
                .font(theme::mono_font())
                .color(theme::TEXT_MUTED)
                .align_x(Alignment::Center),
        );
    }

    content = content
        .push(
            text(hint)
                .size(11.5)
                .color(theme::TEXT_FAINT)
                .align_x(Alignment::Center),
        )
        .push(
            button(text("Connect").size(12.5).font(theme::ui_medium()))
                .style(theme::primary_button)
                .padding(Padding {
                    top: 8.0,
                    right: 20.0,
                    bottom: 8.0,
                    left: 20.0,
                })
                .on_press(Message::Project(
                    window_id,
                    ProjectMessage::OpenPicker(slot),
                )),
        );

    container(content)
        .width(Fill)
        .height(Fill)
        .center_x(Fill)
        .center_y(Fill)
        .padding(Padding::from([theme::SPACE_5, theme::SPACE_5]))
        .style(theme::pane_body(focused, TERM_BACKGROUND))
        .into()
}
