//! The bridge prompt dialogs and the empty-pane connection picker.

use iced::font::Weight;
use iced::widget::scrollable::Scrollable;
use iced::widget::{Id, button, column, container, row, space, text, text_input};
use iced::window;
use iced::{Element, Fill};

use crate::app::{self, Message, OverlayMessage, PickerMessage, ProjectMessage, PromptMessage};
use crate::bridge::PromptKind;
use crate::state::{AppState, ConnectionPickerState, ProjectState, PromptState};
use crate::ui::overlay_message;
use crate::ui::theme::{self, TEXT, TEXT_FAINT, TEXT_MUTED};

/// The prompt dialog for the oldest pending request.
pub fn prompt_view<'a>(prompt: &'a PromptState, window_id: window::Id) -> Element<'a, Message> {
    let send =
        move |message: PromptMessage| Message::Project(window_id, ProjectMessage::Prompt(message));

    let (title, body) = match &prompt.request.kind {
        PromptKind::Password { user, host } => (
            String::from("Password required"),
            column![
                text(format!("Enter the password for {user}@{host}.")).size(12.5),
                answer_input(&prompt.inputs, 0, true, "Password", window_id),
            ]
            .spacing(12.0),
        ),
        PromptKind::Passphrase { path } => (
            String::from("Passphrase required"),
            column![
                text("Enter the passphrase for the private key at").size(12.5),
                text(path.to_owned())
                    .size(11.5)
                    .font(theme::mono_font())
                    .color(TEXT_MUTED),
                answer_input(&prompt.inputs, 0, true, "Passphrase", window_id),
            ]
            .spacing(8.0),
        ),
        PromptKind::KeyboardInteractive { challenge } => {
            let mut body = column![].spacing(12.0);
            if !challenge.instructions.is_empty() {
                body = body.push(
                    text(challenge.instructions.clone())
                        .size(12.0)
                        .color(TEXT_MUTED),
                );
            }
            for (index, field) in challenge.prompts.iter().enumerate() {
                body = body.push(
                    column![
                        text(field.text.clone()).size(11.5).color(TEXT_MUTED),
                        answer_input(&prompt.inputs, index, !field.echo, "Response", window_id),
                    ]
                    .spacing(5.0),
                );
            }
            (String::from("Keyboard-interactive authentication"), body)
        }
        PromptKind::HostKey {
            host,
            port,
            algorithm,
            fingerprint,
        } => (
            String::from("Unknown host key"),
            column![
                text("The server presented a key that is not in your known_hosts file.").size(12.5),
                container(
                    column![
                        detail_row("Host", &format!("{host}:{port}")),
                        detail_row("Algorithm", algorithm),
                        detail_row("Fingerprint", fingerprint),
                    ]
                    .spacing(6.0),
                )
                .padding(12.0)
                .width(Fill)
                .style(theme::panel(theme::SURFACE_INPUT)),
                text("Trust it only if you expect this key. Trusting appends it to known_hosts.")
                    .size(11.5)
                    .color(TEXT_MUTED),
            ]
            .spacing(12.0),
        ),
    };

    let mut footer = row![space::horizontal()].spacing(8.0);
    match &prompt.request.kind {
        PromptKind::HostKey { .. } => {
            footer = footer
                .push(
                    button(text("Reject").size(12.5))
                        .style(theme::secondary_button)
                        .padding([7.0, 14.0])
                        .on_press(send(PromptMessage::RejectHostKey)),
                )
                .push(
                    button(
                        text("Trust")
                            .size(12.5)
                            .font(theme::ui_font(Weight::Medium)),
                    )
                    .style(theme::primary_button)
                    .padding([7.0, 14.0])
                    .on_press(send(PromptMessage::AcceptHostKey)),
                );
        }
        _ => {
            footer = footer.push(
                button(text("OK").size(12.5).font(theme::ui_font(Weight::Medium)))
                    .style(theme::primary_button)
                    .padding([7.0, 16.0])
                    .on_press(send(PromptMessage::Submit)),
            );
        }
    }
    footer = footer.push(
        button(text("Cancel").size(12.5))
            .style(theme::ghost_button)
            .padding([7.0, 12.0])
            .on_press(send(PromptMessage::Cancel)),
    );

    column![
        text(title)
            .size(15.5)
            .font(theme::ui_font(Weight::Semibold))
            .color(TEXT),
        container("")
            .height(1.0)
            .width(Fill)
            .style(theme::panel(theme::BORDER)),
        body,
        footer,
    ]
    .spacing(14.0)
    .padding(20.0)
    .width(Fill)
    .into()
}

/// One prompt answer input.
fn answer_input<'a>(
    inputs: &'a [String],
    index: usize,
    secure: bool,
    placeholder: &str,
    window_id: window::Id,
) -> Element<'a, Message> {
    let value = inputs.get(index).cloned().unwrap_or_default();
    let input = text_input(placeholder, &value)
        .on_input(move |input| {
            Message::Project(
                window_id,
                ProjectMessage::Prompt(PromptMessage::InputChanged(index, input)),
            )
        })
        .on_submit(Message::Project(
            window_id,
            ProjectMessage::Prompt(PromptMessage::Submit),
        ))
        .style(theme::input_style)
        .padding([7.0, 11.0]);
    if secure {
        input.secure(true).into()
    } else {
        input.into()
    }
}

/// A label/value pair for host-key details; the value is literal key data,
/// so it renders monospace.
fn detail_row(label: &str, value: &str) -> Element<'static, Message> {
    row![
        text(label.to_owned())
            .size(11.0)
            .color(TEXT_MUTED)
            .width(88.0),
        text(value.to_owned())
            .size(11.0)
            .font(theme::mono_font())
            .color(TEXT),
    ]
    .spacing(10.0)
    .into()
}

/// The empty-pane connection picker.
pub fn picker_view<'a>(
    state: &'a AppState,
    p: &'a ProjectState,
    picker: &'a ConnectionPickerState,
    window_id: window::Id,
) -> Element<'a, Message> {
    let send =
        move |message: PickerMessage| overlay_message(window_id, OverlayMessage::Picker(message));
    let entries = app::picker_entries(state, p, &picker.filter);
    let selected = picker.selected.min(entries.len().saturating_sub(1));

    let mut list = column![].spacing(2.0);
    for (index, (label, sub, _)) in entries.iter().enumerate() {
        let active = index == selected;
        list = list.push(
            button(
                row![
                    text(label.clone()).size(12.5).color(TEXT),
                    space::horizontal(),
                    text(sub.clone())
                        .size(10.5)
                        .font(theme::mono_font())
                        .color(TEXT_FAINT),
                ]
                .spacing(12.0),
            )
            .style(move |palette, status| theme::row_button(palette, status, active))
            .width(Fill)
            .padding([6.0, 10.0])
            .on_press(send(PickerMessage::Activate(index))),
        );
    }
    if entries.is_empty() {
        list = list.push(text("No matching connections").size(12.0).color(TEXT_FAINT));
    }

    column![
        text("Connect to")
            .size(15.5)
            .font(theme::ui_font(Weight::Semibold))
            .color(TEXT),
        text_input("Filter…", &picker.filter)
            .on_input(move |value| send(PickerMessage::FilterChanged(value)))
            .on_submit(send(PickerMessage::Activate(selected)))
            .style(theme::input_style)
            .padding([8.0, 12.0]),
        container("")
            .height(1.0)
            .width(Fill)
            .style(theme::panel(theme::BORDER)),
        Scrollable::new(list)
            .id(Id::new("picker-list"))
            .height(260.0)
            .width(Fill),
        row![
            text("↑↓ navigate").size(11.0).color(TEXT_FAINT),
            text("Enter connect").size(11.0).color(TEXT_FAINT),
            text("Esc close").size(11.0).color(TEXT_FAINT),
        ]
        .spacing(14.0),
    ]
    .spacing(10.0)
    .padding(14.0)
    .width(Fill)
    .into()
}
