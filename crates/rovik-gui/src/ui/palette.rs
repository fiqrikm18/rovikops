//! The command palette (`Ctrl+K`): a filterable list of workspace actions
//! and connection targets. Bound actions show their shortcut right-aligned.

use iced::widget::scrollable::Scrollable;
use iced::widget::{Id, button, column, container, row, space, text, text_input};
use iced::window;
use iced::{Element, Fill};

use crate::app::{Message, OverlayMessage, PaletteMessage};
use crate::state::{AppState, ConnectTarget, PaletteAction, PaletteState, ProjectState};
use crate::ui::overlay_message;
use crate::ui::theme::{self, TEXT, TEXT_FAINT};

/// The palette's view.
pub fn view<'a>(
    state: &'a AppState,
    p: &'a ProjectState,
    palette: &'a PaletteState,
    window_id: window::Id,
) -> Element<'a, Message> {
    let actions = action_list(state, p, &palette.query);
    let selected = palette.selected.min(actions.len().saturating_sub(1));

    let mut list = column![].spacing(2.0);
    for (index, (label, action)) in actions.iter().enumerate() {
        let active = index == selected;
        let mut content = row![
            text(label.clone()).size(12.5).color(TEXT),
            space::horizontal(),
        ]
        .spacing(12.0);
        if let Some(hint) = action.shortcut_hint() {
            content = content.push(
                text(hint.to_owned())
                    .size(10.5)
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
                .padding([6.0, 10.0])
                .on_press(overlay_message(
                    window_id,
                    OverlayMessage::Palette(PaletteMessage::Activate(index)),
                )),
        );
    }
    if actions.is_empty() {
        list = list.push(text("No matching commands").size(12.0).color(TEXT_FAINT));
    }

    column![
        text_input("Run a command…", &palette.query)
            .on_input(move |value| {
                overlay_message(
                    window_id,
                    OverlayMessage::Palette(PaletteMessage::QueryChanged(value)),
                )
            })
            .style(theme::input_style)
            .padding([8.0, 12.0]),
        container("")
            .height(1.0)
            .width(Fill)
            .style(theme::panel(theme::BORDER)),
        Scrollable::new(list)
            .id(Id::new("palette-list"))
            .height(280.0)
            .width(Fill),
        row![
            text("↑↓ navigate").size(11.0).color(TEXT_FAINT),
            text("Enter run").size(11.0).color(TEXT_FAINT),
            text("Esc close").size(11.0).color(TEXT_FAINT),
        ]
        .spacing(14.0),
    ]
    .spacing(10.0)
    .padding(14.0)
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
