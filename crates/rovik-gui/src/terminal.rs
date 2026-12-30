//! UI-side state for a live SSH terminal pane.
//!
//! The session owns the `rio-vt` parser and grid on the UI thread: bridge
//! events arrive as messages, [`TerminalSession::feed`] applies them, and the
//! UI renders from the grid. Input, resize, and close travel the other way
//! through the bridge command channel.

use iced::Color;
use iced::futures::channel::mpsc::UnboundedSender;

use rio_vt::ansi::CursorShape;
use rio_vt::crosswords::{Crosswords, CrosswordsSize};
use rio_vt::event::{EventListener, WindowId as RioWindowId};
use rio_vt::performer::handler::Processor;
use rovik_store::Connection;

use crate::bridge::TerminalCommand;

/// Scrollback lines kept per terminal. The viewport renders the visible
/// screen; the history exists for programs that query it and for future
/// scroll-back UI.
const SCROLLBACK_LIMIT: usize = 2_000;

/// The PTY type requested for every terminal.
pub const TERM: &str = "xterm-256color";

/// Where a terminal session is in its lifecycle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TermStatus {
    /// The connection is being established.
    Connecting,
    /// The shell channel is live.
    Connected,
    /// The shell exited or the pane was closed.
    Closed,
    /// The connection or channel failed; the message explains.
    Failed(String),
}

impl TermStatus {
    /// Whether the session can still produce output or accept input.
    pub fn is_live(&self) -> bool {
        matches!(self, Self::Connecting | Self::Connected)
    }
}

/// Ignores terminal queries the core would send to a renderer: the GUI has no
/// clipboard or size feedback wired into `rio-vt`, and unanswered queries are
/// dropped by the core.
pub struct NullListener;

impl EventListener for NullListener {}

/// One styled run of terminal text: adjacent cells that share foreground,
/// background, and attributes. The view turns runs into text spans; keeping
/// the cache in plain data lets the UI build spans at any lifetime it needs.
#[derive(Clone, Debug, PartialEq)]
pub struct CellRun {
    /// The run's text.
    pub text: String,
    /// Foreground colour.
    pub fg: Color,
    /// Background colour.
    pub bg: Color,
    /// Bold attribute.
    pub bold: bool,
    /// Italic attribute.
    pub italic: bool,
    /// Underline attribute.
    pub underline: bool,
    /// Whether the cell inverts its colours (the cursor, or an explicit
    /// inverse attribute).
    pub inverse: bool,
}

/// Rendered terminal rows: styled runs per display line, plus the version
/// they were built for. The UI thread rebuilds them whenever the grid changes
/// and reuses them between frames.
pub struct RenderedRows {
    /// The [`TerminalSession::render_version`] these rows were built for.
    pub version: u64,
    /// One run list per display line.
    pub rows: Vec<Vec<CellRun>>,
}

/// One terminal pane's state: parser, grid, status, and bridge handle.
pub struct TerminalSession {
    /// Key of the bridge subscription that feeds this session.
    pub bridge_key: u64,
    /// The SSH target shown in the pane title and placeholders.
    pub target: String,
    /// The saved connection this session was started from, when any. Powers
    /// the Retry action after a failure or exit.
    pub saved: Option<Connection>,
    /// Lifecycle status.
    pub status: TermStatus,
    /// Command channel to the bridge stream; `None` while connecting and
    /// after the stream ends.
    pub command_tx: Option<UnboundedSender<TerminalCommand>>,
    /// `rio-vt` byte parser.
    pub processor: Processor,
    /// The terminal grid, fed by [`TerminalSession::feed`].
    pub grid: Crosswords<NullListener>,
    /// Current grid width in columns.
    pub cols: u16,
    /// Current grid height in rows.
    pub rows: u16,
    /// Bumped whenever the grid, size, or status changes; the UI rebuilds
    /// [`RenderedRows`] when the cache version falls behind.
    pub render_version: u64,
    /// Cached rendered rows, rebuilt on demand by the UI.
    pub rendered: Option<RenderedRows>,
}

impl TerminalSession {
    /// A connecting session for `target`, sized `cols` x `rows`.
    pub fn new(
        bridge_key: u64,
        target: impl Into<String>,
        cols: u16,
        rows: u16,
        saved: Option<Connection>,
    ) -> Self {
        Self {
            bridge_key,
            target: target.into(),
            saved,
            status: TermStatus::Connecting,
            command_tx: None,
            processor: Processor::default(),
            grid: Crosswords::new(
                CrosswordsSize::new(usize::from(cols), usize::from(rows)),
                CursorShape::Block,
                NullListener,
                RioWindowId::from(0_u64),
                0,
                SCROLLBACK_LIMIT,
            ),
            cols,
            rows,
            render_version: 0,
            rendered: None,
        }
    }

    /// Apply output bytes from the bridge to the grid.
    pub fn feed(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        self.processor.advance(&mut self.grid, bytes);
        self.render_version += 1;
    }

    /// Resize the grid and ask the bridge to resize the PTY.
    pub fn set_size(&mut self, cols: u16, rows: u16) {
        if cols == 0 || rows == 0 || (cols == self.cols && rows == self.rows) {
            return;
        }
        self.cols = cols;
        self.rows = rows;
        self.grid
            .resize(CrosswordsSize::new(usize::from(cols), usize::from(rows)));
        self.render_version += 1;
        if let Some(command_tx) = &self.command_tx {
            let _ = command_tx.unbounded_send(TerminalCommand::Resize(cols, rows));
        }
    }

    /// Move to a new status and invalidate the render cache.
    pub fn set_status(&mut self, status: TermStatus) {
        self.status = status;
        self.render_version += 1;
    }

    /// Send input bytes to the remote shell, when the channel is live.
    pub fn write(&self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        if let Some(command_tx) = &self.command_tx {
            let _ = command_tx.unbounded_send(TerminalCommand::Input(bytes.to_vec()));
        }
    }

    /// Ask the bridge to close the shell channel.
    pub fn close(&self) {
        if let Some(command_tx) = &self.command_tx {
            let _ = command_tx.unbounded_send(TerminalCommand::Close);
        }
    }
}
