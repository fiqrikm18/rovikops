//! Modal prompt dialogs and the bridge between SSH worker callbacks and the UI.
//!
//! `PromptBridge` is handed to `rovik-ssh` prompt callbacks. Each callback
//! sends a [`PendingPrompt`] with a reply channel to the UI thread and blocks
//! until the modal dialog or a cancellation path answers it. The queue and
//! ownership helpers are pure state so they can be tested without a window.

mod bridge;
mod dialog;
#[cfg(test)]
mod tests;

pub(crate) use bridge::{PendingPrompt, PromptBridge, PromptQueue};
pub(crate) use dialog::{PromptDialogState, PromptOutcome};
