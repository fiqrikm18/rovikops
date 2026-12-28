//! Project navigator: saved connections list and header actions.
//!
//! The panel receives all state explicitly and returns an action instead of
//! reaching into the app, so it can be rendered and tested in isolation.
//! All spacing and sizing follow the design tokens in [`crate::design`].

use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Frame, Id, Key, Layout,
    Pos2, Rect, RichText, ScrollArea, Sense, Vec2, WidgetInfo, WidgetType,
};
use rovik_store::{Connection, Inventory};

use crate::auth::mode_label;
use crate::design::{dim, margin_all, space, text};
use crate::icons::Icon;
use crate::ids;
use crate::theme::{Palette, font_semibold};
use crate::widgets::{
    ButtonKind, IconButton, button, modal_frame, paint_dot, paint_focus_ring, section_caption,
    text_input_password, tool_window_header,
};

/// Action requested by an interaction in the project navigator.
pub(crate) enum HostsAction {
    /// Connect using a saved connection record.
    ConnectSaved(u64),
    /// Hide the navigator panel.
    Hide,
    /// Open the inventory master-password unlock/setup dialog.
    #[allow(dead_code)]
    UnlockInventory,
}

/// State for the select-project dialog shown at startup.
pub(crate) struct SelectProjectDialogState {
    pub(crate) selected_project: Option<u64>,
    pub(crate) password: String,
    pub(crate) error: Option<String>,
    pub(crate) focus_requested: bool,
}

impl SelectProjectDialogState {
    pub(crate) fn create() -> Self {
        Self {
            selected_project: None,
            password: String::new(),
            error: None,
            focus_requested: false,
        }
    }
}

/// Outcome of the select-project dialog.
pub(crate) enum SelectProjectDialogOutcome {
    /// Open the selected project.
    Open(u64),
    /// Dismiss and stay on the empty workspace.
    Cancel,
}

/// Navigator UI state owned by the app across frames.
#[derive(Default)]
pub(crate) struct NavigatorState {
    pub(crate) select_project_dialog: Option<SelectProjectDialogState>,
    pub(crate) error: Option<String>,
}

pub(crate) struct HostsPanel<'a> {
    pub(crate) state: &'a mut NavigatorState,
    pub(crate) inventory: &'a mut Inventory,
    /// True while the encrypted inventory is locked; connection management is
    /// disabled and an unlock action is offered instead.
    pub(crate) locked: bool,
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
            locked,
            pending_targets,
            active_targets,
            selected_target,
            palette,
        } = self;
        let mut action = None;
        let mut hide_clicked = false;
        tool_window_header(ui, "Project", palette, |ui| {
            if IconButton::new(Icon::Hide, palette)
                .tooltip("Hide navigator (Ctrl+B)")
                .show(ui)
                .clicked()
            {
                hide_clicked = true;
            }
        });
        if hide_clicked {
            return Some(HostsAction::Hide);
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
                    });
            });

        action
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
        ui.add_space(space::ONE);
        if button(ui, "Unlock inventory", ButtonKind::Primary, palette, true).clicked() {
            *action = Some(HostsAction::UnlockInventory);
        }
        return;
    }

    // Header with add connection button (icon only)
    ui.horizontal(|ui| {
        section_caption(ui, "Connections", palette);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            IconButton::new(Icon::Plus, palette)
                .size(dim::COMPACT_BUTTON_HEIGHT)
                .icon_size(dim::ICON_SMALL)
                .tooltip("Add connection")
                .show(ui);
        });
    });
    ui.add_space(space::ONE);

    if let Some(project_id) = inventory.active_project_id() {
        let connections = inventory.connections_for(project_id);
        if connections.is_empty() {
            ui.add_space(space::ONE);
            muted_note(ui, palette, "No saved connections in this project.");
            ui.add_space(space::ONE);
            IconButton::new(Icon::Plus, palette)
                .size(dim::COMPACT_BUTTON_HEIGHT)
                .icon_size(dim::ICON_SMALL)
                .tooltip("Add connection")
                .show(ui);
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

/// Render the select-project dialog shown at startup.
pub(crate) fn render_select_project_dialog(
    ctx: &egui::Context,
    palette: &Palette,
    inventory: &Inventory,
    dialog: &mut SelectProjectDialogState,
) -> Option<SelectProjectDialogOutcome> {
    let mut outcome = None;
    let modal = egui::Modal::new(Id::new(ids::PROJECT_DIALOG))
        .frame(modal_frame(palette))
        .show(ctx, |ui| {
            ui.set_min_width(dim::DIALOG_MIN_WIDTH);
            ui.set_max_width(dim::DIALOG_MAX_WIDTH);
            outcome = select_project_dialog_body(ui, palette, inventory, dialog);
        });
    if modal.should_close() {
        return Some(SelectProjectDialogOutcome::Cancel);
    }
    outcome
}

fn select_project_dialog_body(
    ui: &mut egui::Ui,
    palette: &Palette,
    inventory: &Inventory,
    dialog: &mut SelectProjectDialogState,
) -> Option<SelectProjectDialogOutcome> {
    dialog_title(ui, "Select project", palette.text_color());
    ui.add_space(space::TWO);
    dialog_body(
        ui,
        palette,
        "Choose a project to open. Locked projects require a password.",
    );
    ui.add_space(space::THREE);
    for project in inventory.projects() {
        let locked = project.password_hash.is_some();
        let selected = dialog.selected_project == Some(project.id);
        ui.horizontal(|ui| {
            let radio = ui.radio(selected, project.name.as_str());
            if radio.clicked() {
                dialog.selected_project = Some(project.id);
            }
            if locked {
                ui.label(RichText::new("🔒").size(text::BODY));
            }
        });
        if selected && locked {
            ui.add_space(space::ONE);
            let password_response = text_input_password(
                ui,
                &mut dialog.password,
                "Project password",
                ui.available_width(),
                palette,
            );
            if !dialog.focus_requested {
                password_response.request_focus();
                dialog.focus_requested = true;
            }
            if let Some(error) = dialog.error.as_ref() {
                ui.label(
                    RichText::new(error)
                        .size(text::META)
                        .color(palette.alert_color()),
                );
            }
        }
    }
    ui.add_space(space::FOUR);
    let can_open = dialog.selected_project.is_some()
        && match dialog.selected_project {
            Some(id) => {
                let locked = inventory
                    .project(id)
                    .map(|p| p.password_hash.is_some())
                    .unwrap_or(false);
                if locked {
                    !dialog.password.is_empty()
                } else {
                    true
                }
            }
            None => false,
        };
    let mut action = None;
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let open_clicked = button(ui, "Open", ButtonKind::Primary, palette, can_open).clicked();
        let cancel_clicked = button(ui, "Cancel", ButtonKind::Secondary, palette, true).clicked();
        if open_clicked && can_open {
            action = Some(SelectProjectDialogOutcome::Open(
                dialog.selected_project.expect("checked above"),
            ));
        }
        if cancel_clicked {
            action = Some(SelectProjectDialogOutcome::Cancel);
        }
    });
    action
}

fn dialog_title(ui: &mut egui::Ui, title: &str, color: Color32) {
    ui.label(
        RichText::new(title)
            .font(font_semibold(text::SECTION_TITLE))
            .color(color),
    );
}

fn dialog_body(ui: &mut egui::Ui, palette: &Palette, message: &str) {
    ui.label(
        RichText::new(message)
            .size(text::BODY)
            .color(palette.text_secondary_color()),
    );
}
