//! Terminal parser state, input encoding, and the painted terminal widget.
//!
//! [`TerminalState`] wraps a `vt100` parser and exposes resizing, scrollback,
//! and screen access without any egui dependency so it can be unit tested.
//! [`encode_key`] and [`encode_paste`] are pure byte translators.
//! [`terminal_view`] measures the monospace font, resizes the grid to fit, and
//! paints cell runs clipped to its allocated area.

use std::num::NonZeroU16;
use std::time::Duration;

use eframe::egui::{
    self, Color32, Event, EventFilter, FontId, Key, Modifiers, Pos2, Rect, Sense, Stroke, Vec2,
};
use vt100::{Cell, Screen};

use crate::theme::{CursorStyle, Palette};

pub(crate) const DEFAULT_COLS: u16 = 80;
pub(crate) const DEFAULT_ROWS: u16 = 24;

const BACKSPACE: u8 = 0x7f;
const ESC: u8 = 0x1b;

fn grid_size(value: u16) -> NonZeroU16 {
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

fn control_letter(key: Key) -> Option<u8> {
    let letter = match key {
        Key::A => b'a',
        Key::B => b'b',
        Key::C => b'c',
        Key::D => b'd',
        Key::E => b'e',
        Key::F => b'f',
        Key::G => b'g',
        Key::H => b'h',
        Key::I => b'i',
        Key::J => b'j',
        Key::K => b'k',
        Key::L => b'l',
        Key::M => b'm',
        Key::N => b'n',
        Key::O => b'o',
        Key::P => b'p',
        Key::Q => b'q',
        Key::R => b'r',
        Key::S => b's',
        Key::T => b't',
        Key::U => b'u',
        Key::V => b'v',
        Key::W => b'w',
        Key::X => b'x',
        Key::Y => b'y',
        Key::Z => b'z',
        _ => return None,
    };
    Some(letter - b'a' + 1)
}

fn letter(key: Key) -> Option<u8> {
    let letter = match key {
        Key::A => b'a',
        Key::B => b'b',
        Key::C => b'c',
        Key::D => b'd',
        Key::E => b'e',
        Key::F => b'f',
        Key::G => b'g',
        Key::H => b'h',
        Key::I => b'i',
        Key::J => b'j',
        Key::K => b'k',
        Key::L => b'l',
        Key::M => b'm',
        Key::N => b'n',
        Key::O => b'o',
        Key::P => b'p',
        Key::Q => b'q',
        Key::R => b'r',
        Key::S => b's',
        Key::T => b't',
        Key::U => b'u',
        Key::V => b'v',
        Key::W => b'w',
        Key::X => b'x',
        Key::Y => b'y',
        Key::Z => b'z',
        _ => return None,
    };
    Some(letter)
}

fn digit(key: Key) -> Option<(u8, u8)> {
    match key {
        Key::Num0 => Some((b'0', b')')),
        Key::Num1 => Some((b'1', b'!')),
        Key::Num2 => Some((b'2', b'@')),
        Key::Num3 => Some((b'3', b'#')),
        Key::Num4 => Some((b'4', b'$')),
        Key::Num5 => Some((b'5', b'%')),
        Key::Num6 => Some((b'6', b'^')),
        Key::Num7 => Some((b'7', b'&')),
        Key::Num8 => Some((b'8', b'*')),
        Key::Num9 => Some((b'9', b'(')),
        _ => None,
    }
}

fn punctuation(key: Key) -> Option<(u8, u8)> {
    match key {
        Key::Space => Some((b' ', b' ')),
        Key::Colon => Some((b';', b':')),
        Key::Comma => Some((b',', b'<')),
        Key::Backslash => Some((b'\\', b'|')),
        Key::Slash => Some((b'/', b'?')),
        Key::Pipe => Some((b'\\', b'|')),
        Key::Questionmark => Some((b'/', b'?')),
        Key::Exclamationmark => Some((b'1', b'!')),
        Key::OpenBracket => Some((b'[', b'{')),
        Key::CloseBracket => Some((b']', b'}')),
        Key::OpenCurlyBracket => Some((b'[', b'{')),
        Key::CloseCurlyBracket => Some((b']', b'}')),
        Key::Backtick => Some((b'`', b'~')),
        Key::Minus => Some((b'-', b'_')),
        Key::Period => Some((b'.', b'>')),
        Key::Plus => Some((b'=', b'+')),
        Key::Equals => Some((b'=', b'+')),
        Key::Semicolon => Some((b';', b':')),
        Key::Quote => Some((b'\'', b'"')),
        _ => None,
    }
}

/// Keys whose printable output normally arrives separately as `Event::Text`.
pub(crate) fn is_text_input_key(key: Key) -> bool {
    letter(key).is_some() || digit(key).is_some() || punctuation(key).is_some()
}

fn cursor_key(letter: u8, application_cursor: bool) -> Vec<u8> {
    if application_cursor {
        vec![ESC, b'O', letter]
    } else {
        vec![ESC, b'[', letter]
    }
}

fn tilde_key(number: u8) -> Vec<u8> {
    format!("\x1b[{number}~").into_bytes()
}

/// Translate an egui key press into terminal bytes.
///
/// Printable keys without Ctrl/Alt map through the US layout; the widget
/// relies on `Event::Text` for those so the user's keyboard layout is
/// respected. Ctrl and Alt combinations are encoded here. Returns `None` for
/// clipboard keys, unsupported function keys, and macOS Command shortcuts.
pub(crate) fn encode_key(
    key: Key,
    modifiers: Modifiers,
    application_cursor: bool,
) -> Option<Vec<u8>> {
    if matches!(key, Key::Copy | Key::Cut | Key::Paste) {
        return None;
    }
    if modifiers.mac_cmd && !modifiers.ctrl {
        return None;
    }
    let ctrl = modifiers.ctrl;
    let shift = modifiers.shift;

    let base = match key {
        Key::Enter => vec![b'\r'],
        Key::Tab => {
            if shift {
                b"\x1b[Z".to_vec()
            } else {
                vec![b'\t']
            }
        }
        Key::Backspace => vec![BACKSPACE],
        Key::Escape => vec![ESC],
        Key::ArrowUp => cursor_key(b'A', application_cursor),
        Key::ArrowDown => cursor_key(b'B', application_cursor),
        Key::ArrowRight => cursor_key(b'C', application_cursor),
        Key::ArrowLeft => cursor_key(b'D', application_cursor),
        Key::Home => cursor_key(b'H', application_cursor),
        Key::End => cursor_key(b'F', application_cursor),
        Key::Insert => tilde_key(2),
        Key::Delete => tilde_key(3),
        Key::PageUp => tilde_key(5),
        Key::PageDown => tilde_key(6),
        Key::F1 => b"\x1bOP".to_vec(),
        Key::F2 => b"\x1bOQ".to_vec(),
        Key::F3 => b"\x1bOR".to_vec(),
        Key::F4 => b"\x1bOS".to_vec(),
        Key::F5 => tilde_key(15),
        Key::F6 => tilde_key(17),
        Key::F7 => tilde_key(18),
        Key::F8 => tilde_key(19),
        Key::F9 => tilde_key(20),
        Key::F10 => tilde_key(21),
        Key::F11 => tilde_key(23),
        Key::F12 => tilde_key(24),
        Key::Space if ctrl => vec![0],
        Key::OpenBracket if ctrl => vec![0x1b],
        Key::Backslash if ctrl => vec![0x1c],
        Key::CloseBracket if ctrl => vec![0x1d],
        Key::OpenCurlyBracket if ctrl => vec![0x1e],
        Key::Minus if ctrl => vec![0x1f],
        Key::Slash | Key::Questionmark if ctrl => vec![BACKSPACE],
        _ => {
            if let Some(control) = control_letter(key).filter(|_| ctrl) {
                vec![control]
            } else if let Some(letter) = letter(key) {
                if shift {
                    vec![letter.to_ascii_uppercase()]
                } else {
                    vec![letter]
                }
            } else if let Some((plain, shifted)) = digit(key) {
                vec![if shift { shifted } else { plain }]
            } else if let Some((plain, shifted)) = punctuation(key) {
                vec![if shift && ctrl {
                    plain
                } else if shift {
                    shifted
                } else {
                    plain
                }]
            } else {
                return None;
            }
        }
    };

    if modifiers.alt {
        let mut bytes = Vec::with_capacity(base.len() + 1);
        bytes.push(ESC);
        bytes.extend_from_slice(&base);
        Some(bytes)
    } else {
        Some(base)
    }
}

/// Encode pasted text for the remote shell.
///
/// Line endings are normalized to LF. Bracketed paste wraps the text in the
/// mode's start/end markers; non-bracketed paste converts LF to CR so shells
/// receive Enter for each line.
pub(crate) fn encode_paste(text: &str, bracketed: bool) -> Vec<u8> {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    if bracketed {
        let mut bytes = Vec::with_capacity(normalized.len() + 12);
        bytes.extend_from_slice(b"\x1b[200~");
        bytes.extend_from_slice(normalized.as_bytes());
        bytes.extend_from_slice(b"\x1b[201~");
        bytes
    } else {
        normalized.replace('\n', "\r").into_bytes()
    }
}

/// Appearance and focus configuration for [`terminal_view`].
pub(crate) struct TerminalViewConfig<'a> {
    pub(crate) palette: &'a Palette,
    pub(crate) font_size: f32,
    pub(crate) line_height: f32,
    pub(crate) cursor_style: CursorStyle,
    pub(crate) cursor_blink: bool,
    pub(crate) accepts_input: bool,
    pub(crate) request_focus: bool,
}

/// Actions produced by one frame of [`terminal_view`].
#[derive(Default)]
pub(crate) struct TerminalResponse {
    pub(crate) input: Vec<u8>,
    /// New `(cols, rows)` when the widget resized the parser this frame.
    pub(crate) resize: Option<(u16, u16)>,
    pub(crate) copy_requested: bool,
}

struct CellMetrics {
    char_width: f32,
    row_height: f32,
    glyph_height: f32,
}

impl CellMetrics {
    fn text_offset_y(&self) -> f32 {
        ((self.row_height - self.glyph_height) * 0.5).max(0.0)
    }
}

fn measure_cells(ui: &egui::Ui, font_size: f32, line_height: f32) -> CellMetrics {
    let font_id = FontId::monospace(font_size);
    let (char_width, glyph_height) =
        ui.fonts(|fonts| (fonts.glyph_width(&font_id, 'M'), fonts.row_height(&font_id)));
    CellMetrics {
        char_width: char_width.max(1.0),
        row_height: (glyph_height * line_height.max(1.0)).max(1.0),
        glyph_height: glyph_height.max(1.0),
    }
}

fn paint_cells(
    painter: &egui::Painter,
    state: &TerminalState,
    palette: &Palette,
    font_id: &FontId,
    metrics: &CellMetrics,
    origin: Pos2,
) {
    let screen = state.screen();
    let cols = state.cols();
    let rows = state.rows();
    let text_offset = metrics.text_offset_y();
    let default_bg = palette.terminal_bg_color();

    for row in 0..rows {
        let row_y = origin.y + f32::from(row) * metrics.row_height;
        let mut col = 0u16;
        while col < cols {
            let Some(cell) = screen.cell(row, col) else {
                col += 1;
                continue;
            };
            if cell.is_wide_continuation() {
                col += 1;
                continue;
            }
            let style = cell_style(cell, palette);
            let start_col = col;
            let mut span = 0u16;
            let mut text = String::new();
            while col < cols {
                let Some(current) = screen.cell(row, col) else {
                    break;
                };
                if current.is_wide_continuation() {
                    span += 1;
                    col += 1;
                    continue;
                }
                if cell_style(current, palette) != style {
                    break;
                }
                let contents = current.contents();
                if contents.is_empty() {
                    text.push(' ');
                } else {
                    text.push_str(contents);
                }
                span += 1;
                if current.is_wide() && col + 1 < cols {
                    span += 1;
                    col += 1;
                }
                col += 1;
            }

            let x = origin.x + f32::from(start_col) * metrics.char_width;
            let run_rect = Rect::from_min_size(
                Pos2::new(x, row_y),
                Vec2::new(f32::from(span) * metrics.char_width, metrics.row_height),
            );
            if style.bg != default_bg {
                painter.rect_filled(run_rect, 0.0, style.bg);
            }

            let has_glyph = text.chars().any(|character| character != ' ');
            if has_glyph {
                let galley = painter.layout_no_wrap(text, font_id.clone(), style.fg);
                let text_pos = Pos2::new(x, row_y + text_offset);
                painter.galley(text_pos, galley.clone(), style.fg);
                if style.bold {
                    painter.galley(text_pos + Vec2::new(0.5, 0.0), galley, style.fg);
                }
            }
            if style.underline {
                let underline_y = row_y + metrics.row_height - 1.5;
                painter.line_segment(
                    [
                        Pos2::new(run_rect.left(), underline_y),
                        Pos2::new(run_rect.right(), underline_y),
                    ],
                    Stroke::new(1.0_f32, style.fg),
                );
            }
        }
    }
}

fn paint_cursor(
    painter: &egui::Painter,
    state: &TerminalState,
    palette: &Palette,
    metrics: &CellMetrics,
    origin: Pos2,
    style: CursorStyle,
) {
    let (row, col) = state.screen().cursor_position();
    if row >= state.rows() || col >= state.cols() {
        return;
    }
    let x = origin.x + f32::from(col) * metrics.char_width;
    let y = origin.y + f32::from(row) * metrics.row_height;
    let color = palette.cursor_color();
    match style {
        CursorStyle::Block => {
            let rect = Rect::from_min_size(
                Pos2::new(x, y),
                Vec2::new(metrics.char_width, metrics.row_height),
            );
            painter.rect_filled(rect, 0.0, color);
        }
        CursorStyle::Underline => {
            let rect = Rect::from_min_size(
                Pos2::new(x, y + metrics.row_height - 2.0),
                Vec2::new(metrics.char_width, 2.0),
            );
            painter.rect_filled(rect, 0.0, color);
        }
        CursorStyle::Bar => {
            let rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(2.0, metrics.row_height));
            painter.rect_filled(rect, 0.0, color);
        }
    }
}

/// Render the terminal into the remaining space of `ui`.
///
/// The widget measures the monospace font, resizes the parser grid to match
/// the available area, paints visible cells clipped to that area, applies
/// wheel scrollback when not on the alternate screen, and collects keyboard,
/// paste, and copy events while focused.
pub(crate) fn terminal_view(
    ui: &mut egui::Ui,
    state: &mut TerminalState,
    config: &TerminalViewConfig<'_>,
) -> TerminalResponse {
    let mut result = TerminalResponse::default();
    let id = ui.id().with("rovik_terminal");
    let available = ui.available_size();
    let (rect, response) = ui.allocate_exact_size(available, Sense::click());

    if response.clicked() || config.request_focus {
        ui.memory_mut(|memory| memory.request_focus(id));
    }
    ui.memory_mut(|memory| {
        memory.set_focus_lock_filter(
            id,
            EventFilter {
                tab: true,
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: true,
            },
        );
    });
    let focused = ui.memory(|memory| memory.has_focus(id));

    let font_id = FontId::monospace(config.font_size);
    let metrics = measure_cells(ui, config.font_size, config.line_height);
    let cols = (rect.width() / metrics.char_width).floor().max(1.0) as u16;
    let rows = (rect.height() / metrics.row_height).floor().max(0.0) as u16;
    let rows = rows.max(1);
    let cols = cols.max(1);
    if state.resize(rows, cols) {
        result.resize = Some((state.cols(), state.rows()));
    }

    if response.hovered() && !state.alternate_screen() {
        let scroll_delta = ui.input(|input| input.smooth_scroll_delta.y);
        if scroll_delta.abs() > 0.0 {
            let lines = ((scroll_delta.abs() / metrics.row_height).round() as usize).max(1);
            if scroll_delta > 0.0 {
                state.scroll_up(lines);
            } else {
                state.scroll_down(lines);
            }
        }
    }

    if focused && config.accepts_input {
        let application_cursor = state.application_cursor();
        let bracketed_paste = state.bracketed_paste();
        let mut input_bytes = Vec::new();
        let mut copy_requested = false;
        ui.input(|input| {
            let text_modifiers_blocked =
                input.modifiers.ctrl || input.modifiers.command || input.modifiers.alt;
            for event in &input.events {
                match event {
                    Event::Text(text) => {
                        if !text_modifiers_blocked {
                            input_bytes.extend_from_slice(text.as_bytes());
                        }
                    }
                    Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } => {
                        if is_text_input_key(*key)
                            && !modifiers.ctrl
                            && !modifiers.command
                            && !modifiers.alt
                        {
                            continue;
                        }
                        if let Some(bytes) = encode_key(*key, *modifiers, application_cursor) {
                            input_bytes.extend_from_slice(&bytes);
                        }
                    }
                    Event::Paste(text) => {
                        input_bytes.extend_from_slice(&encode_paste(text, bracketed_paste));
                    }
                    Event::Copy => copy_requested = true,
                    _ => {}
                }
            }
        });
        result.copy_requested = copy_requested;
        if !input_bytes.is_empty() {
            state.scroll_to_bottom();
            result.input = input_bytes;
        }
    }

    let painter = ui.painter_at(rect);
    let default_bg = config.palette.terminal_bg_color();
    painter.rect_filled(rect, 0.0, default_bg);
    paint_cells(
        &painter,
        state,
        config.palette,
        &font_id,
        &metrics,
        rect.min,
    );

    let cursor_visible = focused
        && !state.screen().hide_cursor()
        && state.scroll_offset() == 0
        && !state.alternate_screen();
    if cursor_visible {
        let blink_on =
            !config.cursor_blink || ((ui.input(|input| input.time) * 1.6) as i64) % 2 == 0;
        if blink_on {
            paint_cursor(
                &painter,
                state,
                config.palette,
                &metrics,
                rect.min,
                config.cursor_style,
            );
        }
        if config.cursor_blink {
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::to_color32;
    use vt100::Color;

    fn modifiers(ctrl: bool, alt: bool, shift: bool) -> Modifiers {
        Modifiers {
            alt,
            ctrl,
            shift,
            mac_cmd: false,
            command: ctrl,
        }
    }

    #[test]
    fn parsing_keeps_text_and_color_attributes() {
        let mut state = TerminalState::new(4, 20, 100);
        state.process(b"plain \x1b[31mred\x1b[0m \x1b[1;4;7minv\x1b[0m");
        let screen = state.screen();
        assert_eq!(screen.cell(0, 0).map(Cell::contents), Some("p"));
        assert_eq!(screen.cell(0, 6).map(Cell::contents), Some("r"));
        let red = screen.cell(0, 6).expect("red cell");
        assert_eq!(red.fgcolor(), Color::Idx(1));
        let inverse = screen.cell(0, 11).expect("inverse cell");
        assert!(inverse.bold());
        assert!(inverse.underline());
        assert!(inverse.inverse());
        assert_eq!(state.copy_text().lines().next(), Some("plain red inv"));
    }

    #[test]
    fn cell_style_maps_colors_and_attributes() {
        let palette = Palette::preset(crate::theme::ThemePreset::RovikDark).expect("palette");
        let mut state = TerminalState::new(2, 10, 10);
        state.process(b"\x1b[32;7mbold\x1b[0m \x1b[38;5;196mrgb\x1b[0m");
        let inverse = cell_style(state.screen().cell(0, 0).expect("cell"), &palette);
        assert_eq!(inverse.fg, to_color32(palette.terminal_bg));
        assert_eq!(inverse.bg, to_color32(palette.ansi[2]));
        let cube = cell_style(state.screen().cell(0, 5).expect("cell"), &palette);
        assert_eq!(cube.fg, Color32::from_rgb(255, 0, 0));
    }

    #[test]
    fn resize_updates_grid_dimensions() {
        let mut state = TerminalState::new(4, 10, 100);
        assert!(!state.resize(4, 10));
        assert!(state.resize(6, 30));
        assert_eq!((state.cols(), state.rows()), (30, 6));
        assert_eq!(state.screen().size(), (grid_size(6), grid_size(30)));
        state.process(b"\x1b[6;1HX");
        assert_eq!(state.screen().cell(5, 0).map(Cell::contents), Some("X"));
    }

    #[test]
    fn scrollback_clamps_and_resets() {
        let mut state = TerminalState::new(4, 10, 100);
        for line in 0..40 {
            state.process(format!("line {line}\r\n").as_bytes());
        }
        assert!(state.max_scrollback() > 5);
        state.scroll_up(3);
        assert_eq!(state.scroll_offset(), 3);
        state.scroll_up(usize::MAX);
        assert_eq!(state.scroll_offset(), state.max_scrollback());
        state.scroll_down(2);
        assert_eq!(state.scroll_offset(), state.max_scrollback() - 2);
        state.scroll_to_bottom();
        assert_eq!(state.scroll_offset(), 0);
        state.scroll_down(5);
        assert_eq!(state.scroll_offset(), 0);
    }

    #[test]
    fn alternate_screen_disables_scrolling() {
        let mut state = TerminalState::new(4, 10, 100);
        for line in 0..20 {
            state.process(format!("line {line}\r\n").as_bytes());
        }
        state.process(b"\x1b[?1049h");
        assert!(state.alternate_screen());
        state.scroll_up(5);
        assert_eq!(state.scroll_offset(), 0);
        state.process(b"\x1b[?1049l");
        assert!(!state.alternate_screen());
        state.scroll_up(5);
        assert_eq!(state.scroll_offset(), 5);
    }

    #[test]
    fn encodes_text_keys_and_control_keys() {
        let none = modifiers(false, false, false);
        assert_eq!(encode_key(Key::A, none, false), Some(b"a".to_vec()));
        assert_eq!(
            encode_key(Key::A, modifiers(false, false, true), false),
            Some(b"A".to_vec())
        );
        assert_eq!(encode_key(Key::Num5, none, false), Some(b"5".to_vec()));
        assert_eq!(
            encode_key(Key::OpenBracket, none, false),
            Some(b"[".to_vec())
        );
        assert_eq!(encode_key(Key::Enter, none, false), Some(b"\r".to_vec()));
        assert_eq!(encode_key(Key::Tab, none, false), Some(b"\t".to_vec()));
        assert_eq!(
            encode_key(Key::Tab, modifiers(false, false, true), false),
            Some(b"\x1b[Z".to_vec())
        );
        assert_eq!(encode_key(Key::Backspace, none, false), Some(vec![0x7f]));
        assert_eq!(encode_key(Key::Escape, none, false), Some(vec![0x1b]));

        assert_eq!(
            encode_key(Key::A, modifiers(true, false, false), false),
            Some(vec![1])
        );
        assert_eq!(
            encode_key(Key::Z, modifiers(true, false, false), false),
            Some(vec![26])
        );
        assert_eq!(
            encode_key(Key::Space, modifiers(true, false, false), false),
            Some(vec![0])
        );
        assert_eq!(
            encode_key(Key::OpenBracket, modifiers(true, false, false), false),
            Some(vec![0x1b])
        );
        assert_eq!(
            encode_key(Key::Backslash, modifiers(true, false, false), false),
            Some(vec![0x1c])
        );
        assert_eq!(
            encode_key(Key::CloseBracket, modifiers(true, false, false), false),
            Some(vec![0x1d])
        );
    }

    #[test]
    fn encodes_alt_prefixes_and_clipboard_keys() {
        assert_eq!(
            encode_key(Key::A, modifiers(false, true, false), false),
            Some(vec![0x1b, b'a'])
        );
        assert_eq!(
            encode_key(Key::Enter, modifiers(false, true, false), false),
            Some(vec![0x1b, b'\r'])
        );
        assert_eq!(
            encode_key(Key::A, modifiers(true, true, false), false),
            Some(vec![0x1b, 1])
        );
        assert_eq!(
            encode_key(Key::Copy, modifiers(false, false, false), false),
            None
        );
        assert_eq!(
            encode_key(Key::Cut, modifiers(false, false, false), false),
            None
        );
        assert_eq!(
            encode_key(Key::Paste, modifiers(false, false, false), false),
            None
        );
        assert_eq!(
            encode_key(Key::F13, modifiers(false, false, false), false),
            None
        );
        let mac_cmd = Modifiers {
            alt: false,
            ctrl: false,
            shift: false,
            mac_cmd: true,
            command: true,
        };
        assert_eq!(encode_key(Key::A, mac_cmd, false), None);
    }

    #[test]
    fn encodes_navigation_and_function_keys_in_both_cursor_modes() {
        let none = modifiers(false, false, false);
        assert_eq!(
            encode_key(Key::ArrowUp, none, false),
            Some(b"\x1b[A".to_vec())
        );
        assert_eq!(
            encode_key(Key::ArrowDown, none, false),
            Some(b"\x1b[B".to_vec())
        );
        assert_eq!(
            encode_key(Key::ArrowRight, none, false),
            Some(b"\x1b[C".to_vec())
        );
        assert_eq!(
            encode_key(Key::ArrowLeft, none, false),
            Some(b"\x1b[D".to_vec())
        );
        assert_eq!(
            encode_key(Key::ArrowUp, none, true),
            Some(b"\x1bOA".to_vec())
        );
        assert_eq!(
            encode_key(Key::ArrowLeft, none, true),
            Some(b"\x1bOD".to_vec())
        );
        assert_eq!(encode_key(Key::Home, none, false), Some(b"\x1b[H".to_vec()));
        assert_eq!(encode_key(Key::End, none, false), Some(b"\x1b[F".to_vec()));
        assert_eq!(encode_key(Key::Home, none, true), Some(b"\x1bOH".to_vec()));
        assert_eq!(encode_key(Key::End, none, true), Some(b"\x1bOF".to_vec()));
        assert_eq!(
            encode_key(Key::Insert, none, false),
            Some(b"\x1b[2~".to_vec())
        );
        assert_eq!(
            encode_key(Key::Delete, none, false),
            Some(b"\x1b[3~".to_vec())
        );
        assert_eq!(
            encode_key(Key::PageUp, none, false),
            Some(b"\x1b[5~".to_vec())
        );
        assert_eq!(
            encode_key(Key::PageDown, none, false),
            Some(b"\x1b[6~".to_vec())
        );
        assert_eq!(encode_key(Key::F1, none, false), Some(b"\x1bOP".to_vec()));
        assert_eq!(encode_key(Key::F4, none, false), Some(b"\x1bOS".to_vec()));
        assert_eq!(encode_key(Key::F5, none, false), Some(b"\x1b[15~".to_vec()));
        assert_eq!(
            encode_key(Key::F10, none, false),
            Some(b"\x1b[21~".to_vec())
        );
        assert_eq!(
            encode_key(Key::F12, none, false),
            Some(b"\x1b[24~".to_vec())
        );
    }

    #[test]
    fn pastes_normalize_line_endings_and_apply_brackets() {
        assert_eq!(encode_paste("a\r\nb\rc", false), b"a\rb\rc".to_vec());
        assert_eq!(
            encode_paste("a\r\nb\rc", true),
            b"\x1b[200~a\nb\nc\x1b[201~".to_vec()
        );
        assert_eq!(
            encode_paste("plain", true),
            b"\x1b[200~plain\x1b[201~".to_vec()
        );
    }

    #[test]
    fn text_input_key_detection_covers_printable_keys() {
        assert!(is_text_input_key(Key::A));
        assert!(is_text_input_key(Key::Num0));
        assert!(is_text_input_key(Key::Space));
        assert!(is_text_input_key(Key::Semicolon));
        assert!(!is_text_input_key(Key::Enter));
        assert!(!is_text_input_key(Key::Tab));
        assert!(!is_text_input_key(Key::ArrowUp));
        assert!(!is_text_input_key(Key::F1));
        assert!(!is_text_input_key(Key::Escape));
    }
}
