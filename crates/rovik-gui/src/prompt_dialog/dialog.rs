//! Modal prompt dialog rendering and submission state.

use eframe::egui::{self, Align, Color32, FontFamily, FontId, Id, Key, Layout, Modal, RichText};

use crate::design::{dim, space, text};
use crate::ids;
use crate::theme::{Palette, font_medium, font_semibold};
use crate::widgets::{self, ButtonKind, button, text_input, text_input_password};

use super::bridge::{PendingPrompt, PromptKind, PromptReply, cancellation_reply};

/// Result of showing the active prompt dialog for one frame.
pub(crate) enum PromptOutcome {
    Pending,
    Reply(PromptReply),
}

/// UI state owned while a prompt dialog is on screen.
pub(crate) struct PromptDialogState {
    pub(crate) pending: PendingPrompt,
    pub(crate) secret: String,
    pub(crate) answers: Vec<String>,
    pub(crate) focus_requested: bool,
}

impl PromptDialogState {
    pub(crate) fn new(pending: PendingPrompt) -> Self {
        let answer_count = match &pending.kind {
            PromptKind::KeyboardInteractive { challenge, .. } => challenge.prompts.len(),
            _ => 0,
        };
        Self {
            pending,
            secret: String::new(),
            answers: vec![String::new(); answer_count],
            focus_requested: false,
        }
    }

    /// Render the modal dialog and report a reply once the user commits or cancels.
    ///
    /// The caller is responsible for forwarding a returned [`PromptReply`] to
    /// `pending.reply(...)` or `pending.cancel()`. Backdrop clicks and Escape
    /// produce a cancellation reply for the prompt kind.
    pub(crate) fn show(&mut self, ctx: &egui::Context, palette: &Palette) -> PromptOutcome {
        let PromptDialogState {
            pending,
            secret,
            answers,
            focus_requested,
        } = self;
        if let PromptKind::KeyboardInteractive { challenge, .. } = &pending.kind {
            if answers.len() != challenge.prompts.len() {
                answers.resize(challenge.prompts.len(), String::new());
            }
        }

        let mut submitted: Option<PromptReply> = None;
        let mut cancelled = false;
        let modal = Modal::new(Id::new(ids::PROMPT_DIALOG))
            .frame(widgets::modal_frame(palette))
            .show(ctx, |ui| {
                ui.set_min_width(dim::DIALOG_MIN_WIDTH);
                ui.set_max_width(dim::DIALOG_MAX_WIDTH);
                match &pending.kind {
                    PromptKind::Password { user, host } => {
                        dialog_title(ui, "Password required", palette.text_color());
                        ui.add_space(space::TWO);
                        dialog_body(
                            ui,
                            palette,
                            &format!("Enter the password for {user}@{host}."),
                        );
                        ui.add_space(space::THREE);
                        let response =
                            text_input_password(ui, secret, "Password", f32::INFINITY, palette);
                        if !*focus_requested {
                            response.request_focus();
                            *focus_requested = true;
                        }
                        let enter = ui.input(|input| input.key_pressed(Key::Enter));
                        let enter_submit =
                            enter && (response.has_focus() || response.lost_focus());
                        ui.add_space(space::FOUR);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let connect_clicked =
                                button(ui, "Connect", ButtonKind::Primary, palette, true).clicked();
                            let cancel_clicked =
                                button(ui, "Cancel", ButtonKind::Secondary, palette, true)
                                    .clicked();
                            if connect_clicked || enter_submit {
                                submitted = Some(PromptReply::Password(secret.clone()));
                            }
                            if cancel_clicked {
                                cancelled = true;
                            }
                        });
                    }
                    PromptKind::Passphrase { path } => {
                        dialog_title(ui, "Passphrase required", palette.text_color());
                        ui.add_space(space::TWO);
                        dialog_body(
                            ui,
                            palette,
                            &format!("Enter the passphrase for {}.", path.display()),
                        );
                        ui.add_space(space::THREE);
                        let response =
                            text_input_password(ui, secret, "Passphrase", f32::INFINITY, palette);
                        if !*focus_requested {
                            response.request_focus();
                            *focus_requested = true;
                        }
                        let enter = ui.input(|input| input.key_pressed(Key::Enter));
                        let enter_submit =
                            enter && (response.has_focus() || response.lost_focus());
                        ui.add_space(space::FOUR);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let unlock_clicked =
                                button(ui, "Unlock", ButtonKind::Primary, palette, true).clicked();
                            let cancel_clicked =
                                button(ui, "Cancel", ButtonKind::Secondary, palette, true)
                                    .clicked();
                            if unlock_clicked || enter_submit {
                                submitted = Some(PromptReply::Password(secret.clone()));
                            }
                            if cancel_clicked {
                                cancelled = true;
                            }
                        });
                    }
                    PromptKind::HostKey(key) => {
                        dialog_title(ui, "Unknown host key", palette.warn_color());
                        ui.add_space(space::TWO);
                        ui.label(
                            RichText::new(format!("Host: {}:{}", key.host, key.port))
                                .size(text::BODY)
                                .color(palette.text_color()),
                        );
                        ui.label(
                            RichText::new(format!("Algorithm: {}", key.algorithm))
                                .size(text::BODY)
                                .color(palette.text_color()),
                        );
                        ui.label(
                            RichText::new(format!("Fingerprint: {}", key.fingerprint))
                                .font(FontId::new(text::BODY, FontFamily::Monospace))
                                .color(palette.text_color()),
                        );
                        ui.add_space(space::THREE);
                        ui.label(
                            RichText::new(
                                "This host is not recorded in known_hosts. Verify the fingerprint before trusting it.",
                            )
                            .size(text::BODY)
                            .color(palette.alert_color()),
                        );
                        ui.add_space(space::FOUR);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let trust_clicked = button(
                                ui,
                                "Trust and connect",
                                ButtonKind::Danger,
                                palette,
                                true,
                            )
                            .clicked();
                            let reject_clicked =
                                button(ui, "Reject", ButtonKind::Secondary, palette, true)
                                    .clicked();
                            if trust_clicked {
                                submitted = Some(PromptReply::HostKeyDecision(true));
                            }
                            if reject_clicked {
                                submitted = Some(PromptReply::HostKeyDecision(false));
                            }
                        });
                    }
                    PromptKind::KeyboardInteractive { challenge, jump } => {
                        let title = if *jump {
                            "Keyboard-interactive authentication (jump host)"
                        } else {
                            "Keyboard-interactive authentication"
                        };
                        dialog_title(ui, title, palette.text_color());
                        if !challenge.name.is_empty() {
                            ui.add_space(space::TWO);
                            ui.label(
                                RichText::new(&challenge.name)
                                    .font(font_medium(text::BODY))
                                    .color(palette.text_color()),
                            );
                        }
                        if !challenge.instructions.is_empty() {
                            ui.add_space(space::ONE);
                            dialog_body(ui, palette, &challenge.instructions);
                        }
                        ui.add_space(space::THREE);
                        let prompt_count = challenge.prompts.len();
                        let mut enter_submit = false;
                        for (index, prompt) in challenge.prompts.iter().enumerate() {
                            let label = if prompt.prompt.is_empty() {
                                format!("Response {}", index + 1)
                            } else {
                                prompt.prompt.clone()
                            };
                            if index > 0 {
                                ui.add_space(space::TWO);
                            }
                            ui.label(
                                RichText::new(label)
                                    .size(text::BODY)
                                    .color(palette.text_secondary_color()),
                            );
                            ui.add_space(space::ONE);
                            let response = if prompt.echo {
                                text_input(
                                    ui,
                                    &mut answers[index],
                                    "Response",
                                    f32::INFINITY,
                                    palette,
                                )
                            } else {
                                text_input_password(
                                    ui,
                                    &mut answers[index],
                                    "Response",
                                    f32::INFINITY,
                                    palette,
                                )
                            };
                            if index == 0 && !*focus_requested {
                                response.request_focus();
                                *focus_requested = true;
                            }
                            if index + 1 == prompt_count {
                                let enter = ui.input(|input| input.key_pressed(Key::Enter));
                                enter_submit =
                                    enter && (response.has_focus() || response.lost_focus());
                            }
                        }
                        if prompt_count == 0 {
                            enter_submit = ui.input(|input| input.key_pressed(Key::Enter));
                        }
                        ui.add_space(space::FOUR);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let continue_clicked =
                                button(ui, "Continue", ButtonKind::Primary, palette, true)
                                    .clicked();
                            let cancel_clicked =
                                button(ui, "Cancel", ButtonKind::Secondary, palette, true)
                                    .clicked();
                            if continue_clicked || enter_submit {
                                submitted = Some(PromptReply::Answers(answers.clone()));
                            }
                            if cancel_clicked {
                                cancelled = true;
                            }
                        });
                    }
                }
            });

        if let Some(reply) = submitted {
            return PromptOutcome::Reply(reply);
        }
        if cancelled || modal.should_close() {
            return PromptOutcome::Reply(cancellation_reply(&pending.kind));
        }
        PromptOutcome::Pending
    }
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
