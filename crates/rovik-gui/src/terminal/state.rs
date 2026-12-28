//! rio-vt terminal state: the parser, the reflow-aware grid, and the cell
//! color mapping.
//!
//! [`TerminalState`] wraps a [`Crosswords`] terminal plus the streaming
//! [`Processor`] that feeds it. Unlike the previous vt100 backend, resizing
//! the grid reflows wrapped logical lines on the primary screen, so terminal
//! text follows width changes in both directions. The alternate screen keeps
//! a fixed grid; full-screen programs repaint on their own.

use eframe::egui::Color32;
use rio_vt::ansi::CursorShape;
use rio_vt::crosswords::grid::row::Row;
use rio_vt::crosswords::grid::{Grid, Scroll};
use rio_vt::crosswords::pos::{Column, Line, Pos};
use rio_vt::crosswords::square::Square;
use rio_vt::crosswords::style::StyleFlags;
use rio_vt::crosswords::{Crosswords, CrosswordsSize, Mode};
use rio_vt::event::{VoidListener, WindowId};
use rio_vt::performer::handler::Processor;

use crate::theme::Palette;

pub(crate) const DEFAULT_COLS: u16 = 80;
pub(crate) const DEFAULT_ROWS: u16 = 24;

pub(crate) struct TerminalState {
    term: Crosswords<VoidListener>,
    /// Streaming parser state, so escape sequences split across output
    /// chunks still parse.
    processor: Processor,
    /// Reusable viewport row buffer; [`TerminalState::fill_viewport`] refills
    /// it so painting does not allocate every frame.
    viewport: Vec<Row<Square>>,
}

impl TerminalState {
    pub(crate) fn new(rows: u16, cols: u16, scrollback: usize) -> Self {
        let rows = rows.max(1);
        let cols = cols.max(1);
        Self {
            term: Crosswords::new(
                CrosswordsSize::new(usize::from(cols), usize::from(rows)),
                CursorShape::Block,
                VoidListener,
                WindowId::from(0),
                0,
                scrollback,
            ),
            processor: Processor::default(),
            viewport: Vec::new(),
        }
    }

    pub(crate) fn process(&mut self, bytes: &[u8]) {
        self.processor.advance(&mut self.term, bytes);
    }

    /// Resize the visible grid. Wrapped logical lines reflow to the new
    /// width on the primary screen. Returns true when the grid dimensions
    /// changed, which is when the remote PTY needs the new size.
    pub(crate) fn resize(&mut self, rows: u16, cols: u16) -> bool {
        let rows = rows.max(1);
        let cols = cols.max(1);
        if rows == self.rows() && cols == self.cols() {
            return false;
        }
        self.term
            .resize(CrosswordsSize::new(usize::from(cols), usize::from(rows)));
        true
    }

    pub(crate) fn cols(&self) -> u16 {
        saturating_u16(self.term.columns())
    }

    pub(crate) fn rows(&self) -> u16 {
        saturating_u16(self.term.screen_lines())
    }

    /// Refill the viewport buffer with the visible rows, honoring the
    /// scrollback offset. Call before reading [`Self::viewport`].
    pub(crate) fn fill_viewport(&mut self) {
        self.term.fill_visible_rows(&mut self.viewport);
    }

    /// The visible rows, valid after [`Self::fill_viewport`].
    pub(crate) fn viewport(&self) -> &[Row<Square>] {
        &self.viewport
    }

    /// The grid, for resolving cell styles via [`Grid::style_of`].
    pub(crate) fn grid(&self) -> &Grid<Square> {
        &self.term.grid
    }

    /// Viewport-relative cursor position as `(row, col)`.
    pub(crate) fn cursor_pos(&self) -> (i32, usize) {
        let pos = self.term.cursor().pos;
        (pos.row.0, pos.col.0)
    }

    /// Whether mode 25 (cursor visibility) is on.
    pub(crate) fn cursor_shown(&self) -> bool {
        self.term.mode().contains(Mode::SHOW_CURSOR)
    }

    pub(crate) fn alternate_screen(&self) -> bool {
        self.term.mode().contains(Mode::ALT_SCREEN)
    }

    pub(crate) fn application_cursor(&self) -> bool {
        self.term.mode().contains(Mode::APP_CURSOR)
    }

    pub(crate) fn bracketed_paste(&self) -> bool {
        self.term.mode().contains(Mode::BRACKETED_PASTE)
    }

    pub(crate) fn scroll_offset(&self) -> usize {
        self.term.display_offset()
    }

    /// Move the viewport into history by `lines`, clamped to available history.
    ///
    /// Does nothing on the alternate screen, which has no scrollback.
    pub(crate) fn scroll_up(&mut self, lines: usize) {
        if self.alternate_screen() {
            return;
        }
        // Half of `i32::MAX`: rio-vt adds the delta to the offset internally,
        // and a real scrollback size can never come close to overflowing.
        let delta = i32::try_from(lines).unwrap_or(i32::MAX / 2);
        self.term.scroll_display(Scroll::Delta(delta));
    }

    /// Move the viewport toward the live bottom by `lines`.
    pub(crate) fn scroll_down(&mut self, lines: usize) {
        if self.alternate_screen() {
            return;
        }
        let delta = i32::try_from(lines).unwrap_or(i32::MAX / 2);
        self.term.scroll_display(Scroll::Delta(-delta));
    }

    pub(crate) fn scroll_to_bottom(&mut self) {
        self.term.scroll_display(Scroll::Bottom);
    }

    /// Visible-screen text: soft-wrapped rows are joined and hard rows are
    /// separated by newlines, matching the previous vt100 `contents()`.
    pub(crate) fn copy_text(&self) -> String {
        let scroll = i32::try_from(self.term.display_offset()).unwrap_or(i32::MAX);
        let lines = saturating_i32(self.term.screen_lines()).max(1);
        let last_column = Column(self.term.columns().saturating_sub(1));
        self.term.bounds_to_string(
            Pos::new(Line(-scroll), Column(0)),
            Pos::new(Line(-scroll + lines - 1), last_column),
        )
    }
}

fn saturating_u16(value: usize) -> u16 {
    u16::try_from(value).unwrap_or(u16::MAX)
}

fn saturating_i32(value: usize) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

/// Horizontal position of a cell in the painted grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CellStyle {
    pub(crate) fg: Color32,
    pub(crate) bg: Color32,
    pub(crate) bold: bool,
    pub(crate) underline: bool,
}

/// Map a parsed cell onto concrete colors and attributes. `grid` resolves the
/// cell's interned style; `palette` maps ANSI colors onto the theme.
pub(crate) fn cell_style(square: &Square, grid: &Grid<Square>, palette: &Palette) -> CellStyle {
    let style = grid.style_of(square);
    let mut fg = palette.terminal_fg(style.fg);
    let mut bg = palette.terminal_bg(style.bg);
    if style.flags.contains(StyleFlags::INVERSE) {
        std::mem::swap(&mut fg, &mut bg);
    }
    if style.flags.contains(StyleFlags::DIM) {
        fg = fg.gamma_multiply(0.65);
    }
    CellStyle {
        fg,
        bg,
        bold: style.flags.contains(StyleFlags::BOLD),
        underline: style.flags.underline_kind().is_some(),
    }
}
