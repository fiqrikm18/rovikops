//! Hosts sidebar: quick connect, SSH config aliases, and reload action.
//!
//! The panel receives all state explicitly and returns an action instead of
//! reaching into the app, so it can be rendered and tested in isolation.

use eframe::egui::{self, Key, RichText, ScrollArea, TextEdit};

use crate::theme::Palette;

pub(crate) enum HostsAction {
    Connect(String),
    Reload,
}

pub(crate) struct HostsPanel<'a> {
    pub(crate) quick_connect: &'a mut String,
    pub(crate) aliases: &'a [String],
    pub(crate) config_error: Option<&'a str>,
    pub(crate) pending_targets: &'a [String],
    pub(crate) active_targets: &'a [String],
    pub(crate) palette: &'a Palette,
}

impl HostsPanel<'_> {
    pub(crate) fn show(self, ui: &mut egui::Ui) -> Option<HostsAction> {
        let mut action = None;
        ui.heading(RichText::new("Hosts").color(self.palette.text_color()));
        ui.add_space(4.0);

        ui.label(
            RichText::new("Quick connect")
                .small()
                .color(self.palette.text_color().gamma_multiply(0.75)),
        );
        let button_width = 68.0;
        let edit_width = (ui.available_width() - button_width - 8.0).max(64.0);
        let mut submit = false;
        ui.horizontal(|ui| {
            let response = ui.add(
                TextEdit::singleline(self.quick_connect)
                    .hint_text("user@host[:port]")
                    .desired_width(edit_width),
            );
            if response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)) {
                submit = true;
            }
            let target = self.quick_connect.trim().to_owned();
            if ui
                .add_enabled(!target.is_empty(), egui::Button::new("Connect"))
                .clicked()
            {
                submit = true;
            }
        });
        if submit {
            let target = self.quick_connect.trim().to_owned();
            if !target.is_empty() {
                self.quick_connect.clear();
                action = Some(HostsAction::Connect(target));
            }
        }

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.button("Reload").clicked() {
                action = Some(HostsAction::Reload);
            }
            ui.label(
                RichText::new("from SSH config")
                    .small()
                    .color(self.palette.text_color().gamma_multiply(0.65)),
            );
        });

        if let Some(error) = self.config_error {
            ui.add_space(4.0);
            ui.colored_label(
                self.palette.danger_color(),
                format!("SSH config error: {error}"),
            );
        }

        ui.separator();

        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.aliases.is_empty() {
                    ui.label(
                        RichText::new("No literal hosts found in SSH config. Use quick connect.")
                            .small()
                            .color(self.palette.text_color().gamma_multiply(0.65)),
                    );
                    return;
                }
                for alias in self.aliases {
                    let active = self.active_targets.iter().any(|target| target == alias);
                    let pending = self.pending_targets.iter().any(|target| target == alias);
                    let label = if active {
                        RichText::new(format!("● {alias}")).color(self.palette.accent_color())
                    } else if pending {
                        RichText::new(format!("◌ {alias}")).color(self.palette.warn_color())
                    } else {
                        RichText::new(format!("  {alias}")).color(self.palette.text_color())
                    };
                    let response = ui
                        .add(egui::Button::selectable(active, label))
                        .on_hover_text(if active {
                            "Connected tab — click to activate"
                        } else if pending {
                            "Connecting — click to view"
                        } else {
                            "Open a new terminal tab"
                        });
                    if response.clicked() {
                        action = Some(HostsAction::Connect(alias.clone()));
                    }
                }
            });

        action
    }
}
