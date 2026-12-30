//! View routing and the shared modal chrome.
//!
//! [`view`] picks the launcher or project-window view for a native window.
//! [`modal`] provides the dimmed-backdrop panel every overlay shares: the
//! backdrop can close on click, and the panel absorbs clicks so only its
//! own controls act.

pub mod dialogs;
pub mod icons;
pub mod keys;
pub mod launcher;
pub mod palette;
pub mod panes;
pub mod project;
pub mod terminal;
pub mod theme;
pub mod widgets;
pub mod wizard;

use iced::widget::{Stack, container, mouse_area};
use iced::{Color, Element, Fill, window};

use crate::app::{Message, OverlayMessage, ProjectMessage};
use crate::state::{AppState, ProjectWindow};

/// Wrap a project-window message for the target window.
pub fn project_message(window_id: window::Id, message: ProjectMessage) -> Message {
    Message::Project(window_id, message)
}

/// Wrap an overlay message for the target window.
pub fn overlay_message(window_id: window::Id, message: OverlayMessage) -> Message {
    Message::Project(window_id, ProjectMessage::Overlay(message))
}

/// Route one native window to its view.
pub fn view(state: &AppState, window_id: window::Id) -> Element<'_, Message> {
    if state.launcher_window == Some(window_id) && state.launcher.is_some() {
        return launcher::view(state);
    }
    if let Some(window) = state.window(window_id) {
        return project::view(state, window);
    }
    // A window that is closing or not ours yet: paint the app background.
    container("")
        .width(Fill)
        .height(Fill)
        .style(theme::panel(theme::BACKGROUND))
        .into()
}

/// The dimmed backdrop panel for an overlay.
///
/// `backdrop_close` is `Some` for dismissable overlays (palette, wizard,
/// picker) and `None` for prompts, which demand an explicit answer. The panel
/// is elevated: large radius, hairline border, and a soft shadow instead of a
/// heavy frame.
pub fn modal<'a>(
    width: f32,
    content: Element<'a, Message>,
    backdrop_close: Option<Message>,
) -> Element<'a, Message> {
    let panel = mouse_area(
        container(content)
            .width(width)
            .style(theme::elevated_panel(theme::SURFACE)),
    )
    .on_press(Message::Noop);

    let backdrop = container(panel)
        .width(Fill)
        .height(Fill)
        .center_x(Fill)
        .center_y(Fill)
        .style(theme::panel(Color {
            a: 0.62,
            ..Color::BLACK
        }));

    match backdrop_close {
        Some(close) => mouse_area(backdrop).on_press(close).into(),
        None => backdrop.into(),
    }
}

/// Layer the open overlay above the window content.
pub fn overlay_layer<'a>(
    state: &'a AppState,
    window: &'a ProjectWindow,
    overlay: &'a crate::state::Overlay,
    window_id: window::Id,
) -> Element<'a, Message> {
    let close = Some(Message::Project(window_id, ProjectMessage::CloseOverlay));
    match overlay {
        crate::state::Overlay::Wizard(wizard) => {
            modal(560.0, wizard::view(&window.state, wizard, window_id), close)
        }
        crate::state::Overlay::Palette(palette_state) => modal(
            520.0,
            palette::view(state, &window.state, palette_state, window_id),
            close,
        ),
        crate::state::Overlay::Picker(picker) => modal(
            460.0,
            dialogs::picker_view(state, &window.state, picker, window_id),
            close,
        ),
    }
}

/// The window root: content, plus the overlay and any pending prompt stacked
/// on top.
pub fn root<'a>(
    state: &'a AppState,
    window: &'a ProjectWindow,
    window_id: window::Id,
    content: Element<'a, Message>,
) -> Element<'a, Message> {
    let mut stack = Stack::new().push(content);
    if let Some(overlay) = &window.state.overlay {
        stack = stack.push(overlay_layer(state, window, overlay, window_id));
    }
    if let Some(prompt) = window.state.prompts.first() {
        stack = stack.push(modal(480.0, dialogs::prompt_view(prompt, window_id), None));
    }
    stack.into()
}
