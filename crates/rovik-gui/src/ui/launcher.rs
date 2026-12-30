//! The welcome / project launcher window.
//!
//! Shows the store unlock and setup flows while the inventory is locked, and
//! the project list once it is open: open, create, or unlock a project. The
//! window closes when a project opens; re-opening it is not offered because
//! project windows carry their own "new window" actions.

use iced::font::Weight;
use iced::widget::{Row, button, column, container, row, space, text, text_input};
use iced::{Element, Fill};

use crate::app::{LauncherMessage, Message};
use crate::state::{AppState, LauncherMode, LauncherState, Startup};
use crate::ui::theme::{self, TEXT, TEXT_FAINT, TEXT_MUTED};

/// The launcher window's view.
pub fn view(state: &AppState) -> Element<'_, Message> {
    let Some(launcher) = state.launcher.as_ref() else {
        return container("").width(Fill).height(Fill).into();
    };

    let card: Element<'_, Message> = match &state.startup {
        Startup::NeedsMasterPassword => unlock_card(launcher),
        Startup::NeedsSetup { legacy } => setup_card(launcher, *legacy),
        Startup::KeychainUnavailable(message) => error_card(message, launcher, true),
        Startup::Error(message) => error_card(message, launcher, false),
        Startup::Ready => match launcher.mode {
            LauncherMode::Projects => projects_card(state, launcher),
            LauncherMode::NewProject => new_project_card(launcher),
            LauncherMode::ProjectPassword { project_id } => {
                project_password_card(state, launcher, project_id)
            }
        },
    };

    container(card)
        .width(Fill)
        .height(Fill)
        .center_x(Fill)
        .center_y(Fill)
        .style(theme::panel(theme::BACKGROUND))
        .into()
}

/// The shared card: raised, rounded, softly shadowed over the window base.
fn card_frame<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content.into())
        .width(520.0)
        .padding(28.0)
        .style(theme::elevated_panel(theme::SURFACE))
        .into()
}

/// The wordmark: "Rovik" with an accent period — the one bold moment.
fn wordmark() -> Element<'static, Message> {
    row![
        text("Rovik")
            .size(26.0)
            .font(theme::ui_semibold())
            .color(TEXT),
        text(".")
            .size(26.0)
            .font(theme::ui_semibold())
            .color(theme::ACCENT),
    ]
    .spacing(0.0)
    .into()
}

fn header(title: String, subtitle: String) -> Element<'static, Message> {
    column![
        text(title)
            .size(18.0)
            .font(theme::ui_font(Weight::Semibold))
            .color(TEXT),
        text(subtitle).size(12.5).color(TEXT_MUTED),
    ]
    .spacing(5.0)
    .into()
}

fn field_label(label: &str) -> Element<'_, Message> {
    text(label.to_owned()).size(12.0).color(TEXT_MUTED).into()
}

fn password_input<'a>(
    placeholder: &str,
    value: &'a str,
    on_input: impl Fn(String) -> Message + 'a,
    on_submit: Message,
) -> Element<'a, Message> {
    text_input(placeholder, value)
        .secure(true)
        .on_input(on_input)
        .on_submit(on_submit)
        .style(theme::input_style)
        .padding([7.0, 11.0])
        .into()
}

fn primary_button(label: &str, message: Message) -> Element<'_, Message> {
    button(text(label.to_owned()).size(13.0).font(theme::ui_medium()))
        .style(theme::primary_button)
        .padding([7.0, 14.0])
        .on_press(message)
        .into()
}

fn ghost_button(label: &str, message: Message) -> Element<'_, Message> {
    button(text(label.to_owned()).size(13.0))
        .style(theme::ghost_button)
        .padding([7.0, 12.0])
        .on_press(message)
        .into()
}

fn error_line(error: &str) -> Element<'_, Message> {
    text(error.to_owned())
        .size(12.0)
        .color(theme::DANGER)
        .into()
}

fn projects_card<'a>(state: &'a AppState, launcher: &'a LauncherState) -> Element<'a, Message> {
    let mut body = column![
        wordmark(),
        text("One workspace for every server you run.")
            .size(13.0)
            .color(TEXT_MUTED),
    ]
    .spacing(6.0);

    body = body.push(space::vertical().height(14.0));

    let mut rows = column![].spacing(4.0);
    let projects = state.projects();
    if projects.is_empty() {
        rows = rows.push(
            column![
                text("No projects yet.").size(13.0).color(TEXT_MUTED),
                text("Create one to start connecting to your servers.")
                    .size(12.0)
                    .color(TEXT_FAINT),
            ]
            .spacing(3.0)
            .padding([10.0, 2.0]),
        );
    }
    for project in projects {
        let lock = project.password_hash.is_some().then(|| {
            text("password")
                .size(10.5)
                .font(theme::mono_font())
                .color(TEXT_FAINT)
        });
        rows = rows.push(
            button(
                row![
                    text(project.name.clone()).size(13.5).color(TEXT),
                    space::horizontal(),
                    lock,
                ]
                .spacing(8.0),
            )
            .width(Fill)
            .padding([9.0, 12.0])
            .style(move |palette, status| theme::row_button(palette, status, false))
            .on_press(Message::Launcher(LauncherMessage::OpenProject(project.id))),
        );
    }
    body = body.push(rows);

    if let Some(error) = &launcher.error {
        body = body
            .push(space::vertical().height(8.0))
            .push(error_line(error));
    }

    body = body.push(space::vertical().height(16.0)).push(
        row![
            primary_button(
                "New project",
                Message::Launcher(LauncherMessage::StartNewProject)
            ),
            space::horizontal(),
            ghost_button("Quit", Message::Quit),
        ]
        .spacing(8.0),
    );

    card_frame(body)
}

fn new_project_card(launcher: &LauncherState) -> Element<'_, Message> {
    let mut body = column![header(
        String::from("New project"),
        String::from("Projects group connections and workspaces.")
    )]
    .spacing(18.0);

    body = body.push(
        column![
            field_label("Name"),
            text_input("prod-infra", &launcher.new_project_name)
                .on_input(|value| {
                    Message::Launcher(LauncherMessage::NewProjectNameChanged(value))
                })
                .on_submit(Message::Launcher(LauncherMessage::CreateProject))
                .style(theme::input_style)
                .padding([7.0, 11.0]),
        ]
        .spacing(5.0),
    );

    if let Some(error) = &launcher.error {
        body = body.push(error_line(error));
    }

    body = body.push(
        row![
            primary_button("Create", Message::Launcher(LauncherMessage::CreateProject)),
            space::horizontal(),
            ghost_button(
                "Cancel",
                Message::Launcher(LauncherMessage::CancelNewProject)
            ),
        ]
        .spacing(8.0),
    );

    card_frame(body)
}

fn project_password_card<'a>(
    state: &'a AppState,
    launcher: &'a LauncherState,
    project_id: u64,
) -> Element<'a, Message> {
    let name = state
        .projects()
        .iter()
        .find(|project| project.id == project_id)
        .map(|project| project.name.clone())
        .unwrap_or_default();

    let subtitle = format!("“{name}” is locked with a password.");
    let mut body = column![header(String::from("Protected project"), subtitle)].spacing(18.0);

    body = body.push(
        column![
            field_label("Password"),
            password_input(
                "Password",
                &launcher.password,
                |value| Message::Launcher(LauncherMessage::PasswordChanged(value)),
                Message::Launcher(LauncherMessage::UnlockProject),
            ),
        ]
        .spacing(5.0),
    );

    if let Some(error) = &launcher.error {
        body = body.push(error_line(error));
    }

    body = body.push(
        row![
            primary_button("Unlock", Message::Launcher(LauncherMessage::UnlockProject)),
            space::horizontal(),
            ghost_button("Cancel", Message::Launcher(LauncherMessage::BackToProjects)),
        ]
        .spacing(8.0),
    );

    card_frame(body)
}

fn unlock_card(launcher: &LauncherState) -> Element<'_, Message> {
    let mut body = column![header(
        String::from("Unlock inventory"),
        String::from("The saved-connection vault is password protected.")
    )]
    .spacing(18.0);

    body = body.push(
        column![
            field_label("Master password"),
            password_input(
                "Master password",
                &launcher.password,
                |value| Message::Launcher(LauncherMessage::PasswordChanged(value)),
                Message::Launcher(LauncherMessage::UnlockMaster),
            ),
        ]
        .spacing(5.0),
    );

    if let Some(error) = &launcher.error {
        body = body.push(error_line(error));
    }

    body = body.push(
        row![
            primary_button("Unlock", Message::Launcher(LauncherMessage::UnlockMaster)),
            space::horizontal(),
            ghost_button("Quit", Message::Quit),
        ]
        .spacing(8.0),
    );

    card_frame(body)
}

fn setup_card(launcher: &LauncherState, legacy: bool) -> Element<'_, Message> {
    let subtitle = if legacy {
        "An unprotected inventory was found. Protect it with a master password."
    } else {
        "Set a master password to protect the saved-connection vault."
    };
    let mut body = column![header(
        String::from("Set master password"),
        subtitle.to_owned()
    )]
    .spacing(18.0);

    body = body.push(
        column![
            field_label("Password"),
            text_input("Password", &launcher.password)
                .secure(true)
                .on_input(|value| Message::Launcher(LauncherMessage::PasswordChanged(value)))
                .style(theme::input_style)
                .padding([7.0, 11.0]),
            field_label("Confirm"),
            text_input("Confirm password", &launcher.confirm)
                .secure(true)
                .on_input(|value| Message::Launcher(LauncherMessage::ConfirmChanged(value)))
                .on_submit(Message::Launcher(LauncherMessage::SetupMaster))
                .style(theme::input_style)
                .padding([7.0, 11.0]),
        ]
        .spacing(5.0),
    );

    if let Some(error) = &launcher.error {
        body = body.push(error_line(error));
    }

    body = body.push(
        row![
            primary_button(
                "Create vault",
                Message::Launcher(LauncherMessage::SetupMaster)
            ),
            space::horizontal(),
            ghost_button("Quit", Message::Quit),
        ]
        .spacing(8.0),
    );

    card_frame(body)
}

fn error_card<'a>(
    message: &'a str,
    _launcher: &'a LauncherState,
    retry: bool,
) -> Element<'a, Message> {
    let mut body = column![header(
        String::from("Inventory unavailable"),
        message.to_owned()
    )]
    .spacing(18.0);

    let mut actions: Row<'_, Message> = row![].spacing(8.0);
    if retry {
        actions = actions.push(primary_button(
            "Retry",
            Message::Launcher(LauncherMessage::StoreRetry),
        ));
    }
    actions = actions
        .push(space::horizontal())
        .push(ghost_button("Quit", Message::Quit));
    body = body.push(actions);

    card_frame(body)
}
