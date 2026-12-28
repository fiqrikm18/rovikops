//! Terminal parser state, input encoding, and the painted terminal widget.
//!
//! The module is split by responsibility: `state` wraps the `rio-vt` terminal
//! core and cell color mapping, `input` translates keyboard and paste events
//! into bytes, and `view` paints the grid and owns terminal focus. Public
//! crate items are re-exported here so callers use `crate::terminal`.

mod input;
mod state;
#[cfg(test)]
mod tests;
mod view;

pub(crate) use state::{DEFAULT_COLS, DEFAULT_ROWS, TerminalState};
pub(crate) use view::{TerminalViewConfig, terminal_view};
