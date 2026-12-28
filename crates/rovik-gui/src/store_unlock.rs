//! Master-password unlock and setup dialog for the encrypted inventory.
//!
//! When the OS keychain cannot protect the inventory (headless Linux, a lost
//! keychain entry, or a first run with no keychain), the store hands the app a
//! [`StoreLock`] describing what the user must do. This module renders the
//! matching modal and reports the user's intent back as a [`StoreUnlockAction`];
//! the app owns the `rovik_store` calls. Password fields are masked and the
//! secret only leaves this module inside the returned action.

use eframe::egui::{self, Align, Color32, Id, Key, Layout, RichText};
use rovik_store::{Inventory, Store};

use crate::design::{dim, space, text};
use crate::ids;
use crate::theme::{Palette, font_semibold};
use crate::widgets::{ButtonKind, button, modal_frame, text_input_password};

/// Why the inventory is locked and what the user can do about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StoreLockMode {
    /// An existing password-protected file; enter the master password.
    NeedsPassword,
    /// No keychain and no protected file; set a master password.
    NeedsSetup,
    /// A keychain-protected file whose keychain is unreachable; retry later.
    KeychainUnavailable,
    /// A read, parse, or crypto error that prompting cannot fix.
    Error,
}

/// The locked-inventory state the app holds while the store is unusable.
pub(crate) struct StoreLock {
    /// What the user is being asked to do.
    pub(crate) mode: StoreLockMode,
    /// The store handle for unlock/create/retry calls, when one exists.
    pub(crate) store: Option<Store>,
    /// Inventory to protect when migrating a legacy plaintext file.
    pub(crate) pending: Option<Inventory>,
    /// Human-readable detail for [`StoreLockMode::KeychainUnavailable`] and
    /// [`StoreLockMode::Error`].
    pub(crate) message: String,
    /// Master password being entered.
    pub(crate) password: String,
    /// Confirmation password for [`StoreLockMode::NeedsSetup`].
    pub(crate) confirm: String,
    /// Inline store error from a failed unlock/create attempt.
    pub(crate) error: Option<String>,
    /// Whether the first field has already requested focus this session.
    pub(crate) focus_requested: bool,
}

impl StoreLock {
    /// A fatal lock with no store handle to retry.
    pub(crate) fn fatal(message: String) -> Self {
        Self {
            mode: StoreLockMode::Error,
            store: None,
            pending: None,
            message,
            password: String::new(),
            confirm: String::new(),
            error: None,
            focus_requested: false,
        }
    }

    /// Record a failed attempt: show the error and clear the typed secrets.
    pub(crate) fn fail(&mut self, error: String) {
        self.error = Some(error);
        self.password.clear();
        self.confirm.clear();
        self.focus_requested = false;
    }
}

/// The user's intent from the unlock dialog.
pub(crate) enum StoreUnlockAction {
    /// Unlock an existing password file with this master password.
    Unlock(String),
    /// Protect the inventory with this new master password.
    Setup(String),
    /// Re-open the keychain-protected file.
    Retry,
    /// Close the dialog and stay locked; quick connect remains usable.
    Dismiss,
}

/// Render the modal for the current lock mode and report the user's action.
pub(crate) fn show_store_unlock_dialog(
    ctx: &egui::Context,
    palette: &Palette,
    lock: &mut StoreLock,
) -> Option<StoreUnlockAction> {
    let mut action = None;
    let modal = egui::Modal::new(Id::new(ids::STORE_UNLOCK_DIALOG))
        .frame(modal_frame(palette))
        .show(ctx, |ui| {
            ui.set_min_width(dim::DIALOG_MIN_WIDTH);
            ui.set_max_width(dim::DIALOG_MAX_WIDTH);
            action = render_content(ui, palette, lock);
        });
    if modal.should_close() {
        return Some(StoreUnlockAction::Dismiss);
    }
    action
}

fn render_content(
    ui: &mut egui::Ui,
    palette: &Palette,
    lock: &mut StoreLock,
) -> Option<StoreUnlockAction> {
    let mode = lock.mode;
    match mode {
        StoreLockMode::NeedsPassword => render_unlock(ui, palette, lock),
        StoreLockMode::NeedsSetup => render_setup(ui, palette, lock),
        StoreLockMode::KeychainUnavailable => render_keychain_unavailable(ui, palette, lock),
        StoreLockMode::Error => render_fatal(ui, palette, lock),
    }
}

fn render_unlock(
    ui: &mut egui::Ui,
    palette: &Palette,
    lock: &mut StoreLock,
) -> Option<StoreUnlockAction> {
    dialog_title(ui, "Unlock inventory", palette.text_color());
    ui.add_space(space::TWO);
    dialog_body(
        ui,
        palette,
        "Enter the master password protecting this device's projects and saved connections.",
    );
    ui.add_space(space::THREE);
    let response = text_input_password(
        ui,
        &mut lock.password,
        "Master password",
        f32::INFINITY,
        palette,
    );
    focus_first_field(lock, &response);
    render_inline_error(ui, palette, lock);
    let enter_submit = enter_submitted(ui, &response);
    let can_submit = !lock.password.is_empty();
    ui.add_space(space::FOUR);
    let mut action = None;
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let unlock_clicked =
            button(ui, "Unlock", ButtonKind::Primary, palette, can_submit).clicked();
        let cancel_clicked = button(ui, "Cancel", ButtonKind::Secondary, palette, true).clicked();
        if (unlock_clicked || enter_submit) && can_submit {
            action = Some(StoreUnlockAction::Unlock(lock.password.clone()));
        }
        if cancel_clicked {
            action = Some(StoreUnlockAction::Dismiss);
        }
    });
    action
}

fn render_setup(
    ui: &mut egui::Ui,
    palette: &Palette,
    lock: &mut StoreLock,
) -> Option<StoreUnlockAction> {
    dialog_title(ui, "Set master password", palette.text_color());
    ui.add_space(space::TWO);
    dialog_body(
        ui,
        palette,
        "The OS keychain is unavailable, so Rovik protects your inventory with a master \
         password instead. It cannot be recovered if forgotten.",
    );
    ui.add_space(space::THREE);
    let first = text_input_password(
        ui,
        &mut lock.password,
        "Master password (8+ characters)",
        f32::INFINITY,
        palette,
    );
    focus_first_field(lock, &first);
    ui.add_space(space::ONE);
    let second = text_input_password(
        ui,
        &mut lock.confirm,
        "Confirm master password",
        f32::INFINITY,
        palette,
    );
    if !lock.confirm.is_empty() && lock.password != lock.confirm {
        ui.add_space(space::ONE);
        ui.label(
            RichText::new("Passwords do not match.")
                .size(text::META)
                .color(palette.alert_color()),
        );
    }
    render_inline_error(ui, palette, lock);
    let enter_submit = enter_submitted(ui, &first) || enter_submitted(ui, &second);
    let can_submit = lock.password.chars().count() >= 8 && lock.password == lock.confirm;
    ui.add_space(space::FOUR);
    let mut action = None;
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let create_clicked =
            button(ui, "Create", ButtonKind::Primary, palette, can_submit).clicked();
        let cancel_clicked = button(ui, "Cancel", ButtonKind::Secondary, palette, true).clicked();
        if (create_clicked || enter_submit) && can_submit {
            action = Some(StoreUnlockAction::Setup(lock.password.clone()));
        }
        if cancel_clicked {
            action = Some(StoreUnlockAction::Dismiss);
        }
    });
    action
}

fn render_keychain_unavailable(
    ui: &mut egui::Ui,
    palette: &Palette,
    lock: &StoreLock,
) -> Option<StoreUnlockAction> {
    dialog_title(ui, "Keychain unavailable", palette.warn_color());
    ui.add_space(space::TWO);
    dialog_body(
        ui,
        palette,
        "Rovik could not reach the OS keychain that protects this inventory.",
    );
    if !lock.message.is_empty() {
        ui.add_space(space::ONE);
        dialog_body(ui, palette, &lock.message);
    }
    ui.add_space(space::ONE);
    dialog_body(
        ui,
        palette,
        "Your inventory is still encrypted and unchanged. Restore keychain access, then retry.",
    );
    ui.add_space(space::FOUR);
    let mut action = None;
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if button(ui, "Retry", ButtonKind::Primary, palette, true).clicked() {
            action = Some(StoreUnlockAction::Retry);
        }
        if button(ui, "Close", ButtonKind::Secondary, palette, true).clicked() {
            action = Some(StoreUnlockAction::Dismiss);
        }
    });
    action
}

fn render_fatal(
    ui: &mut egui::Ui,
    palette: &Palette,
    lock: &StoreLock,
) -> Option<StoreUnlockAction> {
    dialog_title(ui, "Inventory error", palette.alert_color());
    ui.add_space(space::TWO);
    dialog_body(ui, palette, &lock.message);
    ui.add_space(space::ONE);
    dialog_body(
        ui,
        palette,
        "Rovik will not fall back to an empty or unencrypted inventory.",
    );
    ui.add_space(space::FOUR);
    let mut action = None;
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if button(ui, "Close", ButtonKind::Secondary, palette, true).clicked() {
            action = Some(StoreUnlockAction::Dismiss);
        }
    });
    action
}

fn render_inline_error(ui: &mut egui::Ui, palette: &Palette, lock: &StoreLock) {
    if let Some(error) = &lock.error {
        ui.add_space(space::ONE);
        ui.label(
            RichText::new(error)
                .size(text::META)
                .color(palette.alert_color()),
        );
    }
}

fn focus_first_field(lock: &mut StoreLock, response: &egui::Response) {
    if !lock.focus_requested {
        response.request_focus();
        lock.focus_requested = true;
    }
}

fn enter_submitted(ui: &egui::Ui, response: &egui::Response) -> bool {
    ui.input(|input| input.key_pressed(Key::Enter))
        && (response.has_focus() || response.lost_focus())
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
