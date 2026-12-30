//! The terminal pane: grid rendering, status footers, and the render cache.
//!
//! [`rebuild_render`] turns the `rio-vt` grid into styled spans (one run list
//! per display line, background colours as span highlights, the cursor as an
//! inverse cell) and stores them on the session. The view maps the cached
//! rows onto `Rich` widgets, one per line, so shaping work only happens when
//! the grid actually changed.

use iced::widget::text::{Rich, Span, Wrapping};
use iced::widget::{Column, button, column, container, row, space, text};
use iced::window;
use iced::{Background, Border, Color, Element, Fill, Length};

use rio_vt::crosswords::grid::Indexed;
use rio_vt::crosswords::square::{Square, Wide};
use rio_vt::crosswords::style::StyleFlags;

use crate::app::{Message, ProjectMessage};
use crate::terminal::{CellRun, RenderedRows, TermStatus, TerminalSession};
use crate::ui::theme::{self, ACCENT, DANGER, TERM_BACKGROUND, TERM_LINE_HEIGHT, TERM_SIZE};
use crate::workspace::PaneId;

/// A render-merge key: two adjacent cells merge into one span when their
/// keys are equal.
#[derive(Clone, PartialEq)]
struct RunKey {
    fg: Color,
    bg: Color,
    bold: bool,
    italic: bool,
    underline: bool,
    inverse: bool,
}

/// Rebuild the session's rendered rows from the grid.
///
/// Callers invoke this after every grid change (output, resize, status);
/// the view then reads [`TerminalSession::rendered`] without mutating state.
pub fn rebuild_render(session: &mut TerminalSession) {
    let cursor = session.grid.cursor();
    let cursor_row = cursor.pos.row.0;
    let cursor_col = cursor.pos.col.0;
    let show_cursor = session.status.is_live();

    let mut rows: Vec<Vec<CellRun>> = Vec::new();
    let mut current: Vec<CellRun> = Vec::new();
    let mut run_text = String::new();
    let mut run_key: Option<RunKey> = None;
    let mut last_row: Option<i32> = None;

    for Indexed { pos, square } in session.grid.grid.display_iter() {
        let row = pos.row.0;
        if last_row != Some(row) {
            if last_row.is_some() {
                flush_run(&mut current, run_key.take(), &mut run_text);
                rows.push(finish_row(std::mem::take(&mut current)));
            }
            run_key = None;
            run_text.clear();
            last_row = Some(row);
        }
        // The second half of a double-width glyph carries no text of its own.
        if matches!(square.wide(), Wide::Spacer | Wide::LeadingSpacer) {
            continue;
        }

        let is_cursor = show_cursor && row == cursor_row && pos.col.0 == cursor_col;
        let key = run_key_for(&session.grid.grid, square, is_cursor);
        if run_key.as_ref() == Some(&key) {
            run_text.push(square.c());
        } else {
            flush_run(&mut current, run_key.take(), &mut run_text);
            run_key = Some(key);
            run_text.push(square.c());
        }
    }
    flush_run(&mut current, run_key.take(), &mut run_text);
    rows.push(finish_row(current));

    session.rendered = Some(RenderedRows {
        version: session.render_version,
        rows,
    });
}

fn flush_run(current: &mut Vec<CellRun>, key: Option<RunKey>, run_text: &mut String) {
    if let Some(key) = key {
        current.push(CellRun {
            text: std::mem::take(run_text),
            fg: key.fg,
            bg: key.bg,
            bold: key.bold,
            italic: key.italic,
            underline: key.underline,
            inverse: key.inverse,
        });
    }
    run_text.clear();
}

fn finish_row(mut row: Vec<CellRun>) -> Vec<CellRun> {
    if row.is_empty() {
        row.push(CellRun {
            text: String::from(" "),
            fg: theme::TERM_FOREGROUND,
            bg: theme::TERM_BACKGROUND,
            bold: false,
            italic: false,
            underline: false,
            inverse: false,
        });
    }
    row
}

fn run_key_for(
    grid: &rio_vt::crosswords::grid::Grid<Square>,
    square: &Square,
    is_cursor: bool,
) -> RunKey {
    let style = grid.style_of(square);
    let mut fg = theme::ansi_color(&style.fg);
    let mut bg = theme::ansi_color(&style.bg);
    let inverse = style.flags.contains(StyleFlags::INVERSE) || is_cursor;
    if inverse {
        std::mem::swap(&mut fg, &mut bg);
    }
    RunKey {
        fg,
        bg,
        bold: style.flags.contains(StyleFlags::BOLD),
        italic: style.flags.contains(StyleFlags::ITALIC),
        underline: style.flags.intersects(StyleFlags::ALL_UNDERLINES),
        inverse,
    }
}

/// The terminal pane view for one slot.
pub fn view<'a>(
    session: &'a TerminalSession,
    slot: PaneId,
    focused: bool,
    window_id: window::Id,
) -> Element<'a, Message> {
    let rows: &[Vec<CellRun>] = match &session.rendered {
        Some(rendered) if rendered.version == session.render_version => &rendered.rows,
        _ => &[],
    };

    let body: Element<'a, Message> = match &session.status {
        TermStatus::Connecting => connecting_body(session),
        TermStatus::Connected => rows_body(rows),
        TermStatus::Closed => footer_body(rows, "Session closed", session, slot, window_id),
        TermStatus::Failed(message) => footer_body(rows, message, session, slot, window_id),
    };

    container(body)
        .id(theme::term_container_id(slot))
        .width(Fill)
        .height(Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(TERM_BACKGROUND)),
            border: Border {
                width: 1.0,
                color: if focused { ACCENT } else { Color::TRANSPARENT },
                radius: theme::RADIUS_MD.into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn connecting_body<'a>(session: &'a TerminalSession) -> Element<'a, Message> {
    container(
        column![
            row![
                text("Connecting to ").size(12.5).color(theme::TEXT_MUTED),
                text(session.target.clone())
                    .size(12.5)
                    .font(theme::mono_font())
                    .color(theme::TEXT),
            ]
            .spacing(4),
            text("Waiting for the server…")
                .size(11.5)
                .color(theme::TEXT_FAINT),
        ]
        .spacing(8),
    )
    .center_x(Fill)
    .center_y(Fill)
    .into()
}

fn rows_body<'a>(rows: &'a [Vec<CellRun>]) -> Element<'a, Message> {
    let mut lines: Column<'a, Message> = column![].spacing(0.0);
    if rows.is_empty() {
        lines = lines.push(blank_line());
    } else {
        for row in rows {
            lines = lines.push(rows_line(row));
        }
    }
    container(lines).width(Fill).height(Fill).into()
}

/// One display line: each run becomes a span carrying its own colour,
/// font, and background highlight.
fn rows_line<'a>(runs: &'a [CellRun]) -> Rich<'a, (), Message> {
    let spans: Vec<Span<'a>> = runs
        .iter()
        .map(|run| {
            let font = match (run.bold, run.italic) {
                (true, true) => theme::mono_bold_italic(),
                (true, false) => theme::mono_bold(),
                (false, true) => theme::mono_italic(),
                (false, false) => theme::mono_font(),
            };
            let span = Span::new(run.text.clone())
                .color(run.fg)
                .font(font)
                .underline(run.underline);
            // Cells whose background equals the terminal background need no
            // highlight; an inverted cell always paints, so the cursor renders
            // as a solid block.
            if run.inverse || run.bg != TERM_BACKGROUND {
                span.background(Background::Color(run.bg))
            } else {
                span
            }
        })
        .collect();
    rich(spans)
}

fn blank_line<'a>() -> Rich<'a, (), Message> {
    rich(vec![Span::new(String::from(" "))])
}

fn rich<'a>(spans: Vec<Span<'a>>) -> Rich<'a, (), Message> {
    Rich::with_spans(spans)
        .size(TERM_SIZE)
        .line_height(TERM_LINE_HEIGHT)
        .font(theme::mono_font())
        .wrapping(Wrapping::None)
        .width(Length::Shrink)
}

fn footer_body<'a>(
    rows: &'a [Vec<CellRun>],
    message: &'a str,
    session: &'a TerminalSession,
    slot: PaneId,
    window_id: window::Id,
) -> Element<'a, Message> {
    let mut actions = row![].spacing(6);
    if session.saved.is_some() {
        actions = actions.push(
            button(text("Retry").size(11.5))
                .style(theme::secondary_button)
                .padding([3.0, 10.0])
                .on_press(Message::Project(
                    window_id,
                    ProjectMessage::TerminalRetry { slot },
                )),
        );
    }
    actions = actions.push(
        button(text("Close").size(11.5))
            .style(theme::ghost_button)
            .padding([3.0, 8.0])
            .on_press(Message::Project(window_id, ProjectMessage::CloseSlot(slot))),
    );

    container(
        column![
            rows_body(rows),
            container(
                row![
                    text(message).size(11.5).color(DANGER),
                    space::horizontal(),
                    actions,
                ]
                .spacing(8)
                .padding([4, 10])
            )
            .style(theme::panel(theme::SURFACE)),
        ]
        .spacing(0.0),
    )
    .into()
}
