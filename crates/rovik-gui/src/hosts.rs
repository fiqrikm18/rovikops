//! Project navigator: projects, authentication, saved connections, SSH config
//! aliases, and header actions.
//!
//! The panel receives all state explicitly and returns an action instead of
//! reaching into the app, so it can be rendered and tested in isolation.
//! All spacing and sizing follow the design tokens in [`crate::design`].

use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Frame, Key, Pos2, Rect, RichText,
    ScrollArea, Sense, Vec2, WidgetInfo, WidgetType,
};
use rovik_store::{AuthMode, Connection, Inventory};

use crate::auth::{AuthDraft, mode_label};
use crate::design::{dim, margin_all, space, text};
use crate::icons::Icon;
use crate::ids;
use crate::theme::Palette;
use crate::widgets::{
    ButtonKind, IconButton, button, paint_dot, paint_focus_ring, section_caption, text_input,
    text_input_password, tool_window_header,
};

/// Action requested by an interaction in the project navigator.
pub(crate) enum HostsAction {
    /// Connect to a typed quick-connect target or SSH config alias.
    Connect(String),
    /// Connect using a saved connection record.
    ConnectSaved(u64),
    /// Reload `~/.ssh/config`.
    Reload,
    /// Hide the navigator panel.
    Hide,
    /// Open the inventory master-password unlock/setup dialog.
    UnlockInventory,
}

/// Navigator UI state owned by the app across frames.
#[derive(Default)]
pub(crate) struct NavigatorState {
    pub(crate) auth: AuthDraft,
    pub(crate) error: Option<String>,
}

pub(crate) struct HostsPanel<'a> {
    pub(crate) state: &'a mut NavigatorState,
    pub(crate) inventory: &'a mut Inventory,
    pub(crate) store_error: Option<&'a str>,
    /// True while the encrypted inventory is locked; project and connection
    /// management is disabled and an unlock action is offered instead.
    pub(crate) locked: bool,
    pub(crate) aliases: &'a [String],
    pub(crate) config_error: Option<&'a str>,
    pub(crate) pending_targets: &'a [String],
    pub(crate) active_targets: &'a [String],
    pub(crate) selected_target: Option<&'a str>,
    pub(crate) palette: &'a Palette,
}

impl HostsPanel<'_> {
    pub(crate) fn show(self, ui: &mut egui::Ui) -> Option<HostsAction> {
        let HostsPanel {
            state,
            inventory,
            store_error,
            locked,
            aliases,
            config_error,
            pending_targets,
            active_targets,
            selected_target,
            palette,
        } = self;
        let mut action = None;
        let mut reload_clicked = false;
        let mut hide_clicked = false;
        tool_window_header(ui, "Project", palette, |ui| {
            if IconButton::new(Icon::Hide, palette)
                .tooltip("Hide navigator (Ctrl+B)")
                .show(ui)
                .clicked()
            {
                hide_clicked = true;
            }
            if IconButton::new(Icon::Reload, palette)
                .tooltip("Reload SSH config")
                .show(ui)
                .clicked()
            {
                reload_clicked = true;
            }
        });
        if hide_clicked {
            return Some(HostsAction::Hide);
        }
        if reload_clicked {
            return Some(HostsAction::Reload);
        }

        Frame::NONE
            .inner_margin(margin_all(space::TWO))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ScrollArea::vertical()
                    .id_salt(ids::NAVIGATOR_SCROLL)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        show_project_section(
                            ui,
                            state,
                            inventory,
                            palette,
                            store_error,
                            locked,
                            &mut action,
                        );
                        show_authentication_section(ui, &mut state.auth, palette);
                        show_connections_section(
                            ui,
                            state,
                            inventory,
                            palette,
                            locked,
                            pending_targets,
                            active_targets,
                            selected_target,
                            &mut action,
                        );
                        show_ssh_config_section(
                            ui,
                            aliases,
                            config_error,
                            palette,
                            pending_targets,
                            active_targets,
                            selected_target,
                            state.auth.resolve().is_ok(),
                            &mut action,
                        );
                    });
            });

        action
    }
}

/// A target split into its display fields for the connection dialog.
#[allow(dead_code)]
struct TargetParts {
    user: String,
    host: String,
    port: String,
}

/// Compose `user@host:port`, omitting blank parts so SSH config defaults apply.
#[allow(dead_code)]
fn compose_target(user: &str, host: &str, port: &str) -> String {
    let user = user.trim();
    let host = host.trim();
    let port = port.trim();
    let mut target = String::new();
    if !user.is_empty() {
        target.push_str(user);
        target.push('@');
    }
    target.push_str(host);
    if !port.is_empty() {
        target.push(':');
        target.push_str(port);
    }
    target
}

/// Decompose a saved target into display fields, mirroring the `rovik-ssh`
/// target grammar including bracketed IPv6. A bare alias lands in `host`.
#[allow(dead_code)]
fn decompose_target(target: &str) -> TargetParts {
    let target = target.trim();
    let (user, destination) = match target.split_once('@') {
        Some((user, destination)) => (user.to_owned(), destination),
        None => (String::new(), target),
    };
    let (host, port) = if let Some(rest) = destination.strip_prefix('[') {
        match rest.find(']') {
            Some(close) => {
                let host = format!("[{}]", &rest[..close]);
                let tail = &rest[close + 1..];
                (host, tail.strip_prefix(':').unwrap_or("").to_owned())
            }
            None => (destination.to_owned(), String::new()),
        }
    } else {
        match destination.matches(':').count() {
            1 => match destination.split_once(':') {
                Some((host, port)) => (host.to_owned(), port.to_owned()),
                None => (destination.to_owned(), String::new()),
            },
            // No colon, or several (a bare IPv6 literal): all host.
            _ => (destination.to_owned(), String::new()),
        }
    };
    TargetParts { user, host, port }
}

fn show_project_section(
    ui: &mut egui::Ui,
    state: &mut NavigatorState,
    inventory: &mut Inventory,
    palette: &Palette,
    store_error: Option<&str>,
    locked: bool,
    action: &mut Option<HostsAction>,
) {
    if locked {
        ui.add_space(space::TWO);
        ui.label(
            RichText::new("Inventory locked")
                .size(text::BODY)
                .color(palette.text_secondary_color()),
        );
        ui.add_space(space::ONE);
        muted_note(
            ui,
            palette,
            "Unlock the encrypted inventory to manage projects and saved connections.",
        );
        ui.add_space(space::ONE);
        if button(ui, "Unlock inventory", ButtonKind::Primary, palette, true).clicked() {
            *action = Some(HostsAction::UnlockInventory);
        }
        return;
    }

    if let Some(error) = store_error {
        ui.label(
            RichText::new(format!("Inventory error: {error}"))
                .size(text::META)
                .color(palette.alert_color()),
        );
        ui.add_space(space::ONE);
    }

    let projects: Vec<(u64, String)> = inventory
        .projects()
        .iter()
        .map(|p| (p.id, p.name.clone()))
        .collect();
    for (project_id, project_name) in projects {
        let selected = inventory.active_project_id() == Some(project_id);
        ui.horizontal(|ui| {
            let radio = ui.radio(selected, project_name.as_str());
            if radio.clicked() {
                if let Err(error) = inventory.set_active_project(project_id) {
                    state.error = Some(error.to_string());
                } else {
                    state.error = None;
                    *action = Some(HostsAction::Hide);
                }
            }
        });
    }
}

fn show_authentication_section(ui: &mut egui::Ui, auth: &mut AuthDraft, palette: &Palette) {
    ui.add_space(space::THREE);
    section_caption(ui, "Authentication", palette);
    ui.add_space(space::ONE);
    let mut mode = auth.mode;
    egui::ComboBox::from_id_salt(ids::AUTH_METHOD_COMBO)
        .selected_text(mode_label(mode))
        .width(ui.available_width())
        .show_ui(ui, |ui| {
            for option in AuthMode::ALL {
                ui.selectable_value(&mut mode, option, mode_label(option));
            }
        });
    auth.mode = mode;
    ui.add_space(space::ONE);
    match auth.mode {
        AuthMode::Auto => {
            muted_note(
                ui,
                palette,
                "Tries keys, then password and keyboard-interactive prompts.",
            );
        }
        AuthMode::PublicKey => {
            field_label(ui, "Private key path", palette);
            text_input(
                ui,
                &mut auth.key_path,
                "agent / config / default keys",
                ui.available_width(),
                palette,
            );
            ui.add_space(space::ONE);
            field_label(ui, "Certificate path (optional)", palette);
            text_input(
                ui,
                &mut auth.cert_path,
                "id_ed25519-cert.pub",
                ui.available_width(),
                palette,
            );
            ui.add_space(space::ONE);
            muted_note(
                ui,
                palette,
                "Blank key uses ssh-agent, SSH config identities, or default keys.",
            );
        }
        AuthMode::Password => {
            field_label(ui, "Password", palette);
            text_input_password(
                ui,
                &mut auth.password,
                "Prompt when blank",
                ui.available_width(),
                palette,
            );
            ui.add_space(space::ONE);
            muted_note(ui, palette, "Kept in memory only; clears after connecting.");
        }
        AuthMode::KeyboardInteractive => {
            muted_note(
                ui,
                palette,
                "Server prompts open in a dialog while connecting.",
            );
        }
    }
    if let Err(error) = auth.resolve() {
        ui.add_space(space::ONE);
        ui.label(
            RichText::new(error)
                .size(text::META)
                .color(palette.alert_color()),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn show_connections_section(
    ui: &mut egui::Ui,
    _state: &mut NavigatorState,
    inventory: &Inventory,
    palette: &Palette,
    locked: bool,
    pending_targets: &[String],
    active_targets: &[String],
    selected_target: Option<&str>,
    action: &mut Option<HostsAction>,
) {
    ui.add_space(space::THREE);
    if locked {
        section_caption(ui, "Connections", palette);
        ui.add_space(space::ONE);
        muted_note(
            ui,
            palette,
            "Inventory locked — unlock to see saved connections.",
        );
        return;
    }
    section_caption(ui, "Connections", palette);
    ui.add_space(space::ONE);

    if let Some(project_id) = inventory.active_project_id() {
        let connections = inventory.connections_for(project_id);
        if connections.is_empty() {
            ui.add_space(space::ONE);
            muted_note(ui, palette, "No saved connections in this project.");
        } else {
            ui.add_space(space::ONE);
            for connection in connections {
                let target = connection.target.as_str();
                let active = active_targets.iter().any(|item| item == target);
                let pending = pending_targets.iter().any(|item| item == target);
                let selected = selected_target == Some(target);
                let dot_color = if active {
                    palette.ssh_accent_color()
                } else if pending {
                    palette.warn_color()
                } else {
                    palette.text_muted_color()
                };
                let state_hint = if active {
                    "Connected — click to open a new tab"
                } else if pending {
                    "Connecting — click to view"
                } else {
                    "Click to connect"
                };
                let tooltip = format!(
                    "{} · {} — {state_hint}",
                    connection.target,
                    mode_label(connection.auth.mode)
                );
                if saved_connection_row(ui, connection, selected, dot_color, &tooltip, palette) {
                    *action = Some(HostsAction::ConnectSaved(connection.id));
                }
            }
        }
    } else {
        ui.add_space(space::ONE);
        muted_note(ui, palette, "Create a project to save connections.");
    }
}

#[allow(clippy::too_many_arguments)]
fn show_ssh_config_section(
    ui: &mut egui::Ui,
    aliases: &[String],
    config_error: Option<&str>,
    palette: &Palette,
    pending_targets: &[String],
    active_targets: &[String],
    selected_target: Option<&str>,
    auth_valid: bool,
    action: &mut Option<HostsAction>,
) {
    ui.add_space(space::THREE);
    section_caption(ui, "SSH config", palette);
    ui.add_space(space::ONE);
    if let Some(error) = config_error {
        ui.label(
            RichText::new(format!("SSH config error: {error}"))
                .size(text::BODY)
                .color(palette.alert_color()),
        );
        ui.add_space(space::ONE);
    }
    if aliases.is_empty() {
        muted_note(ui, palette, "No literal hosts found in SSH config.");
        return;
    }
    ui.spacing_mut().item_spacing.y = space::ONE;
    for alias in aliases {
        let active = active_targets.iter().any(|target| target == alias);
        let pending = pending_targets.iter().any(|target| target == alias);
        let selected = selected_target == Some(alias.as_str());
        let dot_color = if active {
            palette.ssh_accent_color()
        } else if pending {
            palette.warn_color()
        } else {
            palette.text_muted_color()
        };
        let tooltip = if active {
            "Connected tab — click to activate"
        } else if pending {
            "Connecting — click to view"
        } else {
            "Open a new terminal tab"
        };
        if host_row(ui, alias, selected, dot_color, tooltip, palette) && auth_valid {
            *action = Some(HostsAction::Connect(alias.clone()));
        }
    }
}

fn field_label(ui: &mut egui::Ui, label: &str, palette: &Palette) {
    ui.label(
        RichText::new(label)
            .size(text::META)
            .color(palette.text_secondary_color()),
    );
}

fn muted_note(ui: &mut egui::Ui, palette: &Palette, note: &str) {
    ui.label(
        RichText::new(note)
            .size(text::META)
            .color(palette.text_muted_color()),
    );
}

fn saved_connection_row(
    ui: &mut egui::Ui,
    connection: &Connection,
    selected: bool,
    dot_color: Color32,
    tooltip: &str,
    palette: &Palette,
) -> bool {
    let width = ui.available_width();
    let (rect, row_response) =
        ui.allocate_exact_size(Vec2::new(width, dim::TREE_ROW_HEIGHT), Sense::click());
    row_response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &connection.name));
    let hovered = row_response.hovered();
    let pressed = row_response.is_pointer_button_down_on();
    let fill = if selected {
        palette.selected_color()
    } else if pressed {
        palette.pressed_color()
    } else if hovered {
        palette.hover_color()
    } else {
        Color32::TRANSPARENT
    };
    let radius = CornerRadius::same(dim::TREE_ROW_RADIUS as u8);
    let painter = ui.painter_at(rect);
    if fill != Color32::TRANSPARENT {
        painter.rect_filled(rect, radius, fill);
    }
    if row_response.has_focus() {
        paint_focus_ring(ui.painter(), rect, radius, palette);
    }

    let dot_center = Pos2::new(
        rect.left() + dim::TREE_ROW_PADDING_H + dim::STATUS_DOT_SIZE * 0.5,
        rect.center().y,
    );
    paint_dot(&painter, dot_center, dot_color);
    let text_x = rect.left() + dim::TREE_ROW_PADDING_H + dim::STATUS_DOT_SIZE + space::TWO;
    let text_right = rect.right() - dim::TREE_ROW_PADDING_H;
    let clip = Rect::from_min_max(
        Pos2::new(text_x, rect.top()),
        Pos2::new(text_right, rect.bottom()),
    );
    let text_painter = ui.painter_at(clip);
    let font = FontId::new(text::BODY, FontFamily::Proportional);
    let galley = text_painter.layout_no_wrap(connection.name.clone(), font, palette.text_color());
    text_painter.galley(
        Pos2::new(text_x, rect.center().y - galley.size().y * 0.5),
        galley,
        palette.text_color(),
    );

    let response = row_response
        .on_hover_text(tooltip)
        .on_hover_cursor(CursorIcon::PointingHand);
    if response.clicked() {
        response.request_focus();
        true
    } else {
        response.has_focus()
            && ui.input(|input| input.key_pressed(Key::Enter) || input.key_pressed(Key::Space))
    }
}

fn host_row(
    ui: &mut egui::Ui,
    alias: &str,
    selected: bool,
    dot_color: Color32,
    tooltip: &str,
    palette: &Palette,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), dim::TREE_ROW_HEIGHT),
        Sense::click(),
    );
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, alias));
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let fill = if selected {
        palette.selected_color()
    } else if pressed {
        palette.pressed_color()
    } else if hovered {
        palette.hover_color()
    } else {
        Color32::TRANSPARENT
    };
    let radius = CornerRadius::same(dim::TREE_ROW_RADIUS as u8);
    let painter = ui.painter_at(rect);
    if fill != Color32::TRANSPARENT {
        painter.rect_filled(rect, radius, fill);
    }
    if response.has_focus() {
        paint_focus_ring(ui.painter(), rect, radius, palette);
    }

    let dot_center = Pos2::new(
        rect.left() + dim::TREE_ROW_PADDING_H + dim::STATUS_DOT_SIZE * 0.5,
        rect.center().y,
    );
    paint_dot(&painter, dot_center, dot_color);
    let text_x = rect.left() + dim::TREE_ROW_PADDING_H + dim::STATUS_DOT_SIZE + space::TWO;
    let font = FontId::new(text::BODY, FontFamily::Proportional);
    let galley = painter.layout_no_wrap(alias.to_owned(), font, palette.text_color());
    painter.galley(
        Pos2::new(text_x, rect.center().y - galley.size().y * 0.5),
        galley,
        palette.text_color(),
    );

    let response = response
        .on_hover_text(tooltip)
        .on_hover_cursor(CursorIcon::PointingHand);
    if response.clicked() {
        response.request_focus();
        true
    } else {
        response.has_focus()
            && ui.input(|input| input.key_pressed(Key::Enter) || input.key_pressed(Key::Space))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compose_target_omits_blank_parts_and_trims() {
        assert_eq!(compose_target("", "example.com", ""), "example.com");
        assert_eq!(
            compose_target("deploy", "example.com", ""),
            "deploy@example.com"
        );
        assert_eq!(
            compose_target("", "example.com", "2222"),
            "example.com:2222"
        );
        assert_eq!(
            compose_target(" deploy ", " example.com ", " 2222 "),
            "deploy@example.com:2222"
        );
    }

    #[test]
    fn decompose_target_splits_user_host_and_port() {
        let full = decompose_target("deploy@example.com:2222");
        assert_eq!(full.user, "deploy");
        assert_eq!(full.host, "example.com");
        assert_eq!(full.port, "2222");

        let alias = decompose_target("myhost");
        assert_eq!(alias.user, "");
        assert_eq!(alias.host, "myhost");
        assert_eq!(alias.port, "");

        let host = decompose_target("example.com:22");
        assert_eq!(host.user, "");
        assert_eq!(host.host, "example.com");
        assert_eq!(host.port, "22");
    }

    #[test]
    fn decompose_target_handles_bracketed_ipv6() {
        let bare = decompose_target("[::1]");
        assert_eq!(bare.host, "[::1]");
        assert_eq!(bare.port, "");

        let ported = decompose_target("[::1]:2222");
        assert_eq!(ported.host, "[::1]");
        assert_eq!(ported.port, "2222");

        let with_user = decompose_target("deploy@[::1]:22");
        assert_eq!(with_user.user, "deploy");
        assert_eq!(with_user.host, "[::1]");
        assert_eq!(with_user.port, "22");
    }

    #[test]
    fn compose_and_decompose_round_trip() {
        for target in [
            "example.com",
            "deploy@example.com",
            "example.com:2222",
            "deploy@example.com:2222",
            "[::1]",
            "[::1]:2222",
            "deploy@[::1]:22",
            "myhost",
        ] {
            let parts = decompose_target(target);
            assert_eq!(
                compose_target(&parts.user, &parts.host, &parts.port),
                target,
                "round trip failed for {target}"
            );
        }
    }
}
