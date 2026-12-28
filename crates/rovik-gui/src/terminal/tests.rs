use super::input::{encode_key, encode_paste, is_text_input_key};
use super::state::{TerminalState, cell_style};
use super::view::{TerminalResponse, TerminalViewConfig, terminal_view};
use crate::design::to_color32;
use crate::theme::{CursorStyle, Palette};
use eframe::egui::{self, Color32, Event, Key, Modifiers, Pos2, Rect, Vec2};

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
    let palette = Palette::preset(crate::theme::ThemePreset::RovikDark).expect("palette");
    let mut state = TerminalState::new(4, 20, 100);
    state.process(b"plain \x1b[31mred\x1b[0m \x1b[1;4;7minv\x1b[0m");
    state.fill_viewport();
    let row = &state.viewport()[0];
    assert_eq!(row.inner[0].c(), 'p');
    assert_eq!(row.inner[6].c(), 'r');
    let red = cell_style(&row.inner[6], state.grid(), &palette);
    assert_eq!(red.fg, to_color32(palette.ansi[1]));
    // `\x1b[1;4;7m` is bold + underline + inverse with default colors, and
    // inverse swaps foreground and background.
    let inverse = cell_style(&row.inner[10], state.grid(), &palette);
    assert!(inverse.bold);
    assert!(inverse.underline);
    assert_eq!(inverse.fg, to_color32(palette.terminal_bg));
    assert_eq!(inverse.bg, to_color32(palette.terminal_fg));
    assert_eq!(state.copy_text().lines().next(), Some("plain red inv"));
}

#[test]
fn cell_style_maps_colors_and_attributes() {
    let palette = Palette::preset(crate::theme::ThemePreset::RovikDark).expect("palette");
    let mut state = TerminalState::new(2, 10, 10);
    state.process(b"\x1b[32;7mbold\x1b[0m \x1b[38;5;196mrgb\x1b[0m");
    state.fill_viewport();
    let row = &state.viewport()[0];
    // Green plus inverse: the colors swap, so the foreground becomes the
    // terminal background and the background ANSI green.
    let inverse = cell_style(&row.inner[0], state.grid(), &palette);
    assert_eq!(inverse.fg, to_color32(palette.terminal_bg));
    assert_eq!(inverse.bg, to_color32(palette.ansi[2]));
    // 256-color index 196 is pure red in the xterm cube.
    let cube = cell_style(&row.inner[5], state.grid(), &palette);
    assert_eq!(cube.fg, Color32::from_rgb(255, 0, 0));
}

#[test]
fn resize_updates_grid_dimensions() {
    let mut state = TerminalState::new(4, 10, 100);
    assert!(!state.resize(4, 10));
    assert!(state.resize(6, 30));
    assert_eq!((state.cols(), state.rows()), (30, 6));
    state.process(b"\x1b[6;1HX");
    state.fill_viewport();
    assert_eq!(state.viewport()[5].inner[0].c(), 'X');
}

/// Text of one viewport row, blanks rendered as spaces and trailing blanks
/// trimmed.
fn row_text(state: &TerminalState, row: usize) -> String {
    state.viewport()[row]
        .inner
        .iter()
        .map(|square| {
            let c = square.c();
            if c == '\0' { ' ' } else { c }
        })
        .collect::<String>()
        .trim_end()
        .to_owned()
}

#[test]
fn widening_reflows_wrapped_lines() {
    let mut state = TerminalState::new(4, 10, 100);
    state.process(b"0123456789ABCDEFGHIJ");
    state.fill_viewport();
    assert_eq!(row_text(&state, 0), "0123456789");
    assert_eq!(row_text(&state, 1), "ABCDEFGHIJ");
    assert!(state.resize(4, 20));
    state.fill_viewport();
    assert_eq!(row_text(&state, 0), "0123456789ABCDEFGHIJ");
    assert_eq!(row_text(&state, 1), "");
}

#[test]
fn narrowing_reflows_wrapped_lines() {
    let mut state = TerminalState::new(4, 20, 100);
    state.process(b"0123456789ABCDEFGHIJ");
    state.fill_viewport();
    assert_eq!(row_text(&state, 0), "0123456789ABCDEFGHIJ");
    assert!(state.resize(6, 10));
    state.fill_viewport();
    assert_eq!(row_text(&state, 0), "0123456789");
    assert_eq!(row_text(&state, 1), "ABCDEFGHIJ");
}

#[test]
fn scrollback_clamps_and_resets() {
    let mut state = TerminalState::new(4, 10, 100);
    for line in 0..40 {
        state.process(format!("line {line}\r\n").as_bytes());
    }
    state.scroll_up(3);
    assert_eq!(state.scroll_offset(), 3);
    state.scroll_up(usize::MAX);
    let clamped = state.scroll_offset();
    assert!(clamped > 5);
    state.scroll_down(2);
    assert_eq!(state.scroll_offset(), clamped - 2);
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

fn run_terminal_frame(
    ctx: &egui::Context,
    state: &mut TerminalState,
    events: Vec<Event>,
    request_focus: bool,
) -> TerminalResponse {
    let palette = Palette::preset(crate::theme::ThemePreset::RovikDark).expect("palette");
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
        events,
        ..Default::default()
    };
    let mut response = TerminalResponse::default();
    let _ = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let config = TerminalViewConfig {
                palette: &palette,
                font_size: 13.0,
                line_height: 1.25,
                cursor_style: CursorStyle::Block,
                cursor_blink: false,
                accepts_input: true,
                request_focus,
                tab_id: 1,
            };
            response = terminal_view(ui, state, &config);
        });
    });
    response
}

#[test]
fn terminal_keeps_focus_and_accepts_text_across_frames() {
    let ctx = egui::Context::default();
    let mut state = TerminalState::new(24, 80, 100);
    let first = run_terminal_frame(&ctx, &mut state, Vec::new(), true);
    assert!(first.focused);
    let second = run_terminal_frame(&ctx, &mut state, Vec::new(), false);
    assert!(
        second.focused,
        "focus must survive after the frame that requested it"
    );
    let third = run_terminal_frame(&ctx, &mut state, vec![Event::Text("ls".to_owned())], false);
    assert!(third.focused);
    assert_eq!(third.input, b"ls");
}
