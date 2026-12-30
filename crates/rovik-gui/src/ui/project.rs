//! The project window: top bar, resource sidebar, tab bar, pane area, jobs
//! drawer, and status bar. Overlays layer on top through [`crate::ui::root`].

use iced::widget::scrollable::Scrollable;
use iced::widget::{Id, button, column, container, row, space, text};
use iced::window;
use iced::{Border, Color, Element, Fill, Padding};

use crate::app::{Message, ProjectMessage, SidebarSection};
use crate::state::{AppState, JobKind, ProjectState, ProjectWindow, SidebarSelection};
use crate::ui::{self, panes, theme};

/// The project window's view.
pub fn view<'a>(state: &'a AppState, window: &'a ProjectWindow) -> Element<'a, Message> {
    let window_id = window.id;
    let p = &window.state;

    let content: Element<'_, Message> = column![
        top_bar(p, window_id),
        hairline(),
        row![
            sidebar(state, p, window_id),
            container("")
                .width(1.0)
                .height(Fill)
                .style(theme::panel(theme::BORDER)),
            column![tab_bar(p, window_id), panes::view(p, window_id)]
                .width(Fill)
                .height(Fill),
        ]
        .height(Fill),
        drawer(p, window_id),
        hairline(),
        status_bar(state, p),
    ]
    .height(Fill)
    .into();

    ui::root(state, window, window_id, content)
}

fn hairline() -> Element<'static, Message> {
    container("")
        .height(1.0)
        .width(Fill)
        .style(theme::panel(theme::BORDER))
        .into()
}

/// The top bar: project name, new connection, palette, and window actions.
fn top_bar(p: &ProjectState, window_id: window::Id) -> Element<'_, Message> {
    container(
        row![
            text(p.project_name.clone())
                .size(13.0)
                .font(theme::ui_medium())
                .color(theme::TEXT),
            space::horizontal(),
            top_button("New connection", ProjectMessage::NewConnection, window_id),
            top_button("Ctrl+K", ProjectMessage::OpenPalette, window_id),
            top_button("↗ Window", ProjectMessage::MoveTabToWindow, window_id),
        ]
        .spacing(6.0)
        .padding([0.0, 14.0]),
    )
    .height(theme::TOP_BAR_HEIGHT)
    .width(Fill)
    .style(theme::panel(theme::SURFACE))
    .into()
}

fn top_button(label: &str, message: ProjectMessage, window_id: window::Id) -> Element<'_, Message> {
    button(text(label.to_owned()).size(12.0))
        .style(theme::ghost_button)
        .padding([5.0, 10.0])
        .on_press(Message::Project(window_id, message))
        .into()
}

/// The resource sidebar: saved connections, SSH config aliases, and the
/// selection action bar.
fn sidebar<'a>(
    state: &'a AppState,
    p: &'a ProjectState,
    window_id: window::Id,
) -> Element<'a, Message> {
    let mut sections = column![].spacing(2.0);

    // Saved connections. The header carries the quick-add button.
    sections = sections.push(section_header(
        "Connections",
        p.sections.connections,
        SidebarSection::Connections,
        window_id,
        Some(
            button(text("+").size(13.0))
                .style(theme::ghost_button)
                .padding([0.0, 6.0])
                .on_press(Message::Project(window_id, ProjectMessage::NewConnection))
                .into(),
        ),
    ));
    if p.sections.connections {
        let connections: Vec<_> = state
            .store
            .as_ref()
            .map(|unlocked| unlocked.inventory.connections_for(p.project_id))
            .unwrap_or_default();
        if connections.is_empty() {
            sections = sections.push(indented(empty_hint("No saved connections yet")));
        }
        for connection in connections {
            sections = sections.push(connection_row(
                p,
                connection.id,
                &connection.name,
                &connection.target,
                window_id,
            ));
        }
    }

    // SSH config aliases.
    sections = sections.push(section_header(
        "SSH Config",
        p.sections.ssh_config,
        SidebarSection::SshConfig,
        window_id,
        None,
    ));
    if p.sections.ssh_config {
        if p.ssh_aliases.is_empty() {
            sections = sections.push(indented(empty_hint("No hosts in ~/.ssh/config")));
        }
        for alias in &p.ssh_aliases {
            sections = sections.push(alias_row(p, alias, window_id));
        }
    }

    // Workflows placeholder.
    sections = sections.push(section_header(
        "Workflows",
        p.sections.workflows,
        SidebarSection::Workflows,
        window_id,
        None,
    ));
    if p.sections.workflows {
        sections = sections.push(indented(empty_hint("Coming soon")));
    }

    let body = Scrollable::new(container(sections).padding(Padding {
        top: 2.0,
        right: 6.0,
        bottom: 6.0,
        left: 6.0,
    }))
    .id(Id::new("rovik-sidebar"))
    .width(Fill)
    .height(Fill);

    container(
        column![
            container(body).height(Fill),
            selection_actions(p, window_id),
        ]
        .height(Fill),
    )
    .width(theme::SIDEBAR_WIDTH)
    .height(Fill)
    .style(theme::panel(theme::SURFACE))
    .into()
}

fn empty_hint<'a>(content: &'a str) -> Element<'a, Message> {
    text(content.to_owned())
        .size(11.5)
        .color(theme::TEXT_FAINT)
        .into()
}

fn indented<'a>(element: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(element.into())
        .padding(Padding {
            top: 0.0,
            right: 0.0,
            bottom: 0.0,
            left: 22.0,
        })
        .width(Fill)
        .into()
}

/// A sidebar section header: caret, label, and an optional trailing action.
fn section_header<'a>(
    label: &str,
    expanded: bool,
    section: SidebarSection,
    window_id: window::Id,
    action: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let caret = if expanded { "▼" } else { "▶" };
    let mut header = row![
        text(caret).size(8.0).color(theme::TEXT_FAINT),
        text(label.to_owned())
            .size(11.5)
            .font(theme::ui_medium())
            .color(theme::TEXT_MUTED),
        space::horizontal(),
    ]
    .spacing(7.0);
    if let Some(action) = action {
        header = header.push(action);
    }

    button(header)
        .style(theme::ghost_button)
        .width(Fill)
        .padding([5.0, 8.0])
        .on_press(Message::Project(
            window_id,
            ProjectMessage::ToggleSection(section),
        ))
        .into()
}

/// A sidebar row for a saved connection. Clicking connects; the selection
/// drives the Edit/Delete action bar.
fn connection_row<'a>(
    p: &'a ProjectState,
    connection_id: u64,
    name: &'a str,
    target: &'a str,
    window_id: window::Id,
) -> Element<'a, Message> {
    let selected = matches!(
        &p.selection,
        SidebarSelection::Connection(id) if *id == connection_id
    );

    let mut content = row![].spacing(7.0);
    if let Some(tag) = p.tags.get(&connection_id).copied() {
        content = content.push(
            container("")
                .width(7.0)
                .height(7.0)
                .style(theme::dot(theme::env_tag_color(tag))),
        );
    }
    content = content
        .push(text(name.to_owned()).size(12.5).color(theme::TEXT))
        .push(space::horizontal())
        .push(
            text(target.to_owned())
                .size(10.5)
                .font(theme::mono_font())
                .color(theme::TEXT_FAINT),
        );

    button(content)
        .style(move |palette, status| theme::row_button(palette, status, selected))
        .width(Fill)
        .padding([5.0, 10.0])
        .on_press(Message::Project(
            window_id,
            ProjectMessage::ConnectSaved(connection_id),
        ))
        .into()
}

/// A sidebar row for an `~/.ssh/config` alias. Clicking connects. Aliases are
/// literal config data, so they render monospace.
fn alias_row<'a>(
    p: &'a ProjectState,
    alias: &'a str,
    window_id: window::Id,
) -> Element<'a, Message> {
    let selected = matches!(
        &p.selection,
        SidebarSelection::Alias(name) if name == alias
    );

    button(row![
        text(alias.to_owned())
            .size(12.0)
            .font(theme::mono_font())
            .color(theme::TEXT)
    ])
    .style(move |palette, status| theme::row_button(palette, status, selected))
    .width(Fill)
    .padding([5.0, 10.0])
    .on_press(Message::Project(
        window_id,
        ProjectMessage::ConnectAlias(alias.to_owned()),
    ))
    .into()
}

/// The action bar under the sidebar for the selected connection.
fn selection_actions(p: &ProjectState, window_id: window::Id) -> Element<'_, Message> {
    let SidebarSelection::Connection(id) = p.selection else {
        return container("").height(0.0).into();
    };

    let actions = row![
        button(text("Edit").size(11.5))
            .style(theme::ghost_button)
            .padding([3.0, 8.0])
            .on_press(Message::Project(
                window_id,
                ProjectMessage::EditConnection(id),
            )),
        button(text("Delete").size(11.5))
            .style(theme::danger_text_button)
            .padding([3.0, 8.0])
            .on_press(Message::Project(
                window_id,
                ProjectMessage::DeleteConnection(id),
            )),
    ]
    .spacing(2.0)
    .padding(Padding {
        top: 2.0,
        right: 8.0,
        bottom: 6.0,
        left: 8.0,
    });

    container(actions).width(Fill).into()
}

/// The tab bar: open tabs as rounded pills plus the new-tab button.
fn tab_bar(p: &ProjectState, window_id: window::Id) -> Element<'_, Message> {
    let mut tabs = row![].spacing(2.0);
    for (index, tab) in p.tabs.iter().enumerate() {
        let active = index == p.active_tab;
        // The pill is the container: it paints the active background and the
        // radius; the buttons inside stay quiet so corners never double up.
        let select = button(text(tab.title.clone()).size(12.0).font(if active {
            theme::ui_medium()
        } else {
            theme::ui_regular()
        }))
        .style(move |palette, status| {
            let mut style = theme::ghost_button(palette, status);
            if active {
                style.text_color = theme::TEXT;
                style.background = None;
            }
            style
        })
        .padding([4.0, 10.0])
        .on_press(Message::Project(
            window_id,
            ProjectMessage::TabSelected(index),
        ));
        let close = button(text("×").size(11.0))
            .style(theme::ghost_button)
            .padding([4.0, 5.0])
            .on_press(Message::Project(window_id, ProjectMessage::TabClose(index)));

        tabs = tabs.push(container(row![select, close].spacing(1.0)).style(move |_| {
            container::Style {
                background: active.then_some(iced::Background::Color(theme::SURFACE_RAISED)),
                border: Border {
                    radius: theme::RADIUS_SM.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            }
        }));
    }

    container(
        row![
            tabs,
            space::horizontal(),
            button(text("+").size(13.0))
                .style(theme::ghost_button)
                .padding([2.0, 8.0])
                .on_press(Message::Project(window_id, ProjectMessage::NewTab)),
        ]
        .spacing(2.0)
        .padding([0.0, 8.0]),
    )
    .height(theme::TAB_BAR_HEIGHT)
    .width(Fill)
    .style(theme::panel(theme::SURFACE))
    .into()
}

/// The jobs drawer: collapsed header, or header plus the scrolling log.
fn drawer(p: &ProjectState, window_id: window::Id) -> Element<'_, Message> {
    let live = p
        .terminals()
        .iter()
        .filter(|(_, _, session)| session.status.is_live())
        .count();

    let badge = container(
        text(format!("{live} live"))
            .size(10.0)
            .font(theme::mono_font())
            .color(if live > 0 {
                theme::SUCCESS
            } else {
                theme::TEXT_FAINT
            }),
    )
    .padding([1.0, 7.0])
    .style(move |_| container::Style {
        background: Some(iced::Background::Color(theme::SURFACE_HOVER)),
        border: Border {
            radius: 999.0.into(),
            ..Border::default()
        },
        ..container::Style::default()
    });

    let mut header = row![
        button(text(if p.drawer_open { "▼" } else { "▲" }).size(9.0))
            .style(theme::ghost_button)
            .padding([0.0, 6.0])
            .on_press(Message::Project(window_id, ProjectMessage::DrawerToggled)),
        text("Jobs")
            .size(11.5)
            .font(theme::ui_medium())
            .color(theme::TEXT_MUTED),
        badge,
        space::horizontal(),
    ]
    .spacing(7.0)
    .padding([0.0, 10.0]);
    if !p.jobs.is_empty() {
        header = header.push(
            button(text("Clear").size(11.5))
                .style(theme::ghost_button)
                .padding([2.0, 8.0])
                .on_press(Message::Project(window_id, ProjectMessage::JobsCleared)),
        );
    }
    let header = container(header)
        .height(theme::DRAWER_COLLAPSED_HEIGHT)
        .width(Fill)
        .style(theme::panel(theme::SURFACE));

    if !p.drawer_open {
        return header.into();
    }

    let mut jobs = column![].spacing(0.0);
    for job in p.jobs.iter().rev() {
        let dot_color = match job.kind {
            JobKind::Info => theme::TEXT_FAINT,
            JobKind::Success => theme::SUCCESS,
            JobKind::Error => theme::DANGER,
        };
        jobs = jobs.push(
            row![
                container("")
                    .width(6.0)
                    .height(6.0)
                    .style(theme::dot(dot_color)),
                text(job.text.clone()).size(11.5).color(theme::TEXT_MUTED),
            ]
            .spacing(8.0)
            .padding([2.5, 12.0]),
        );
    }

    container(
        column![
            header,
            Scrollable::new(jobs)
                .id(Id::new("rovik-jobs"))
                .height(theme::DRAWER_HEIGHT - theme::DRAWER_COLLAPSED_HEIGHT)
                .width(Fill),
        ]
        .height(Fill),
    )
    .width(Fill)
    .style(theme::panel(theme::SURFACE))
    .into()
}

/// The status bar: connection count, hints, and the invisible terminal-cell
/// metrics probe.
fn status_bar<'a>(state: &'a AppState, p: &'a ProjectState) -> Element<'a, Message> {
    let connected = p
        .terminals()
        .iter()
        .filter(|(_, _, session)| session.status.is_live())
        .count();

    let mut content = row![
        container("")
            .width(6.0)
            .height(6.0)
            .style(theme::dot(if connected > 0 {
                theme::SUCCESS
            } else {
                theme::TEXT_FAINT
            })),
        text(format!("{connected} connected"))
            .size(11.0)
            .color(theme::TEXT_MUTED),
        space::horizontal(),
    ]
    .spacing(8.0)
    .padding([0.0, 10.0]);

    if let Some(error) = &state.save_error {
        content = content.push(
            text(format!("Layout not saved: {error}"))
                .size(11.0)
                .color(theme::DANGER),
        );
    }

    content = content.push(
        text("Ctrl+K for commands")
            .size(11.0)
            .color(theme::TEXT_FAINT),
    );
    // The cell-metrics probe: an invisible monospace glyph whose laid-out
    // bounds give the terminal cell size, queried through widget selectors.
    // `Text` cannot carry an id, so the probe lives in an identified
    // container that shrink-wraps the glyph.
    content = content.push(
        container(
            text("M")
                .size(theme::TERM_SIZE)
                .line_height(theme::TERM_LINE_HEIGHT)
                .font(theme::mono_font())
                .color(Color::TRANSPARENT),
        )
        .id(theme::cell_probe_id()),
    );

    container(content)
        .height(theme::STATUS_BAR_HEIGHT)
        .width(Fill)
        .style(theme::panel(theme::SURFACE))
        .into()
}
