//! The pane grid: split-tree rendering, pane title bars, and empty-pane
//! bodies. Splitting, dragging, and resizing are pane-grid interactions that
//! arrive as [`ProjectMessage`]s.

use iced::widget::pane_grid::{Axis, Content, Controls, Pane, PaneGrid, TitleBar};
use iced::widget::{button, column, container, row, text};
use iced::window;
use iced::{Element, Fill};

use crate::app::{Message, ProjectMessage};
use crate::state::ProjectState;
use crate::terminal::TermStatus;
use crate::ui::terminal;
use crate::ui::theme::{self, PANE_SPACING, TERM_BACKGROUND, TEXT, TEXT_MUTED};
use crate::workspace::{PaneContent, PaneSlot};

/// The active tab's pane grid.
pub fn view(p: &ProjectState, window_id: window::Id) -> Element<'_, Message> {
    let Some(tab) = p.tab() else {
        return container("").width(Fill).height(Fill).into();
    };

    PaneGrid::new(&tab.panes, |pane, slot, _maximized| {
        let focused = tab.focused == Some(pane);
        let content = match &slot.content {
            PaneContent::Empty { target } => empty_body(target.as_deref(), slot.id, window_id),
            PaneContent::SshTerminal(session) => {
                terminal::view(session, slot.id, focused, window_id)
            }
        };
        Content::new(content).title_bar(
            TitleBar::new(pane_title(slot))
                .controls(Controls::new(pane_controls(pane, window_id)))
                .padding([4.0, 10.0]),
        )
    })
    .spacing(PANE_SPACING)
    .min_size(120.0)
    .on_click(move |pane| Message::Project(window_id, ProjectMessage::PaneClicked(pane)))
    .on_drag(move |event| Message::Project(window_id, ProjectMessage::PaneDragged(event)))
    .on_resize(PANE_SPACING + 6.0, move |event| {
        Message::Project(window_id, ProjectMessage::PaneResized(event))
    })
    .width(Fill)
    .height(Fill)
    .into()
}

/// The title bar content: a status glyph plus the pane's label.
fn pane_title(slot: &PaneSlot) -> Element<'_, Message> {
    let (glyph, glyph_color, title) = match &slot.content {
        PaneContent::Empty { target } => (
            "○",
            theme::TEXT_FAINT,
            target.clone().unwrap_or_else(|| String::from("Empty pane")),
        ),
        PaneContent::SshTerminal(session) => {
            let (glyph, color) = match session.status {
                TermStatus::Connected => ("●", theme::SUCCESS),
                TermStatus::Connecting => ("●", theme::WARNING),
                TermStatus::Failed(_) => ("×", theme::DANGER),
                TermStatus::Closed => ("●", TEXT_MUTED),
            };
            let title = session
                .saved
                .as_ref()
                .map(|saved| saved.name.clone())
                .unwrap_or_else(|| session.target.clone());
            (glyph, color, title)
        }
    };

    row![
        text(glyph).size(9.0).color(glyph_color),
        text(title).size(11.5).color(TEXT),
    ]
    .spacing(7.0)
    .into()
}

/// The title bar's split, zoom, and close controls.
fn pane_controls(pane: Pane, window_id: window::Id) -> Element<'static, Message> {
    let icon = |glyph: &str, message| {
        button(text(glyph.to_owned()).size(11.0))
            .style(theme::ghost_button)
            .padding([1.0, 5.0])
            .on_press(message)
    };
    let split_right = icon(
        "⇔",
        Message::Project(
            window_id,
            ProjectMessage::SplitPane {
                pane,
                axis: Axis::Vertical,
            },
        ),
    );
    let split_bottom = icon(
        "⇕",
        Message::Project(
            window_id,
            ProjectMessage::SplitPane {
                pane,
                axis: Axis::Horizontal,
            },
        ),
    );
    let zoom = icon(
        "□",
        Message::Project(window_id, ProjectMessage::ZoomPane(pane)),
    );
    let close = icon(
        "×",
        Message::Project(window_id, ProjectMessage::PaneClose(pane)),
    );

    row![split_right, split_bottom, zoom, close]
        .spacing(2.0)
        .into()
}

/// The empty-pane placeholder: a hint, the saved target when known, and the
/// button that opens the picker.
fn empty_body<'a>(
    target: Option<&'a str>,
    slot: crate::workspace::PaneId,
    window_id: window::Id,
) -> Element<'a, Message> {
    let mut body = column![
        text(if target.is_some() {
            "Not connected"
        } else {
            "Empty pane"
        })
        .size(12.5)
        .color(TEXT_MUTED),
    ]
    .spacing(6.0);
    if let Some(target) = target {
        body = body.push(
            text(target.to_owned())
                .size(11.5)
                .font(theme::mono_font())
                .color(theme::TEXT_FAINT),
        );
    }
    body = body.push(
        button(text("Connect…").size(12.5))
            .style(theme::secondary_button)
            .padding([6.0, 14.0])
            .on_press(Message::Project(
                window_id,
                ProjectMessage::OpenPicker(slot),
            )),
    );

    container(column![body].spacing(10.0))
        .center_x(Fill)
        .center_y(Fill)
        .width(Fill)
        .height(Fill)
        .style(|_| container::Style {
            background: Some(iced::Background::Color(TERM_BACKGROUND)),
            border: iced::Border {
                radius: theme::RADIUS_MD.into(),
                ..iced::Border::default()
            },
            ..container::Style::default()
        })
        .into()
}
