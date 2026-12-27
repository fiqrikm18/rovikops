//! Pure vt100 parser state and cell color mapping.

use std::num::NonZeroU16;

use eframe::egui::Color32;
use vt100::{Cell, Screen};

use crate::theme::Palette;

pub(crate) const DEFAULT_COLS: u16 = 80;
pub(crate) const DEFAULT_ROWS: u16 = 24;

pub(super) fn grid_size(value: u16) -> NonZeroU16 {
    NonZeroU16::new(value).unwrap_or(NonZeroU16::MIN)
}

pub(crate) struct TerminalState {
    parser: vt100::Parser,
    cols: u16,
    rows: u16,
}

impl TerminalState {
    pub(crate) fn new(rows: u16, cols: u16, scrollback: usize) -> Self {
        let rows = rows.max(1);
        let cols = cols.max(1);
        Self {
            parser: vt100::Parser::new(grid_size(rows), grid_size(cols), scrollback),
            cols,
            rows,
        }
    }

    pub(crate) fn process(&mut self, bytes: &[u8]) {
        self.parser.process(bytes);
        self.clamp_scrollback();
    }

    /// Resize the visible grid. Returns true when the grid changed.
    pub(crate) fn resize(&mut self, rows: u16, cols: u16) -> bool {
        let rows = rows.max(1);
        let cols = cols.max(1);
        if rows == self.rows && cols == self.cols {
            return false;
        }
        self.parser.set_size(grid_size(rows), grid_size(cols));
        self.rows = rows;
        self.cols = cols;
        self.clamp_scrollback();
        true
    }

    pub(crate) fn cols(&self) -> u16 {
        self.cols
    }

    pub(crate) fn rows(&self) -> u16 {
        self.rows
    }

    pub(crate) fn screen(&self) -> &Screen {
        self.parser.screen()
    }

    pub(crate) fn alternate_screen(&self) -> bool {
        self.screen().alternate_screen()
    }

    pub(crate) fn application_cursor(&self) -> bool {
        self.screen().application_cursor()
    }

    pub(crate) fn bracketed_paste(&self) -> bool {
        self.screen().bracketed_paste()
    }

    pub(crate) fn scroll_offset(&self) -> usize {
        self.screen().scrollback()
    }

    pub(crate) fn max_scrollback(&self) -> usize {
        self.screen().scrollback_len()
    }

    /// Move the viewport into history by `lines`, clamped to available history.
    ///
    /// Does nothing on the alternate screen, which has no scrollback.
    pub(crate) fn scroll_up(&mut self, lines: usize) {
        if self.alternate_screen() {
            return;
        }
        let target = self
            .scroll_offset()
            .saturating_add(lines)
            .min(self.max_scrollback());
        self.parser.screen_mut().set_scrollback(target);
    }

    /// Move the viewport toward the live bottom by `lines`.
    pub(crate) fn scroll_down(&mut self, lines: usize) {
        if self.alternate_screen() {
            return;
        }
        let target = self.scroll_offset().saturating_sub(lines);
        self.parser.screen_mut().set_scrollback(target);
    }

    pub(crate) fn scroll_to_bottom(&mut self) {
        if self.scroll_offset() != 0 {
            self.parser.screen_mut().set_scrollback(0);
        }
    }

    pub(crate) fn copy_text(&self) -> String {
        self.screen().contents()
    }

    fn clamp_scrollback(&mut self) {
        let offset = self.screen().scrollback();
        let max = self.screen().scrollback_len();
        if offset > max {
            self.parser.screen_mut().set_scrollback(max);
        }
    }
}

/// Horizontal position of a cell in the painted grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CellStyle {
    pub(crate) fg: Color32,
    pub(crate) bg: Color32,
    pub(crate) bold: bool,
    pub(crate) underline: bool,
}

/// Map a parsed terminal cell onto concrete colors and attributes.
pub(crate) fn cell_style(cell: &Cell, palette: &Palette) -> CellStyle {
    let mut fg = palette.terminal_fg(cell.fgcolor());
    let mut bg = palette.terminal_bg(cell.bgcolor());
    if cell.inverse() {
        std::mem::swap(&mut fg, &mut bg);
    }
    if cell.dim() {
        fg = fg.gamma_multiply(0.65);
    }
    CellStyle {
        fg,
        bg,
        bold: cell.bold(),
        underline: cell.underline(),
    }
}
