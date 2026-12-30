//! The project window: a compact main toolbar, a left tool-window stripe with
//! a resizable sidebar panel, the editor tab strip, the pane viewport, the
//! Jobs bottom tool window, and a quiet status bar. Overlays layer on top
//! through [`crate::ui::root`].

use iced::alignment::Vertical;
use iced::widget::text::Wrapping;
use iced::widget::tooltip::Position;
use iced::widget::{Id, Scrollable, button, column, container, mouse_area, row, space, text};
use iced::{Alignment, Background, Border, Color, Element, Fill, Length, Padding, mouse, window};

use rovik_store::Connection;

use crate::app::{Message, ProjectMessage};
use crate::state::{
    AppState, JobKind, ProjectState, ProjectWindow, SidebarSection, SidebarSelection,
};
use crate::ui::icons::{self, Glyph};
use crate::ui::widgets::{self, IconTone};
use crate::ui::{self, panes, theme};

/// The project window's view.
pub fn view<'a>(state: &'a AppState, window: &'a ProjectWindow) -> Element<'a, Message> {
    let window_id = window.id;
    let p = &window.state;

    let workspace = row![
        sidebar(state, p, window_id),
        sidebar_resize_handle(p, window_id),
        column![tab_bar(p, window_id), panes::view(p, window_id)]
            .width(Fill)
            .height(Fill),
    ]
    .height(Fill);

    let content: Element<'_, Message> = column![
        top_bar(p, window_id),
        hairline(),
        workspace,
        hairline(),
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

/// The compact main toolbar: project context on the left; icon-only window
/// actions and the dark search-style command trigger on the right.
fn top_bar(p: &ProjectState, window_id: window::Id) -> Element<'_, Message> {
    let context = row![
        icons::icon(Glyph::Layers, 14.0, theme::TEXT_MUTED),
        text(theme::truncate(&p.project_name, 32))
            .size(13.0)
            .font(theme::ui_medium())
            .color(theme::TEXT),
        text("Workspace").size(11.0).color(theme::TEXT_FAINT),
    ]
    .spacing(theme::SPACE_2)
    .align_y(Alignment::Center);

    let divider = container("")
        .width(1.0)
        .height(18.0)
        .style(theme::panel(theme::BORDER));

    let actions = row![
        widgets::icon_button(
            Glyph::Plus,
            Message::Project(window_id, ProjectMessage::NewConnection),
            "New connection",
            None,
            IconTone::Neutral,
            theme::TOOLBAR_BUTTON,
        ),
        widgets::icon_button(
            Glyph::Window,
            Message::Project(window_id, ProjectMessage::MoveTabToWindow),
            "Move tab to new window",
            None,
            IconTone::Neutral,
            theme::TOOLBAR_BUTTON,
        ),
        divider,
        command_trigger(window_id),
    ]
    .spacing(theme::SPACE_1)
    .align_y(Alignment::Center);

    container(row![context, space::horizontal(), actions].align_y(Alignment::Center))
        .height(theme::TOP_BAR_HEIGHT)
        .width(Fill)
        .align_y(Alignment::Center)
        .padding(Padding {
            top: 0.0,
            right: theme::SPACE_3,
            bottom: 0.0,
            left: theme::SPACE_3,
        })
        .style(theme::panel(theme::SURFACE))
        .into()
}

/// The command-palette trigger: a dark input-style field showing the shortcut
/// so the palette never depends on the user remembering it.
fn command_trigger(window_id: window::Id) -> Element<'static, Message> {
    let content = container(
        row![
            icons::icon(Glyph::Search, 13.0, theme::TEXT_MUTED),
            text("Commands").size(12.0).color(theme::TEXT_MUTED),
            space::horizontal(),
            widgets::kbd("Ctrl+K"),
        ]
        .spacing(theme::SPACE_2)
        .align_y(Alignment::Center),
    )
    .width(Fill)
    .height(Fill)
    .align_y(Alignment::Center)
    .padding(Padding {
        top: 0.0,
        right: theme::SPACE_2,
        bottom: 0.0,
        left: theme::SPACE_2,
    });

    button(content)
        .style(theme::command_trigger)
        .width(200.0)
        .height(theme::TOOLBAR_BUTTON)
        .padding(0)
        .on_press(Message::Project(window_id, ProjectMessage::OpenPalette))
        .into()
}

/// The left tool-window area: a 32 px stripe of section buttons, a hairline,
/// the active tool window's panel, and the selected-connection action strip.
/// The outer width is the persisted `sidebar_width`, including the stripe.
fn sidebar<'a>(
    state: &'a AppState,
    p: &'a ProjectState,
    window_id: window::Id,
) -> Element<'a, Message> {
    let connections: Vec<_> = state
        .store
        .as_ref()
        .map(|unlocked| unlocked.inventory.connections_for(p.project_id))
        .unwrap_or_default();

    // Text budgets track the live width so dragging the handle re-truncates
    // names and hosts instead of overflowing the panel. The budget subtracts
    // the stripe, dividing hairline, panel padding, row padding, status slot,
    // and scrollbar gutter.
    let text_budget = (p.sidebar_width - theme::TOOL_WINDOW_STRIPE_WIDTH - 55.0).max(80.0);

    let panel_body: Element<'a, Message> = match p.active_section {
        SidebarSection::Connections => connections_panel(p, &connections, text_budget, window_id),
        SidebarSection::SshConfig => ssh_config_panel(p, text_budget, window_id),
        SidebarSection::Workflows => workflows_panel(),
    };

    let stripe = container(
        column![
            stripe_button(
                Glyph::Server,
                p.active_section == SidebarSection::Connections,
                SidebarSection::Connections,
                "Connections",
                window_id,
            ),
            stripe_button(
                Glyph::Terminal,
                p.active_section == SidebarSection::SshConfig,
                SidebarSection::SshConfig,
                "SSH Config",
                window_id,
            ),
            stripe_button(
                Glyph::Workflow,
                p.active_section == SidebarSection::Workflows,
                SidebarSection::Workflows,
                "Workflows",
                window_id,
            ),
        ]
        .spacing(theme::SPACE_1)
        .padding(Padding {
            top: theme::SPACE_1,
            right: 0.0,
            bottom: 0.0,
            left: 0.0,
        }),
    )
    .width(Length::Fixed(theme::TOOL_WINDOW_STRIPE_WIDTH))
    .height(Fill)
    .style(theme::panel(theme::BACKGROUND));

    let stripe_edge = container("")
        .width(1.0)
        .height(Fill)
        .style(theme::panel(theme::BORDER));

    container(row![stripe, stripe_edge, panel_body].height(Fill))
        .width(Length::Fixed(p.sidebar_width))
        .height(Fill)
        .style(theme::panel(theme::SURFACE))
        .into()
}

/// One tool-window stripe button for a sidebar section.
fn stripe_button(
    glyph: Glyph,
    selected: bool,
    section: SidebarSection,
    label: &str,
    window_id: window::Id,
) -> Element<'static, Message> {
    widgets::tool_window_button(
        glyph,
        selected,
        Message::Project(window_id, ProjectMessage::SelectSection(section)),
        label,
    )
}

/// The Connections tool window: two-line connection rows and the
/// selected-connection action strip at the bottom.
fn connections_panel<'a>(
    p: &'a ProjectState,
    connections: &[&Connection],
    text_budget: f32,
    window_id: window::Id,
) -> Element<'a, Message> {
    let mut rows = column![].spacing(2.0).width(Fill);
    if connections.is_empty() {
        rows = rows.push(empty_hint("No saved connections yet"));
    }
    for connection in connections {
        rows = rows.push(connection_row(
            p,
            connection.id,
            &connection.name,
            &connection.target,
            text_budget,
            window_id,
        ));
    }

    let header = tool_window_header(
        "Connections",
        Some(widgets::icon_button(
            Glyph::Plus,
            Message::Project(window_id, ProjectMessage::NewConnection),
            "New connection",
            None,
            IconTone::Neutral,
            theme::COMPACT_BUTTON,
        )),
    );
    let list = Scrollable::new(container(rows).width(Fill).padding(Padding {
        top: theme::SPACE_1,
        right: theme::SPACE_2,
        bottom: theme::SPACE_2,
        left: theme::SPACE_2,
    }))
    .id(Id::new("rovik-sidebar"))
    .direction(theme::vertical_scrollbar())
    .style(theme::scrollable_style)
    .width(Fill)
    .height(Fill);

    let selected_name = match &p.selection {
        SidebarSelection::Connection(id) => connections
            .iter()
            .find(|connection| connection.id == *id)
            .map(|connection| connection.name.as_str()),
        SidebarSelection::Alias(_) | SidebarSelection::None => None,
    };

    column![
        header,
        container(list).width(Fill).height(Fill),
        selection_actions(p, selected_name, window_id),
    ]
    .width(Fill)
    .height(Fill)
    .into()
}

/// The SSH Config tool window: literal `~/.ssh/config` host aliases.
fn ssh_config_panel<'a>(
    p: &'a ProjectState,
    text_budget: f32,
    window_id: window::Id,
) -> Element<'a, Message> {
    let mut rows = column![].spacing(2.0).width(Fill);
    if p.ssh_aliases.is_empty() {
        rows = rows.push(empty_hint("No hosts in ~/.ssh/config"));
    }
    for alias in &p.ssh_aliases {
        rows = rows.push(alias_row(p, alias, text_budget, window_id));
    }

    let header = tool_window_header("SSH Config", None);
    let list = Scrollable::new(container(rows).width(Fill).padding(Padding {
        top: theme::SPACE_1,
        right: theme::SPACE_2,
        bottom: theme::SPACE_2,
        left: theme::SPACE_2,
    }))
    .id(Id::new("rovik-sidebar-ssh"))
    .direction(theme::vertical_scrollbar())
    .style(theme::scrollable_style)
    .width(Fill)
    .height(Fill);

    column![header, list].width(Fill).height(Fill).into()
}

/// The Workflows tool window: a muted placeholder until workflows exist.
fn workflows_panel<'a>() -> Element<'a, Message> {
    let header = tool_window_header("Workflows", None);
    let hint = container(empty_hint("Workflows are coming soon."))
        .width(Fill)
        .padding(Padding {
            top: 0.0,
            right: theme::SPACE_2,
            bottom: 0.0,
            left: theme::SPACE_2,
        });
    column![header, hint].width(Fill).height(Fill).into()
}

/// A tool-window header: a 32 px row with the section title and an optional
/// icon-only action, followed by a hairline divider.
fn tool_window_header<'a>(
    title: &str,
    action: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let has_action = action.is_some();
    let mut header = row![
        text(title.to_owned())
            .size(12.0)
            .font(theme::ui_medium())
            .color(theme::TEXT)
    ]
    .spacing(theme::SPACE_2)
    .align_y(Alignment::Center);
    if let Some(action) = action {
        header = header.push(space::horizontal()).push(action);
    }
    let header = container(header)
        .height(theme::TOOL_WINDOW_HEADER_HEIGHT)
        .width(Fill)
        .align_y(Alignment::Center)
        .padding(Padding {
            top: 0.0,
            right: if has_action {
                theme::SPACE_1
            } else {
                theme::SPACE_3
            },
            bottom: 0.0,
            left: theme::SPACE_3,
        })
        .style(theme::panel(theme::SURFACE));
    column![header, hairline()].width(Fill).into()
}

/// A subtle placeholder for an empty tool window.
fn empty_hint(label: &str) -> Element<'static, Message> {
    container(text(label.to_owned()).size(11.5).color(theme::TEXT_FAINT))
        .padding(Padding {
            top: theme::SPACE_2,
            right: theme::SPACE_2,
            bottom: theme::SPACE_2,
            left: theme::SPACE_2,
        })
        .into()
}

/// A two-line saved-connection row: environment dot and name on the first
/// line, muted monospace target on the second. Clicking connects; the
/// selection drives the tool window's action strip.
fn connection_row<'a>(
    p: &'a ProjectState,
    connection_id: u64,
    name: &str,
    target: &str,
    text_budget: f32,
    window_id: window::Id,
) -> Element<'a, Message> {
    let selected = matches!(
        &p.selection,
        SidebarSelection::Connection(id) if *id == connection_id
    );

    let status_slot: Element<'a, Message> = match p.tags.get(&connection_id).copied() {
        Some(tag) => widgets::status_dot(theme::env_tag_color(tag), 14.0),
        None => container("").width(14.0).height(14.0).into(),
    };
    let name_budget = (text_budget - 18.0).max(40.0);
    let target_budget = (text_budget - 18.0).max(40.0);
    let content = column![
        row![
            status_slot,
            text(theme::truncate_for_width(name, name_budget, 6.9))
                .size(12.5)
                .font(theme::ui_medium())
                .color(theme::TEXT),
        ]
        .spacing(theme::SPACE_1)
        .align_y(Alignment::Center),
        container(
            text(theme::truncate_for_width(target, target_budget, 6.2))
                .size(10.5)
                .font(theme::mono_font())
                .color(if selected {
                    theme::TEXT
                } else {
                    theme::TEXT_MUTED
                }),
        )
        .padding(Padding {
            top: 0.0,
            right: 0.0,
            bottom: 0.0,
            left: 18.0,
        }),
    ]
    .spacing(1.0)
    .width(Fill);

    button(content)
        .style(move |palette, status| theme::row_button(palette, status, selected))
        .width(Fill)
        .padding(Padding {
            top: 6.0,
            right: theme::SPACE_2,
            bottom: 6.0,
            left: theme::SPACE_2,
        })
        .on_press(Message::Project(
            window_id,
            ProjectMessage::ConnectSaved(connection_id),
        ))
        .into()
}

/// A single-line `~/.ssh/config` alias row. Aliases are literal config data,
/// so they render in monospace next to a terminal glyph.
fn alias_row<'a>(
    p: &'a ProjectState,
    alias: &str,
    text_budget: f32,
    window_id: window::Id,
) -> Element<'a, Message> {
    let selected = matches!(
        &p.selection,
        SidebarSelection::Alias(name) if name == alias
    );
    let budget = (text_budget - 24.0).max(40.0);
    let content = row![
        icons::icon(
            Glyph::Terminal,
            12.0,
            if selected {
                theme::TEXT
            } else {
                theme::TEXT_FAINT
            },
        ),
        text(theme::truncate_for_width(alias, budget, 6.8))
            .size(11.5)
            .font(theme::mono_font())
            .color(theme::TEXT),
    ]
    .spacing(theme::SPACE_2)
    .align_y(Alignment::Center);

    button(content)
        .style(move |palette, status| theme::row_button(palette, status, selected))
        .width(Fill)
        .padding(Padding {
            top: 6.0,
            right: theme::SPACE_2,
            bottom: 6.0,
            left: theme::SPACE_2,
        })
        .on_press(Message::Project(
            window_id,
            ProjectMessage::ConnectAlias(alias.to_owned()),
        ))
        .into()
}

/// The selected-connection action strip at the bottom of the Connections tool
/// window: icon-only edit and delete controls with hover tooltips. It is
/// hidden in the SSH Config and Workflows tool windows.
fn selection_actions<'a>(
    p: &'a ProjectState,
    name: Option<&str>,
    window_id: window::Id,
) -> Element<'a, Message> {
    if p.active_section != SidebarSection::Connections {
        return container("").height(0.0).into();
    }
    let (SidebarSelection::Connection(id), Some(name)) = (&p.selection, name) else {
        return container("").height(0.0).into();
    };
    let id = *id;
    let budget = (p.sidebar_width - theme::TOOL_WINDOW_STRIPE_WIDTH - 133.0).max(24.0);
    let actions = row![
        text(theme::truncate_for_width(name, budget, 6.3))
            .size(11.0)
            .font(theme::ui_medium())
            .color(theme::TEXT_MUTED),
        space::horizontal(),
        widgets::icon_button(
            Glyph::Edit,
            Message::Project(window_id, ProjectMessage::EditConnection(id)),
            "Edit connection",
            None,
            IconTone::Neutral,
            theme::COMPACT_BUTTON,
        ),
        widgets::icon_button(
            Glyph::Trash,
            Message::Project(window_id, ProjectMessage::DeleteConnection(id)),
            "Delete connection",
            None,
            IconTone::Danger,
            theme::COMPACT_BUTTON,
        ),
    ]
    .spacing(2.0)
    .align_y(Alignment::Center);

    column![
        hairline(),
        container(actions).width(Fill).padding(Padding {
            top: theme::SPACE_1,
            right: theme::SPACE_2,
            bottom: theme::SPACE_1,
            left: theme::SPACE_3,
        }),
    ]
    .width(Fill)
    .into()
}

/// The drag handle between the sidebar and the workspace: a 3 px grab strip
/// with a centred hairline that turns accent while dragging.
fn sidebar_resize_handle(p: &ProjectState, window_id: window::Id) -> Element<'_, Message> {
    let line = container("")
        .width(1.0)
        .height(Fill)
        .style(theme::panel(if p.sidebar_resizing {
            theme::ACCENT
        } else {
            theme::BORDER
        }));
    let strip = container(line)
        .width(Length::Fixed(theme::SIDEBAR_HANDLE_WIDTH))
        .height(Fill)
        .center_x(Length::Fixed(theme::SIDEBAR_HANDLE_WIDTH))
        .style(theme::resize_handle_track(p.sidebar_resizing));

    mouse_area(strip)
        .interaction(mouse::Interaction::ResizingHorizontally)
        .on_press(Message::Project(
            window_id,
            ProjectMessage::SidebarResizeStarted,
        ))
        .into()
}

/// The editor tab strip: 32 px tabs with top-rounded corners, the active tab
/// on the canvas tone with a 2 px accent bottom indicator, icon-only close
/// buttons, a pinned new-tab button, and a hairline above the viewport.
fn tab_bar(p: &ProjectState, window_id: window::Id) -> Element<'_, Message> {
    let inner_height = theme::TAB_BAR_HEIGHT - 1.0;
    let mut tabs = row![].spacing(2.0).align_y(Vertical::Bottom);
    for (index, tab) in p.tabs.iter().enumerate() {
        tabs = tabs.push(tab_item(
            index,
            &tab.title,
            index == p.active_tab,
            window_id,
        ));
    }

    let strip = Scrollable::new(
        tabs.padding(Padding {
            top: 0.0,
            right: theme::SPACE_1,
            bottom: 0.0,
            left: theme::SPACE_2,
        })
        .height(Length::Fixed(inner_height))
        .align_y(Vertical::Bottom),
    )
    .direction(theme::hidden_horizontal_scrollbar())
    .width(Fill)
    .height(Fill);

    let new_tab = widgets::icon_button(
        Glyph::Plus,
        Message::Project(window_id, ProjectMessage::NewTab),
        "New tab",
        None,
        IconTone::Neutral,
        theme::COMPACT_BUTTON,
    );

    container(
        column![
            row![
                container(strip).width(Fill).height(Fill),
                container(new_tab).padding(Padding {
                    top: 0.0,
                    right: theme::SPACE_2,
                    bottom: 0.0,
                    left: theme::SPACE_1,
                }),
            ]
            .height(Length::Fixed(inner_height))
            .align_y(Alignment::Center),
            hairline(),
        ]
        .width(Fill),
    )
    .width(Fill)
    .style(theme::panel(theme::SURFACE))
    .into()
}

/// One tab: a select button plus a 20 px icon-only close button over the tab
/// surface, with a 2 px accent indicator along the bottom edge when active.
fn tab_item<'a>(
    index: usize,
    title: &str,
    active: bool,
    window_id: window::Id,
) -> Element<'a, Message> {
    let label = container(text(theme::truncate(title, 26)).size(12.0).font(if active {
        theme::ui_medium()
    } else {
        theme::ui_regular()
    }))
    .height(Fill)
    .align_y(Alignment::Center)
    .padding(Padding {
        top: 0.0,
        right: theme::SPACE_1,
        bottom: 0.0,
        left: 10.0,
    });
    let select = button(label)
        .style(theme::tab_select_button(active))
        .height(Fill)
        .padding(0)
        .on_press(Message::Project(
            window_id,
            ProjectMessage::TabSelected(index),
        ));

    let close = {
        let icon = container(icons::raw(Glyph::Close, 11.0))
            .width(Fill)
            .height(Fill)
            .center_x(Fill)
            .center_y(Fill);
        let close = button(icon)
            .width(Length::Fixed(20.0))
            .height(Length::Fixed(20.0))
            .padding(0)
            .style(theme::ghost_button)
            .on_press(Message::Project(window_id, ProjectMessage::TabClose(index)));
        widgets::with_tooltip(close, "Close tab", None, Position::Bottom)
    };

    let indicator = container("")
        .height(2.0)
        .width(Fill)
        .style(theme::panel(if active {
            theme::ACCENT
        } else {
            Color::TRANSPARENT
        }));

    container(
        column![
            row![select, close]
                .spacing(0.0)
                .align_y(Alignment::Center)
                .height(Length::Fixed(32.0))
                .padding(Padding {
                    top: 0.0,
                    right: theme::SPACE_1,
                    bottom: 0.0,
                    left: 0.0,
                }),
            indicator,
        ]
        .width(Length::Shrink),
    )
    .height(Length::Fixed(34.0))
    .style(theme::tab_surface(active))
    .into()
}

/// The Jobs bottom tool window: a 28 px header with a chevron toggle, a
/// compact live-count badge, and an icon-only Clear action, expanding to a
/// scrollable log on the canvas tone.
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
    .padding([2.0, theme::SPACE_2])
    .style(|_| container::Style {
        background: Some(Background::Color(theme::BACKGROUND)),
        border: Border {
            width: 1.0,
            color: theme::BORDER,
            radius: theme::RADIUS_XS.into(),
        },
        ..container::Style::default()
    });

    let toggle = widgets::icon_button(
        if p.drawer_open {
            Glyph::ChevronDown
        } else {
            Glyph::ChevronUp
        },
        Message::Project(window_id, ProjectMessage::DrawerToggled),
        if p.drawer_open {
            "Collapse jobs"
        } else {
            "Expand jobs"
        },
        None,
        IconTone::Neutral,
        theme::COMPACT_BUTTON,
    );

    let header = row![
        toggle,
        text("Jobs")
            .size(12.0)
            .font(theme::ui_medium())
            .color(theme::TEXT_MUTED),
        badge,
        space::horizontal(),
        widgets::icon_button_maybe(
            Glyph::Clear,
            (!p.jobs.is_empty()).then(|| Message::Project(window_id, ProjectMessage::JobsCleared)),
            "Clear jobs",
            None,
            IconTone::Neutral,
            theme::COMPACT_BUTTON,
        ),
    ]
    .spacing(theme::SPACE_2)
    .align_y(Alignment::Center)
    .padding(Padding {
        top: 0.0,
        right: theme::SPACE_2,
        bottom: 0.0,
        left: theme::SPACE_2,
    });

    let header = container(header)
        .height(theme::DRAWER_COLLAPSED_HEIGHT)
        .width(Fill)
        .align_y(Alignment::Center)
        .style(theme::panel(theme::SURFACE));

    if !p.drawer_open {
        return header.into();
    }

    let mut jobs = column![].spacing(0.0).width(Fill);
    if p.jobs.is_empty() {
        jobs = jobs.push(
            container(text("No jobs yet").size(11.5).color(theme::TEXT_FAINT)).padding(Padding {
                top: theme::SPACE_1,
                right: theme::SPACE_3,
                bottom: 0.0,
                left: theme::SPACE_3,
            }),
        );
    }
    for job in p.jobs.iter().rev() {
        let (glyph, color) = match job.kind {
            JobKind::Info => (Glyph::Info, theme::TEXT_MUTED),
            JobKind::Success => (Glyph::Success, theme::SUCCESS),
            JobKind::Error => (Glyph::Failed, theme::DANGER),
        };
        jobs = jobs.push(
            row![
                icons::icon(glyph, 12.0, color),
                text(job.text.clone())
                    .size(11.5)
                    .color(theme::TEXT_MUTED)
                    .wrapping(Wrapping::WordOrGlyph),
            ]
            .spacing(theme::SPACE_2)
            .align_y(Alignment::Center)
            .padding(Padding {
                top: 3.0,
                right: theme::SPACE_3,
                bottom: 3.0,
                left: theme::SPACE_3,
            }),
        );
    }

    let log = Scrollable::new(container(jobs).width(Fill).padding(Padding {
        top: 2.0,
        right: 0.0,
        bottom: theme::SPACE_1,
        left: 0.0,
    }))
    .id(Id::new("rovik-jobs"))
    .direction(theme::vertical_scrollbar())
    .style(theme::scrollable_style)
    .height(theme::DRAWER_HEIGHT - theme::DRAWER_COLLAPSED_HEIGHT)
    .width(Fill);

    container(
        column![
            header,
            container(log)
                .width(Fill)
                .style(theme::panel(theme::BACKGROUND)),
        ]
        .width(Fill),
    )
    .width(Fill)
    .height(theme::DRAWER_HEIGHT)
    .style(theme::panel(theme::SURFACE))
    .into()
}

/// The quiet status bar: connection count on the left, save failures when
/// present, the command-palette hint on the right, and the invisible
/// terminal-cell metrics probe.
fn status_bar<'a>(state: &'a AppState, p: &'a ProjectState) -> Element<'a, Message> {
    let connected = p
        .terminals()
        .iter()
        .filter(|(_, _, session)| session.status.is_live())
        .count();

    let mut left = row![
        widgets::status_dot(
            if connected > 0 {
                theme::SUCCESS
            } else {
                theme::TEXT_FAINT
            },
            14.0,
        ),
        text(format!("{connected} connected"))
            .size(11.0)
            .font(theme::mono_font())
            .color(theme::TEXT_MUTED),
    ]
    .spacing(theme::SPACE_2)
    .align_y(Alignment::Center);
    if let Some(error) = &state.save_error {
        left = left
            .push(icons::icon(Glyph::Failed, 12.0, theme::DANGER))
            .push(
                text(theme::truncate(&format!("Layout not saved: {error}"), 72))
                    .size(11.0)
                    .color(theme::DANGER),
            );
    }

    let content = row![
        left,
        space::horizontal(),
        widgets::kbd("Ctrl+K"),
        text("for commands").size(11.0).color(theme::TEXT_FAINT),
        // The cell-metrics probe: an invisible monospace glyph whose laid-out
        // bounds give the terminal cell size, queried through widget selectors.
        // `Text` cannot carry an id, so the probe lives in an identified
        // container that shrink-wraps the glyph.
        container(
            text("M")
                .size(theme::TERM_SIZE)
                .line_height(theme::TERM_LINE_HEIGHT)
                .font(theme::mono_font())
                .color(Color::TRANSPARENT),
        )
        .id(theme::cell_probe_id()),
    ]
    .spacing(theme::SPACE_2)
    .align_y(Alignment::Center)
    .padding(Padding {
        top: 0.0,
        right: theme::SPACE_3,
        bottom: 0.0,
        left: theme::SPACE_3,
    });

    container(content)
        .height(theme::STATUS_BAR_HEIGHT)
        .width(Fill)
        .align_y(Alignment::Center)
        .style(theme::panel(theme::SURFACE))
        .into()
}
