//! Keyboard translation for remote shells.
//!
//! Converts iced key events into the byte sequences a PTY expects: control
//! characters for `Ctrl`+letter, CSI/SS3 sequences for navigation and
//! function keys with their modifier parameters, and an `ESC` prefix for
//! `Alt`. Text produced by the keyboard (including IME and shifted
//! characters) is forwarded verbatim when no `Ctrl` or `Alt` is held.

use iced::keyboard::key::Named;
use iced::keyboard::{Event, Key};

/// Translate a key-press event into bytes for the remote shell.
///
/// Returns `None` for key releases, modifier-only changes, and combinations
/// the shell cannot express (`Ctrl` with an unmappable character).
pub fn terminal_bytes(event: &Event) -> Option<Vec<u8>> {
    let Event::KeyPressed {
        key,
        modifiers,
        text,
        ..
    } = event
    else {
        return None;
    };
    let ctrl = modifiers.control();
    let alt = modifiers.alt();
    let shift = modifiers.shift();

    if let Key::Named(named) = key {
        return encode_named(*named, ctrl, alt, shift);
    }

    // Character-producing keys. `Key::Character` carries the locale-aware
    // string; `text` covers unidentified keys that still produced output.
    let string = match key {
        Key::Character(string) => Some(string.to_string()),
        Key::Unidentified => text.as_ref().map(|value| value.to_string()),
        Key::Named(_) => None,
    }
    .or_else(|| text.as_ref().map(|value| value.to_string()))?;
    if string.is_empty() {
        return None;
    }

    if ctrl {
        let mut chars = string.chars();
        let first = chars.next()?;
        // Only single-character combos map to control codes; multi-character
        // strings (some IME output) pass through as text instead.
        if chars.next().is_none() {
            return control_character(first).map(|byte| vec![byte]);
        }
        return None;
    }

    let mut bytes = Vec::with_capacity(string.len() + usize::from(alt));
    if alt {
        bytes.push(0x1b);
    }
    bytes.extend_from_slice(string.as_bytes());
    Some(bytes)
}

fn control_character(ch: char) -> Option<u8> {
    match ch {
        'a'..='z' => Some(ch as u8 - b'a' + 1),
        'A'..='Z' => Some(ch as u8 - b'A' + 1),
        ' ' | '@' | '2' => Some(0),
        '[' => Some(27),
        '\\' => Some(28),
        ']' => Some(29),
        '^' => Some(30),
        '_' => Some(31),
        _ => None,
    }
}

fn encode_named(named: Named, ctrl: bool, alt: bool, shift: bool) -> Option<Vec<u8>> {
    let escape = if alt { vec![0x1b] } else { Vec::new() };
    // xterm modifier parameter: 1 + shift + 2*alt + 4*ctrl.
    let param = 1 + u16::from(shift) + 2 * u16::from(alt) + 4 * u16::from(ctrl);

    match named {
        Named::Enter => Some(b"\r".to_vec()),
        Named::Tab => Some(if shift {
            b"\x1b[Z".to_vec()
        } else {
            b"\t".to_vec()
        }),
        Named::Backspace => Some(with_escape(escape, 0x7f)),
        Named::Escape => Some(b"\x1b".to_vec()),
        Named::Space => {
            if ctrl {
                Some(vec![0])
            } else {
                Some(b" ".to_vec())
            }
        }
        Named::ArrowUp => Some(csi_sequence('A', param, &escape)),
        Named::ArrowDown => Some(csi_sequence('B', param, &escape)),
        Named::ArrowRight => Some(csi_sequence('C', param, &escape)),
        Named::ArrowLeft => Some(csi_sequence('D', param, &escape)),
        Named::Home => Some(csi_sequence('H', param, &escape)),
        Named::End => Some(csi_sequence('F', param, &escape)),
        Named::PageUp => Some(tilde_sequence(5, param, &escape)),
        Named::PageDown => Some(tilde_sequence(6, param, &escape)),
        Named::Delete => Some(tilde_sequence(3, param, &escape)),
        Named::Insert => Some(tilde_sequence(2, param, &escape)),
        // Numpad digits and operators arrive as `Key::Character` text, so the
        // character path above covers them; only named keys land here.
        Named::F1 => Some(ss3_sequence('P', param, &escape)),
        Named::F2 => Some(ss3_sequence('Q', param, &escape)),
        Named::F3 => Some(ss3_sequence('R', param, &escape)),
        Named::F4 => Some(ss3_sequence('S', param, &escape)),
        Named::F5 => Some(tilde_sequence(15, param, &escape)),
        Named::F6 => Some(tilde_sequence(17, param, &escape)),
        Named::F7 => Some(tilde_sequence(18, param, &escape)),
        Named::F8 => Some(tilde_sequence(19, param, &escape)),
        Named::F9 => Some(tilde_sequence(20, param, &escape)),
        Named::F10 => Some(tilde_sequence(21, param, &escape)),
        Named::F11 => Some(tilde_sequence(23, param, &escape)),
        Named::F12 => Some(tilde_sequence(24, param, &escape)),
        Named::F13 => Some(tilde_sequence(25, param, &escape)),
        Named::F14 => Some(tilde_sequence(26, param, &escape)),
        Named::F15 => Some(tilde_sequence(28, param, &escape)),
        Named::F16 => Some(tilde_sequence(29, param, &escape)),
        Named::F17 => Some(tilde_sequence(31, param, &escape)),
        Named::F18 => Some(tilde_sequence(32, param, &escape)),
        Named::F19 => Some(tilde_sequence(33, param, &escape)),
        Named::F20 => Some(tilde_sequence(34, param, &escape)),
        _ => None,
    }
}

fn with_escape(mut escape: Vec<u8>, byte: u8) -> Vec<u8> {
    escape.push(byte);
    escape
}

fn csi_sequence(final_byte: char, param: u16, escape: &[u8]) -> Vec<u8> {
    let mut bytes = escape.to_vec();
    bytes.push(0x1b);
    bytes.push(b'[');
    if param > 1 {
        bytes.push(b'1');
        bytes.push(b';');
        bytes.extend_from_slice(param.to_string().as_bytes());
    }
    bytes.push(final_byte as u8);
    bytes
}

fn tilde_sequence(number: u16, param: u16, escape: &[u8]) -> Vec<u8> {
    let mut bytes = escape.to_vec();
    bytes.push(0x1b);
    bytes.push(b'[');
    bytes.extend_from_slice(number.to_string().as_bytes());
    if param > 1 {
        bytes.push(b';');
        bytes.extend_from_slice(param.to_string().as_bytes());
    }
    bytes.push(b'~');
    bytes
}

fn ss3_sequence(final_byte: char, param: u16, escape: &[u8]) -> Vec<u8> {
    let mut bytes = escape.to_vec();
    if param > 1 {
        bytes.push(0x1b);
        bytes.push(b'[');
        bytes.push(b'1');
        bytes.push(b';');
        bytes.extend_from_slice(param.to_string().as_bytes());
        bytes.push(final_byte as u8);
    } else {
        bytes.push(0x1b);
        bytes.push(b'O');
        bytes.push(final_byte as u8);
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::keyboard::{Key, Location, Modifiers, key};

    fn pressed(key: Key, modifiers: Modifiers) -> Event {
        Event::KeyPressed {
            key,
            modified_key: Key::Unidentified,
            physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
            location: Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        }
    }

    fn mods(ctrl: bool, shift: bool, alt: bool) -> Modifiers {
        let mut modifiers = Modifiers::empty();
        if ctrl {
            modifiers |= Modifiers::CTRL;
        }
        if shift {
            modifiers |= Modifiers::SHIFT;
        }
        if alt {
            modifiers |= Modifiers::ALT;
        }
        modifiers
    }

    #[test]
    fn plain_characters_pass_through() {
        let event = pressed(Key::Character("a".into()), mods(false, false, false));
        assert_eq!(terminal_bytes(&event), Some(b"a".to_vec()));
    }

    #[test]
    fn ctrl_letters_become_control_characters() {
        let event = pressed(Key::Character("c".into()), mods(true, false, false));
        assert_eq!(terminal_bytes(&event), Some(vec![3]));
        let event = pressed(Key::Character("C".into()), mods(true, false, false));
        assert_eq!(terminal_bytes(&event), Some(vec![3]));
        let event = pressed(Key::Character("z".into()), mods(true, false, false));
        assert_eq!(terminal_bytes(&event), Some(vec![26]));
    }

    #[test]
    fn ctrl_with_unmappable_character_sends_nothing() {
        let event = pressed(Key::Character("1".into()), mods(true, false, false));
        assert_eq!(terminal_bytes(&event), None);
    }

    #[test]
    fn alt_prefixes_the_character() {
        let event = pressed(Key::Character("x".into()), mods(false, false, true));
        assert_eq!(terminal_bytes(&event), Some(b"\x1bx".to_vec()));
    }

    #[test]
    fn named_keys_use_xterm_sequences() {
        let enter = pressed(Key::Named(Named::Enter), mods(false, false, false));
        assert_eq!(terminal_bytes(&enter), Some(b"\r".to_vec()));
        let tab = pressed(Key::Named(Named::Tab), mods(false, false, false));
        assert_eq!(terminal_bytes(&tab), Some(b"\t".to_vec()));
        let backspace = pressed(Key::Named(Named::Backspace), mods(false, false, false));
        assert_eq!(terminal_bytes(&backspace), Some(vec![0x7f]));
        let up = pressed(Key::Named(Named::ArrowUp), mods(false, false, false));
        assert_eq!(terminal_bytes(&up), Some(b"\x1b[A".to_vec()));
        let page_up = pressed(Key::Named(Named::PageUp), mods(false, false, false));
        assert_eq!(terminal_bytes(&page_up), Some(b"\x1b[5~".to_vec()));
    }

    #[test]
    fn modifier_parameters_are_encoded() {
        let ctrl_right = pressed(Key::Named(Named::ArrowRight), mods(true, false, false));
        assert_eq!(terminal_bytes(&ctrl_right), Some(b"\x1b[1;5C".to_vec()));
        let shift_tab = pressed(Key::Named(Named::Tab), mods(false, true, false));
        assert_eq!(terminal_bytes(&shift_tab), Some(b"\x1b[Z".to_vec()));
        let alt_backspace = pressed(Key::Named(Named::Backspace), mods(false, false, true));
        assert_eq!(terminal_bytes(&alt_backspace), Some(b"\x1b\x7f".to_vec()));
    }

    #[test]
    fn function_keys_use_ss3_and_tilde_forms() {
        let f1 = pressed(Key::Named(Named::F1), mods(false, false, false));
        assert_eq!(terminal_bytes(&f1), Some(b"\x1bOP".to_vec()));
        let f5 = pressed(Key::Named(Named::F5), mods(false, false, false));
        assert_eq!(terminal_bytes(&f5), Some(b"\x1b[15~".to_vec()));
        let shift_f1 = pressed(Key::Named(Named::F1), mods(false, true, false));
        assert_eq!(terminal_bytes(&shift_f1), Some(b"\x1b[1;2P".to_vec()));
    }

    #[test]
    fn key_releases_are_ignored() {
        let event = Event::KeyReleased {
            key: Key::Named(Named::Enter),
            modified_key: Key::Unidentified,
            physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
            location: Location::Standard,
            modifiers: Modifiers::empty(),
        };
        assert_eq!(terminal_bytes(&event), None);
    }
}
