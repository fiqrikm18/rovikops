//! Keyboard and paste translation into terminal byte sequences.

use eframe::egui::{Key, Modifiers};

const BACKSPACE: u8 = 0x7f;
const ESC: u8 = 0x1b;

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
