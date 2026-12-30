//! The command palette (`Ctrl+K`): a filterable list of workspace actions
//! and connection targets styled as a Search Everywhere-style popup. Bound
//! actions show their shortcut inline; the search row and hint footer sit on
//! the editor canvas tone above and below the result list.

use iced::widget::Scrollable;
use iced::widget::{Id, button, column, container, row, space, text, text_input};
use iced::window;
use iced::{Alignment, Element, Fill, Padding};

use crate::app::{Message, OverlayMessage, PaletteMessage};
use crate::state::{AppState, ConnectTarget, PaletteAction, PaletteState, ProjectState};
use crate::ui::icons::{self, Glyph};
use crate::ui::overlay_message;
use crate::ui::theme::{self, TEXT, TEXT_FAINT, TEXT_MUTED};
use crate::ui::widgets;

/// The palette's icon for an action row.
fn action_glyph(action: &PaletteAction) -> Glyph {
    match action {
        PaletteAction::NewConnection => Glyph::Plus,
        PaletteAction::NewTab => Glyph::SquarePlus,
        PaletteAction::CloseTab => Glyph::Close,
        PaletteAction::SplitRight => Glyph::SplitRight,
        PaletteAction::SplitBottom => Glyph::SplitBottom,
        PaletteAction::Zoom => Glyph::Maximize,
        PaletteAction::ClosePane => Glyph::Close,
        PaletteAction::ToggleDrawer => Glyph::PanelBottom,
        PaletteAction::MoveTabToWindow => Glyph::Window,
        PaletteAction::Connect(_) => Glyph::Server,
    }
}

/// The palette's view.
pub fn view<'a>(
    state: &'a AppState,
    p: &'a ProjectState,
    palette: &'a PaletteState,
    window_id: window::Id,
) -> Element<'a, Message> {
    let actions = action_list(state, p, &palette.query);
    let selected = palette.selected.min(actions.len().saturating_sub(1));

    let list: Element<'a, Message> = if actions.is_empty() {
        let empty = column![
            widgets::icon_badge(Glyph::Search, TEXT_FAINT),
            text("No matching commands").size(12.0).color(TEXT_FAINT),
        ]
        .spacing(theme::SPACE_3)
        .align_x(Alignment::Center);
        container(empty)
            .width(Fill)
            .height(280.0)
            .center_x(Fill)
            .center_y(Fill)
            .into()
    } else {
        let mut list = column![].spacing(2.0).width(Fill);
        for (index, (label, action)) in actions.iter().enumerate() {
            let active = index == selected;
            let mut content = row![
                icons::icon(
                    action_glyph(action),
                    14.0,
                    if active { TEXT } else { TEXT_MUTED },
                ),
                text(label.clone()).size(13.0).color(TEXT),
                space::horizontal(),
            ]
            .spacing(theme::SPACE_2)
            .align_y(Alignment::Center);
            if let Some(hint) = action.shortcut_hint() {
                content = content.push(
                    text(hint)
                        .size(10.0)
                        .font(theme::mono_font())
                        .color(TEXT_FAINT),
                );
            }
            list = list.push(
                button(content)
                    .style(move |palette_theme, status| {
                        theme::row_button(palette_theme, status, active)
                    })
                    .width(Fill)
                    .padding(Padding {
                        top: 6.0,
                        right: theme::SPACE_2,
                        bottom: 6.0,
                        left: theme::SPACE_2,
                    })
                    .on_press(overlay_message(
                        window_id,
                        OverlayMessage::Palette(PaletteMessage::Activate(index)),
                    )),
            );
        }
        Scrollable::new(container(list).padding(Padding {
            top: 5.0,
            right: 5.0,
            bottom: 5.0,
            left: 5.0,
        }))
        .id(Id::new("palette-list"))
        .direction(theme::vertical_scrollbar())
        .style(theme::scrollable_style)
        .height(280.0)
        .width(Fill)
        .into()
    };

    let search_row = container(
        row![
            icons::icon(Glyph::Search, 14.0, TEXT_MUTED),
            text_input("Search commands or connections", &palette.query)
                .on_input(move |value| {
                    overlay_message(
                        window_id,
                        OverlayMessage::Palette(PaletteMessage::QueryChanged(value)),
                    )
                })
                .style(theme::palette_search_input)
                .size(13.0)
                .padding([3.0, 0.0])
                .width(Fill),
        ]
        .spacing(theme::SPACE_2)
        .align_y(Alignment::Center),
    )
    .width(Fill)
    .padding(Padding {
        top: theme::SPACE_2,
        right: theme::SPACE_3,
        bottom: theme::SPACE_2,
        left: theme::SPACE_3,
    })
    .style(theme::palette_search_bar);

    let hints = row![
        row![
            widgets::kbd_glyph(Glyph::ArrowUp),
            widgets::kbd_glyph(Glyph::ArrowDown),
            text("navigate").size(11.0).color(TEXT_MUTED),
        ]
        .spacing(theme::SPACE_1)
        .align_y(Alignment::Center),
        row![
            widgets::kbd("Enter"),
            text("run").size(11.0).color(TEXT_MUTED),
        ]
        .spacing(theme::SPACE_1)
        .align_y(Alignment::Center),
        row![
            widgets::kbd("Esc"),
            text("close").size(11.0).color(TEXT_MUTED),
        ]
        .spacing(theme::SPACE_1)
        .align_y(Alignment::Center),
    ]
    .spacing(theme::SPACE_3)
    .align_y(Alignment::Center);

    let footer = container(hints)
        .width(Fill)
        .padding(Padding {
            top: 6.0,
            right: theme::SPACE_3,
            bottom: 6.0,
            left: theme::SPACE_3,
        })
        .style(theme::palette_footer);

    container(
        column![
            search_row,
            container("")
                .height(1.0)
                .width(Fill)
                .style(theme::panel(theme::BORDER)),
            list,
            container("")
                .height(1.0)
                .width(Fill)
                .style(theme::panel(theme::BORDER)),
            footer,
        ]
        .width(Fill),
    )
    .padding(1.0)
    .width(Fill)
    .into()
}

/// The palette actions for a query: static workspace commands first, then
/// every connection and SSH config alias.
///
/// The app recomputes this list with the same inputs when activating an
/// entry, so indices always agree with what the view showed.
pub fn action_list(
    state: &AppState,
    p: &ProjectState,
    query: &str,
) -> Vec<(String, PaletteAction)> {
    let mut actions: Vec<(String, PaletteAction)> = Vec::new();
    for action in [
        PaletteAction::NewConnection,
        PaletteAction::NewTab,
        PaletteAction::CloseTab,
        PaletteAction::SplitRight,
        PaletteAction::SplitBottom,
        PaletteAction::Zoom,
        PaletteAction::ClosePane,
        PaletteAction::ToggleDrawer,
        PaletteAction::MoveTabToWindow,
    ] {
        if let Some(label) = action.static_label() {
            actions.push((label.to_owned(), action));
        }
    }

    if let Some(store) = &state.store {
        for connection in store.inventory.connections_for(p.project_id) {
            actions.push((
                format!("Connect: {}", connection.name),
                PaletteAction::Connect(ConnectTarget::Saved(connection.id)),
            ));
        }
    }
    for alias in &p.ssh_aliases {
        actions.push((
            format!("Connect: {alias}"),
            PaletteAction::Connect(ConnectTarget::Alias(alias.clone())),
        ));
    }

    if query.trim().is_empty() {
        return actions;
    }
    let query = query.to_lowercase();
    actions
        .into_iter()
        .filter(|(label, _)| label.to_lowercase().contains(&query))
        .collect()
}
