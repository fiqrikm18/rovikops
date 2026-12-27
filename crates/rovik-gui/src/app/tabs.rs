//! Tab model and pure active-tab selection rules.

use eframe::egui::Color32;
use rovik_ssh::{ShellChannel, SshSession};

use crate::terminal::TerminalState;
use crate::theme::Palette;

pub(super) enum TabStatus {
    Connecting,
    Connected,
    Closed,
    Failed(String),
}

impl TabStatus {
    pub(super) fn label(&self) -> &'static str {
        match self {
            Self::Connecting => "Connecting",
            Self::Connected => "Connected",
            Self::Closed => "Closed",
            Self::Failed(_) => "Failed",
        }
    }

    pub(super) fn tooltip(&self) -> String {
        match self {
            Self::Connecting => "Connecting".to_owned(),
            Self::Connected => "Connected".to_owned(),
            Self::Closed => "Closed".to_owned(),
            Self::Failed(error) => format!("Failed: {error}"),
        }
    }

    pub(super) fn color(&self, palette: &Palette) -> Color32 {
        match self {
            Self::Connected => palette.ssh_accent_color(),
            Self::Connecting => palette.warn_color(),
            Self::Closed => palette.text_muted_color(),
            Self::Failed(_) => palette.alert_color(),
        }
    }

    pub(super) fn is_connected(&self) -> bool {
        matches!(self, Self::Connected)
    }
}

pub(super) struct Tab {
    pub(super) id: u64,
    pub(super) target: String,
    pub(super) status: TabStatus,
    pub(super) terminal: TerminalState,
    pub(super) channel: Option<ShellChannel>,
    pub(super) session: Option<SshSession>,
}

pub(super) enum UiMessage {
    Connected {
        tab_id: u64,
        session: Box<SshSession>,
        channel: ShellChannel,
    },
    ConnectFailed {
        tab_id: u64,
        error: String,
    },
}

/// Active tab index after closing `closed`, where `len` is the number of tabs
/// before removal. Returns `None` when no tabs remain.
pub(super) fn next_active_after_close(
    active: Option<usize>,
    closed: usize,
    len: usize,
) -> Option<usize> {
    if len <= 1 {
        return None;
    }
    let current = active?;
    if current < closed {
        Some(current)
    } else if current > closed {
        Some(current - 1)
    } else {
        Some(closed.min(len - 2))
    }
}

/// State for a split workspace: which tab each pane shows and the divider
/// fraction.
///
/// When `horizontal` is `false` the split is vertical: a vertical divider
/// places `left_tab` on the left and `right_tab` on the right. When
/// `horizontal` is `true` the split is horizontal: a horizontal divider places
/// `left_tab` on top and `right_tab` on the bottom. `fraction` is the share of
/// the split axis given to the first pane.
pub(crate) struct SplitState {
    pub(crate) horizontal: bool,
    pub(crate) fraction: f32,
    pub(crate) left_tab: Option<usize>,
    pub(crate) right_tab: Option<usize>,
}
