//! The bridge prompt dialogs and the empty-pane connection picker.

use iced::widget::scrollable::Scrollable;
use iced::widget::{Id, button, column, container, row, space, text, text_input};
use iced::window;
use iced::{Alignment, Element, Fill, Length};

use crate::app::{self, Message, OverlayMessage, PickerMessage, ProjectMessage, PromptMessage};
use crate::bridge::PromptKind;
use crate::state::{AppState, ConnectionPickerState, ProjectState, PromptState};
use crate::ui::icons::{self, Glyph};
use crate::ui::overlay_message;
use crate::ui::theme::{self, TEXT, TEXT_FAINT, TEXT_MUTED};
use crate::ui::widgets;

/// The prompt dialog for the oldest pending request.
pub fn prompt_view<'a>(prompt: &'a PromptState, window_id: window::Id) -> Element<'a, Message> {
    let send =
        move |message: PromptMessage| Message::Project(window_id, ProjectMessage::Prompt(message));

    let (glyph, icon_color, title, body): (Glyph, iced::Color, String, Element<'a, Message>) =
        match &prompt.request.kind {
            PromptKind::Password { user, host } => (
                Glyph::Key,
                theme::ACCENT,
                String::from("Password required"),
                column![
                    text(format!("Enter the password for {user}@{host}."))
                        .size(12.5)
                        .color(TEXT_MUTED),
                    answer_input(&prompt.inputs, 0, true, "Password", window_id),
                ]
                .spacing(theme::SPACE_3)
                .into(),
            ),
            PromptKind::Passphrase { path } => (
                Glyph::Key,
                theme::ACCENT,
                String::from("Passphrase required"),
                column![
                    text("Enter the passphrase for the private key at")
                        .size(12.5)
                        .color(TEXT_MUTED),
                    text(path.to_owned())
                        .size(11.5)
                        .font(theme::mono_font())
                        .color(TEXT),
                    answer_input(&prompt.inputs, 0, true, "Passphrase", window_id),
                ]
                .spacing(theme::SPACE_2)
                .into(),
            ),
            PromptKind::KeyboardInteractive { challenge } => {
                let mut body = column![].spacing(theme::SPACE_3);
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
                        .spacing(theme::SPACE_1),
                    );
                }
                (
                    Glyph::Lock,
                    theme::ACCENT,
                    String::from("Keyboard-interactive authentication"),
                    body.into(),
                )
            }
            PromptKind::HostKey {
                host,
                port,
                algorithm,
                fingerprint,
            } => {
                (
                    Glyph::Failed,
                    theme::WARNING,
                    String::from("Unknown host key"),
                    column![
                text("The server presented a key that is not in your known_hosts file.")
                    .size(12.5)
                    .color(TEXT_MUTED),
                container(
                    column![
                        detail_row("Host", &format!("{host}:{port}")),
                        detail_row("Algorithm", algorithm),
                        detail_row("Fingerprint", fingerprint),
                    ]
                    .spacing(6.0),
                )
                .padding(theme::SPACE_3)
                .width(Fill)
                .style(theme::sunken_panel),
                text("Trust it only if you expect this key. Trusting appends it to known_hosts.")
                    .size(11.5)
                    .color(TEXT_MUTED),
            ]
                    .spacing(theme::SPACE_3)
                    .into(),
                )
            }
        };

    let title_row = row![
        icons::icon(glyph, 16.0, icon_color),
        text(title)
            .size(15.5)
            .font(theme::ui_semibold())
            .color(TEXT),
    ]
    .spacing(theme::SPACE_2)
    .align_y(Alignment::Center);

    let mut footer = row![space::horizontal()]
        .spacing(theme::SPACE_2)
        .align_y(Alignment::Center);
    match &prompt.request.kind {
        PromptKind::HostKey { .. } => {
            footer = footer
                .push(widgets::ghost_button("Cancel", send(PromptMessage::Cancel)))
                .push(widgets::secondary_button(
                    "Reject",
                    send(PromptMessage::RejectHostKey),
                ))
                .push(widgets::primary_button(
                    "Trust",
                    send(PromptMessage::AcceptHostKey),
                ));
        }
        _ => {
            footer = footer
                .push(widgets::ghost_button("Cancel", send(PromptMessage::Cancel)))
                .push(widgets::primary_button("OK", send(PromptMessage::Submit)));
        }
    }

    column![
        title_row,
        container("")
            .height(1.0)
            .width(Fill)
            .style(theme::panel(theme::BORDER)),
        body,
        footer,
    ]
    .spacing(theme::SPACE_4)
    .padding(theme::SPACE_5)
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
        .padding([8.0, 12.0]);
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

    let list: Element<'a, Message> = if entries.is_empty() {
        let empty = column![
            container(icons::icon(Glyph::Search, 18.0, TEXT_FAINT))
                .width(Length::Fixed(40.0))
                .height(Length::Fixed(40.0))
                .center_x(Length::Fixed(40.0))
                .center_y(Length::Fixed(40.0))
                .style(theme::icon_badge),
            text("No matching connections").size(12.0).color(TEXT_FAINT),
        ]
        .spacing(theme::SPACE_2)
        .align_x(Alignment::Center);
        container(empty)
            .width(Fill)
            .height(260.0)
            .center_x(Fill)
            .center_y(Fill)
            .into()
    } else {
        let mut list = column![].spacing(2.0).width(Fill);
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
                    .spacing(theme::SPACE_3)
                    .align_y(Alignment::Center),
                )
                .style(move |palette, status| theme::row_button(palette, status, active))
                .width(Fill)
                .padding([6.0, 10.0])
                .on_press(send(PickerMessage::Activate(index))),
            );
        }
        Scrollable::new(list)
            .id(Id::new("picker-list"))
            .direction(theme::vertical_scrollbar())
            .style(theme::scrollable_style)
            .height(260.0)
            .width(Fill)
            .into()
    };

    let title = row![
        icons::icon(Glyph::Terminal, 16.0, TEXT_MUTED),
        text("Connect to")
            .size(15.5)
            .font(theme::ui_semibold())
            .color(TEXT),
    ]
    .spacing(theme::SPACE_2)
    .align_y(Alignment::Center);

    let hints = row![
        row![
            widgets::kbd_glyph(Glyph::ArrowUp),
            widgets::kbd_glyph(Glyph::ArrowDown),
            text("navigate").size(11.0).color(TEXT_FAINT),
        ]
        .spacing(theme::SPACE_1)
        .align_y(Alignment::Center),
        row![
            widgets::kbd("Enter"),
            text("connect").size(11.0).color(TEXT_FAINT),
        ]
        .spacing(theme::SPACE_1)
        .align_y(Alignment::Center),
        row![
            widgets::kbd("Esc"),
            text("close").size(11.0).color(TEXT_FAINT),
        ]
        .spacing(theme::SPACE_1)
        .align_y(Alignment::Center),
    ]
    .spacing(theme::SPACE_3)
    .align_y(Alignment::Center);

    column![
        title,
        text_input("Filter connections", &picker.filter)
            .on_input(move |value| send(PickerMessage::FilterChanged(value)))
            .on_submit(send(PickerMessage::Activate(selected)))
            .style(theme::input_style)
            .padding([8.0, 12.0]),
        container("")
            .height(1.0)
            .width(Fill)
            .style(theme::panel(theme::BORDER)),
        list,
        hints,
    ]
    .spacing(theme::SPACE_4)
    .padding(theme::SPACE_5)
    .width(Fill)
    .into()
}
