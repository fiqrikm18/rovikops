//! The new/edit connection wizard: type picker, then the SSH form.
//!
//! Only SSH is live; the other DESIGN.md connection types appear as disabled
//! cards until their integration crates land.

use iced::font::Weight;
use iced::widget::scrollable::Scrollable;
use iced::widget::{Id, button, column, container, row, space, text, text_input};
use iced::window;
use iced::{Border, Element, Fill};

use rovik_store::{AuthMode, Connection, ConnectionAuth};

use crate::app::{Message, OverlayMessage, ProjectMessage, WizardMessage};
use crate::state::{ConnectionForm, EnvTag, ProjectState, TestState, WizardState, WizardStep};
use crate::ui::theme::{self, TEXT, TEXT_FAINT, TEXT_MUTED};
use crate::ui::{overlay_message, project_message};

/// The wizard's view for its current step.
pub fn view<'a>(
    p: &'a ProjectState,
    wizard: &'a WizardState,
    window_id: window::Id,
) -> Element<'a, Message> {
    match wizard.step {
        WizardStep::Type => type_step(window_id),
        WizardStep::Form => form_step(p, wizard, window_id),
    }
}

/// Wrap a wizard message for its window.
fn wizard(message: WizardMessage, window_id: window::Id) -> Message {
    overlay_message(window_id, OverlayMessage::Wizard(message))
}

fn header(title: &str, window_id: window::Id) -> Element<'_, Message> {
    row![
        text(title.to_owned())
            .size(15.5)
            .font(theme::ui_font(Weight::Semibold))
            .color(TEXT),
        space::horizontal(),
        button(text("×").size(13.0))
            .style(theme::ghost_button)
            .padding([2.0, 7.0])
            .on_press(project_message(window_id, ProjectMessage::CloseOverlay)),
    ]
    .spacing(8.0)
    .into()
}

fn type_step(window_id: window::Id) -> Element<'static, Message> {
    column![
        header("New connection", window_id),
        text("What do you want to connect to?")
            .size(12.0)
            .color(TEXT_MUTED),
        row![
            type_card(
                "SSH Server",
                "Terminal, jump hosts, port forwarding",
                true,
                window_id
            ),
            type_card(
                "Files / SFTP",
                "Dual-pane file browser — coming soon",
                false,
                window_id
            ),
        ]
        .spacing(10.0),
        row![
            type_card(
                "Kubernetes",
                "Clusters, pods, and logs — coming soon",
                false,
                window_id
            ),
            type_card(
                "Containers",
                "Docker and Podman hosts — coming soon",
                false,
                window_id
            ),
        ]
        .spacing(10.0),
        row![
            type_card("Databases", "SQL and Redis — coming soon", false, window_id),
            type_card(
                "Workflows",
                "Chained operations — coming soon",
                false,
                window_id
            ),
        ]
        .spacing(10.0),
    ]
    .spacing(14.0)
    .padding(20.0)
    .width(Fill)
    .into()
}

/// A connection-type card. Live types are sunken wells with a hairline that
/// warms toward the accent on hover; placeholders sit inert.
fn type_card<'a>(
    title: &'a str,
    description: &'a str,
    enabled: bool,
    window_id: window::Id,
) -> Element<'a, Message> {
    let content = column![
        text(title.to_owned())
            .size(13.5)
            .font(theme::ui_font(Weight::Medium))
            .color(if enabled { TEXT } else { TEXT_MUTED }),
        text(description.to_owned()).size(11.0).color(if enabled {
            TEXT_MUTED
        } else {
            TEXT_FAINT
        }),
    ]
    .spacing(4.0);

    let card = button(content)
        .style(move |_: &iced::Theme, status: button::Status| {
            let hovered = matches!(status, button::Status::Hovered);
            let pressed = matches!(status, button::Status::Pressed);
            button::Style {
                border: Border {
                    width: 1.0,
                    color: if !enabled {
                        iced::Color {
                            a: 0.0,
                            ..theme::BORDER
                        }
                    } else if hovered {
                        theme::ACCENT
                    } else {
                        theme::BORDER
                    },
                    radius: theme::RADIUS_MD.into(),
                },
                background: if !enabled {
                    None
                } else if pressed {
                    Some(iced::Background::Color(theme::SURFACE_HOVER))
                } else {
                    Some(iced::Background::Color(theme::SURFACE_INPUT))
                },
                text_color: if enabled { TEXT } else { TEXT_FAINT },
                ..button::Style::default()
            }
        })
        .padding(14.0)
        .width(Fill);
    if enabled {
        card.on_press(wizard(WizardMessage::ChooseSsh, window_id))
            .into()
    } else {
        card.into()
    }
}

fn form_step<'a>(
    p: &'a ProjectState,
    wizard_state: &'a WizardState,
    window_id: window::Id,
) -> Element<'a, Message> {
    let form = &wizard_state.form;
    let testing = matches!(form.test, TestState::Testing);
    let title = if wizard_state.editing.is_some() {
        "Edit connection"
    } else {
        "New SSH connection"
    };

    let mut body = column![header(title, window_id)]
        .spacing(14.0)
        .padding(20.0)
        .width(Fill);

    body = body.push(field(
        "Name",
        text_input("api-01", &form.name)
            .on_input(move |value| wizard(WizardMessage::NameChanged(value), window_id))
            .style(theme::input_style)
            .padding([7.0, 11.0]),
    ));

    body = body.push(field(
        "Target",
        text_input("user@host:port or config alias", &form.target)
            .on_input(move |value| wizard(WizardMessage::TargetChanged(value), window_id))
            .style(theme::input_style)
            .padding([7.0, 11.0]),
    ));

    if !p.ssh_aliases.is_empty() {
        let mut chips = row![text("From SSH config").size(11.0).color(TEXT_FAINT),].spacing(4.0);
        for alias in &p.ssh_aliases {
            chips = chips.push(
                button(text(alias.clone()).size(10.5).font(theme::mono_font()))
                    .style(theme::ghost_button)
                    .padding([3.0, 8.0])
                    .on_press(wizard(WizardMessage::AliasPicked(alias.clone()), window_id)),
            );
        }
        body = body.push(
            Scrollable::new(chips)
                .id(Id::new("wizard-aliases"))
                .height(28.0)
                .width(Fill),
        );
    }

    body = body.push(field("Authentication", auth_mode_row(form, window_id)));

    if form.auth_mode == AuthMode::PublicKey {
        body = body.push(field(
            "Private key path",
            text_input("~/.ssh/id_ed25519", &form.key_path)
                .on_input(move |value| wizard(WizardMessage::KeyPathChanged(value), window_id))
                .style(theme::input_style)
                .padding([7.0, 11.0]),
        ));
        body = body.push(field(
            "Certificate path (optional)",
            text_input("-key.pub", &form.cert_path)
                .on_input(move |value| wizard(WizardMessage::CertPathChanged(value), window_id))
                .style(theme::input_style)
                .padding([7.0, 11.0]),
        ));
    }

    if matches!(form.auth_mode, AuthMode::Auto | AuthMode::Password) {
        body = body.push(field(
            "Password (this session only)",
            text_input("••••••••", &form.password)
                .secure(true)
                .on_input(move |value| wizard(WizardMessage::PasswordChanged(value), window_id))
                .style(theme::input_style)
                .padding([7.0, 11.0]),
        ));
        body = body.push(
            text("Passwords are never saved; the store keeps metadata only.")
                .size(11.0)
                .color(TEXT_FAINT),
        );
    }

    body = body.push(field("Environment", env_row(form, window_id)));
    body = body.push(test_row(form, testing, window_id));

    if let Some(error) = &wizard_state.error {
        body = body.push(text(error.clone()).size(12.0).color(theme::DANGER));
    }

    body = body.push(
        row![
            space::horizontal(),
            button(text("Cancel").size(12.5))
                .style(theme::ghost_button)
                .padding([7.0, 12.0])
                .on_press(wizard(WizardMessage::Cancel, window_id)),
            button(text("Save").size(12.5).font(theme::ui_font(Weight::Medium)))
                .style(theme::secondary_button)
                .padding([7.0, 14.0])
                .on_press(wizard(WizardMessage::Save, window_id)),
            button(
                text("Save & connect")
                    .size(12.5)
                    .font(theme::ui_font(Weight::Medium))
            )
            .style(theme::primary_button)
            .padding([7.0, 14.0])
            .on_press(wizard(WizardMessage::SaveAndConnect, window_id)),
        ]
        .spacing(8.0),
    );

    body.into()
}

fn field<'a>(label: &str, input: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    column![
        text(label.to_owned()).size(11.5).color(TEXT_MUTED),
        input.into(),
    ]
    .spacing(5.0)
    .width(Fill)
    .into()
}

const AUTH_MODES: [(AuthMode, &str); 4] = [
    (AuthMode::Auto, "Auto"),
    (AuthMode::PublicKey, "Public key"),
    (AuthMode::Password, "Password"),
    (AuthMode::KeyboardInteractive, "Keyboard"),
];

/// A segmented control: one sunken well, the active segment raised.
fn auth_mode_row(form: &ConnectionForm, window_id: window::Id) -> Element<'_, Message> {
    let mut modes = row![].spacing(2.0);
    for (mode, label) in AUTH_MODES {
        let active = form.auth_mode == mode;
        modes = modes.push(
            button(text(label.to_owned()).size(11.5).font(if active {
                theme::ui_font(Weight::Medium)
            } else {
                theme::ui_regular()
            }))
            .style(move |_: &iced::Theme, status: button::Status| {
                let hovered = matches!(status, button::Status::Hovered);
                let pressed = matches!(status, button::Status::Pressed);
                button::Style {
                    border: Border {
                        radius: theme::RADIUS_SM.into(),
                        ..Border::default()
                    },
                    background: if active {
                        Some(iced::Background::Color(theme::SURFACE_RAISED))
                    } else if hovered {
                        Some(iced::Background::Color(theme::SURFACE_HOVER))
                    } else if pressed {
                        Some(iced::Background::Color(theme::BORDER))
                    } else {
                        None
                    },
                    text_color: if active || hovered { TEXT } else { TEXT_MUTED },
                    ..button::Style::default()
                }
            })
            .padding([4.0, 10.0])
            .on_press(wizard(WizardMessage::AuthModeChanged(mode), window_id)),
        );
    }

    container(modes)
        .padding(3.0)
        .style(|_| container::Style {
            background: Some(iced::Background::Color(theme::SURFACE_INPUT)),
            border: Border {
                radius: theme::RADIUS_MD.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

const ENV_TAGS: [(EnvTag, &str); 3] = [
    (EnvTag::Prod, "Prod"),
    (EnvTag::Staging, "Staging"),
    (EnvTag::Dev, "Dev"),
];

fn env_row(form: &ConnectionForm, window_id: window::Id) -> Element<'_, Message> {
    let mut tags = row![].spacing(4.0);
    for (tag, label) in ENV_TAGS {
        let active = form.env == Some(tag);
        let color = theme::env_tag_color(tag);
        tags = tags.push(
            button(
                row![
                    container("")
                        .width(7.0)
                        .height(7.0)
                        .style(theme::dot(color)),
                    text(label.to_owned())
                        .size(11.5)
                        .font(if active {
                            theme::ui_font(Weight::Medium)
                        } else {
                            theme::ui_regular()
                        })
                        .color(if active { TEXT } else { TEXT_MUTED }),
                ]
                .spacing(6.0),
            )
            .style(move |_: &iced::Theme, status: button::Status| {
                let hovered = matches!(status, button::Status::Hovered);
                button::Style {
                    border: Border {
                        radius: theme::RADIUS_SM.into(),
                        ..Border::default()
                    },
                    background: if active {
                        Some(iced::Background::Color(theme::SURFACE_RAISED))
                    } else if hovered {
                        Some(iced::Background::Color(theme::SURFACE_HOVER))
                    } else {
                        None
                    },
                    ..button::Style::default()
                }
            })
            .padding([4.0, 10.0])
            // Clicking the active tag clears it.
            .on_press(wizard(
                WizardMessage::EnvChanged(if active { None } else { Some(tag) }),
                window_id,
            )),
        );
    }
    tags.into()
}

fn test_row(form: &ConnectionForm, testing: bool, window_id: window::Id) -> Element<'_, Message> {
    let test_button = button(
        text(if testing {
            "Testing…"
        } else {
            "Test connection"
        })
        .size(11.5),
    )
    .style(theme::secondary_button)
    .padding([4.0, 10.0]);
    let test_button = if testing {
        test_button
    } else {
        test_button.on_press(wizard(WizardMessage::TestConnection, window_id))
    };

    let mut result = row![test_button].spacing(10.0);
    match &form.test {
        TestState::Idle => {}
        TestState::Testing => {
            result = result.push(
                text("Waiting for the handshake…")
                    .size(11.5)
                    .color(TEXT_MUTED),
            );
        }
        TestState::Ok(millis) => {
            result = result.push(
                text(format!("Connected in {millis} ms"))
                    .size(11.5)
                    .color(theme::SUCCESS),
            );
        }
        TestState::Failed(message) => {
            result = result.push(
                text(format!("Test failed: {message}"))
                    .size(11.5)
                    .color(theme::DANGER),
            );
        }
    }
    result.into()
}

/// The form's fields as a connection record, for saving and testing.
pub fn form_connection(p: &ProjectState, form: &ConnectionForm) -> Connection {
    Connection {
        id: 0,
        project_id: p.project_id,
        name: if form.name.trim().is_empty() {
            form.target.clone()
        } else {
            form.name.clone()
        },
        target: form.target.clone(),
        auth: ConnectionAuth {
            mode: form.auth_mode,
            key_path: non_empty(&form.key_path),
            openssh_cert_path: non_empty(&form.cert_path),
        },
    }
}

fn non_empty(value: &str) -> Option<String> {
    let trimmed = value.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}
