//! Painted terminal widget: metrics, cells, cursor, focus, and input events.

use std::time::Duration;

use eframe::egui::{self, Color32, Event, EventFilter, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use rio_vt::crosswords::square::{ContentTag, Wide};

use crate::design::{dim, to_color32};
use crate::ids;
use crate::theme::{CursorStyle, Palette, font_family_mono_bold};

use super::input::{encode_key, encode_paste, is_text_input_key};
use super::state::{TerminalState, cell_style};

/// Minimum measured cell or row dimension, guarding against zero-sized fonts.
const MIN_METRIC: f32 = 1.0;
/// Thickness and vertical inset of underlines painted under terminal cells.
const UNDERLINE_THICKNESS: f32 = 1.0;
const UNDERLINE_OFFSET: f32 = 1.5;
/// Cursor geometry for the non-block cursor styles.
const CURSOR_UNDERLINE_HEIGHT: f32 = 2.0;
const CURSOR_BAR_WIDTH: f32 = 2.0;
/// Blink cadence: two visual steps per second at `CURSOR_BLINK_HZ`.
const CURSOR_BLINK_HZ: f64 = 1.6;
const CURSOR_BLINK_REPAINT: Duration = Duration::from_millis(500);

/// Appearance and focus configuration for [`terminal_view`].
pub(crate) struct TerminalViewConfig<'a> {
    pub(crate) palette: &'a Palette,
    pub(crate) font_size: f32,
    pub(crate) line_height: f32,
    pub(crate) cursor_style: CursorStyle,
    pub(crate) cursor_blink: bool,
    pub(crate) accepts_input: bool,
    pub(crate) request_focus: bool,
    /// Stable per-tab identity so split panes each get their own focus and
    /// interaction id instead of sharing one.
    pub(crate) tab_id: u64,
}

/// Actions produced by one frame of [`terminal_view`].
#[derive(Default)]
pub(crate) struct TerminalResponse {
    pub(crate) input: Vec<u8>,
    /// New `(cols, rows)` when the widget resized the parser this frame.
    pub(crate) resize: Option<(u16, u16)>,
    pub(crate) copy_requested: bool,
    /// Whether the terminal widget owns keyboard focus after this frame.
    pub(crate) focused: bool,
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
        char_width: char_width.max(MIN_METRIC),
        row_height: (glyph_height * line_height.max(1.0)).max(MIN_METRIC),
        glyph_height: glyph_height.max(MIN_METRIC),
    }
}

fn paint_cells(
    painter: &egui::Painter,
    state: &TerminalState,
    palette: &Palette,
    font_id: &FontId,
    bold_font_id: &FontId,
    metrics: &CellMetrics,
    origin: Pos2,
) {
    let rows = state.viewport();
    let grid = state.grid();
    let text_offset = metrics.text_offset_y();
    let default_bg = palette.terminal_bg_color();

    for (row_idx, row) in rows.iter().enumerate() {
        let row_y = origin.y + row_idx as f32 * metrics.row_height;
        let cells = &row.inner;
        let mut col = 0usize;
        while col < cells.len() {
            let square = cells[col];
            // Background-only cells carry their color inside the cell and
            // have no glyph; paint the cell and move on.
            let tag = square.content_tag();
            if tag != ContentTag::Codepoint {
                let background = match tag {
                    ContentTag::BgPalette => to_color32(palette.indexed(square.bg_palette_index())),
                    _ => {
                        let (red, green, blue) = square.bg_rgb();
                        Color32::from_rgb(red, green, blue)
                    }
                };
                let run_rect = Rect::from_min_size(
                    Pos2::new(origin.x + col as f32 * metrics.char_width, row_y),
                    Vec2::new(metrics.char_width, metrics.row_height),
                );
                painter.rect_filled(run_rect, 0.0, background);
                col += 1;
                continue;
            }
            if matches!(square.wide(), Wide::Spacer | Wide::LeadingSpacer) {
                col += 1;
                continue;
            }
            let style = cell_style(&square, grid, palette);
            let start_col = col;
            let mut span = 0usize;
            let mut text = String::new();
            while col < cells.len() {
                let current = cells[col];
                if current.content_tag() != ContentTag::Codepoint {
                    break;
                }
                if matches!(current.wide(), Wide::Spacer | Wide::LeadingSpacer) {
                    span += 1;
                    col += 1;
                    continue;
                }
                if cell_style(&current, grid, palette) != style {
                    break;
                }
                let c = current.c();
                if c == '\0' {
                    text.push(' ');
                } else {
                    text.push(c);
                }
                span += 1;
                if current.wide() == Wide::Wide && col + 1 < cells.len() {
                    span += 1;
                    col += 1;
                }
                col += 1;
            }

            let x = origin.x + start_col as f32 * metrics.char_width;
            let run_rect = Rect::from_min_size(
                Pos2::new(x, row_y),
                Vec2::new(span as f32 * metrics.char_width, metrics.row_height),
            );
            if style.bg != default_bg {
                painter.rect_filled(run_rect, 0.0, style.bg);
            }

            let has_glyph = text.chars().any(|character| character != ' ');
            if has_glyph {
                let glyph_font = if style.bold {
                    bold_font_id.clone()
                } else {
                    font_id.clone()
                };
                let galley = painter.layout_no_wrap(text, glyph_font, style.fg);
                let text_pos = Pos2::new(x, row_y + text_offset);
                painter.galley(text_pos, galley, style.fg);
            }
            if style.underline {
                let underline_y = row_y + metrics.row_height - UNDERLINE_OFFSET;
                painter.line_segment(
                    [
                        Pos2::new(run_rect.left(), underline_y),
                        Pos2::new(run_rect.right(), underline_y),
                    ],
                    Stroke::new(UNDERLINE_THICKNESS, style.fg),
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
    let (row, col) = state.cursor_pos();
    if row < 0 || row >= i32::from(state.rows()) || col >= usize::from(state.cols()) {
        return;
    }
    let x = origin.x + col as f32 * metrics.char_width;
    let y = origin.y + row as f32 * metrics.row_height;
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
                Pos2::new(x, y + metrics.row_height - CURSOR_UNDERLINE_HEIGHT),
                Vec2::new(metrics.char_width, CURSOR_UNDERLINE_HEIGHT),
            );
            painter.rect_filled(rect, 0.0, color);
        }
        CursorStyle::Bar => {
            let rect = Rect::from_min_size(
                Pos2::new(x, y),
                Vec2::new(CURSOR_BAR_WIDTH, metrics.row_height),
            );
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
    // Register the terminal with a stable per-tab id and Sense::click so egui
    // keeps focus on it across frames; a focus id that is never registered as
    // a widget is dropped by egui's end-of-pass dead-man switch. The id is
    // unique per tab so split panes do not fight over focus or keystrokes.
    let id = egui::Id::new((ids::TERMINAL, config.tab_id));
    let available = ui.available_size();
    let (_, rect) = ui.allocate_space(available);
    let response = ui.interact(rect, id, Sense::click());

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
    let bold_font_id = FontId::new(config.font_size, font_family_mono_bold());
    let metrics = measure_cells(ui, config.font_size, config.line_height);
    let padded = rect.shrink(dim::TERMINAL_PADDING);
    let cols = (padded.width().max(0.0) / metrics.char_width)
        .floor()
        .max(1.0) as u16;
    let rows = (padded.height().max(0.0) / metrics.row_height)
        .floor()
        .max(0.0) as u16;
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
    state.fill_viewport();
    paint_cells(
        &painter,
        state,
        config.palette,
        &font_id,
        &bold_font_id,
        &metrics,
        padded.min,
    );

    let cursor_visible =
        focused && state.cursor_shown() && state.scroll_offset() == 0 && !state.alternate_screen();
    if cursor_visible {
        let blink_on = !config.cursor_blink
            || (ui.input(|input| input.time) * CURSOR_BLINK_HZ) as i64 % 2 == 0;
        if blink_on {
            paint_cursor(
                &painter,
                state,
                config.palette,
                &metrics,
                padded.min,
                config.cursor_style,
            );
        }
        if config.cursor_blink {
            ui.ctx().request_repaint_after(CURSOR_BLINK_REPAINT);
        }
    }

    result.focused = focused;
    result
}
