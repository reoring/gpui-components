//! What a GPUI keystroke or wheel turn means to a terminal: pure functions, tested without a
//! window.

use gpui_kit::Keystroke;

use crate::emulator::{Key, KeyCode, KeyModifiers};

/// What the platform's clipboard keys ask of the view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipboardKey {
    Copy,
    Paste,
}

/// The clipboard key `keystroke` is, on macOS (`mac`) or elsewhere: Command+C and Command+V on
/// macOS; Control+Shift+C and Control+Shift+V elsewhere, because Control+C and Control+V
/// belong to the program in the terminal.
pub fn clipboard_key(keystroke: &Keystroke, mac: bool) -> Option<ClipboardKey> {
    let m = &keystroke.modifiers;
    let chord = if mac {
        m.platform && !m.control && !m.alt && !m.shift
    } else {
        m.control && m.shift && !m.alt && !m.platform
    };
    if !chord {
        return None;
    }
    match keystroke.key.to_ascii_lowercase().as_str() {
        "c" => Some(ClipboardKey::Copy),
        "v" => Some(ClipboardKey::Paste),
        _ => None,
    }
}

/// The terminal key a GPUI keystroke is, or `None` for one a terminal has no key for (a
/// modifier alone, a media key).
///
/// Named keys map by name. A printable key types what the platform says it types
/// (`key_char`), so Shift and the keyboard layout apply; with Control or Alt it is the key's
/// own character (Shift applied to a letter), which is what those modifiers combine with.
pub fn key_of(keystroke: &Keystroke) -> Option<Key> {
    let m = &keystroke.modifiers;
    let modifiers = KeyModifiers {
        shift: m.shift,
        control: m.control,
        alt: m.alt,
        platform: m.platform,
    };
    let code = match keystroke.key.as_str() {
        "enter" => KeyCode::Enter,
        "backspace" => KeyCode::Backspace,
        "tab" => KeyCode::Tab,
        "escape" => KeyCode::Escape,
        "up" => KeyCode::Up,
        "down" => KeyCode::Down,
        "left" => KeyCode::Left,
        "right" => KeyCode::Right,
        "home" => KeyCode::Home,
        "end" => KeyCode::End,
        "pageup" => KeyCode::PageUp,
        "pagedown" => KeyCode::PageDown,
        "insert" => KeyCode::Insert,
        "delete" => KeyCode::Delete,
        "space" => KeyCode::Text(" ".into()),
        name => match function_key(name) {
            Some(number) => KeyCode::F(number),
            None => KeyCode::Text(typed(keystroke)?),
        },
    };
    Some(Key::with(code, modifiers))
}

fn function_key(name: &str) -> Option<u8> {
    let number: u8 = name.strip_prefix('f')?.parse().ok()?;
    (1..=24).contains(&number).then_some(number)
}

fn typed(keystroke: &Keystroke) -> Option<String> {
    let m = &keystroke.modifiers;
    let mut chars = keystroke.key.chars();
    let single = chars.next().filter(|_| chars.next().is_none());
    if (m.control || m.alt)
        && let Some(c) = single
    {
        let c = if m.shift { c.to_ascii_uppercase() } else { c };
        return Some(c.to_string());
    }
    match &keystroke.key_char {
        Some(text) if !text.is_empty() => Some(text.clone()),
        _ => single.map(String::from),
    }
}

/// Whole lines a wheel turn moves, and the pixels left over for the next turn: `pending`
/// pixels so far plus `delta`, `line_height` pixels a line. Positive is back into the
/// scrollback (the wheel turned up).
pub fn wheel_lines(pending: f32, delta: f32, line_height: f32) -> (i32, f32) {
    let total = pending + delta;
    if line_height <= 0. {
        return (0, 0.);
    }
    let lines = (total / line_height).trunc();
    (lines as i32, total - lines * line_height)
}

#[cfg(test)]
mod tests {
    use gpui_kit::{Keystroke, Modifiers};

    use super::{ClipboardKey, clipboard_key, key_of, wheel_lines};
    use crate::emulator::{Key, KeyCode, KeyModifiers, Modes, key_bytes};

    fn keystroke(key: &str, key_char: Option<&str>, modifiers: Modifiers) -> Keystroke {
        Keystroke {
            modifiers,
            key: key.into(),
            key_char: key_char.map(String::from),
        }
    }

    fn sent(key: &str, key_char: Option<&str>, modifiers: Modifiers) -> Option<Vec<u8>> {
        key_bytes(
            &key_of(&keystroke(key, key_char, modifiers))?,
            Modes::default(),
        )
    }

    #[test]
    fn printable_keys_send_what_they_type() {
        assert_eq!(sent("a", Some("a"), Modifiers::none()), Some(b"a".to_vec()));
        assert_eq!(
            sent("a", Some("A"), Modifiers::shift()),
            Some(b"A".to_vec())
        );
        assert_eq!(
            sent("space", Some(" "), Modifiers::none()),
            Some(b" ".to_vec())
        );
        assert_eq!(
            sent("e", Some("é"), Modifiers::none()),
            Some("é".as_bytes().to_vec())
        );
    }

    #[test]
    fn control_and_alt_combine_with_the_keys_own_character() {
        assert_eq!(sent("c", None, Modifiers::control()), Some(vec![0x03]));
        assert_eq!(
            sent("s", Some("ß"), Modifiers::alt()),
            Some(b"\x1bs".to_vec())
        );
        let alt_shift = Modifiers {
            alt: true,
            shift: true,
            ..Modifiers::none()
        };
        assert_eq!(sent("a", Some("A"), alt_shift), Some(b"\x1bA".to_vec()));
    }

    #[test]
    fn named_keys_map_by_name() {
        let key = |name: &str| key_of(&keystroke(name, None, Modifiers::none())).unwrap();
        assert_eq!(key("enter"), Key::new(KeyCode::Enter));
        assert_eq!(key("pagedown"), Key::new(KeyCode::PageDown));
        assert_eq!(key("f5"), Key::new(KeyCode::F(5)));
        let shift_tab = key_of(&keystroke("tab", None, Modifiers::shift())).unwrap();
        assert_eq!(
            shift_tab.modifiers,
            KeyModifiers {
                shift: true,
                ..KeyModifiers::default()
            }
        );
        assert_eq!(key_of(&keystroke("shift", None, Modifiers::shift())), None);
    }

    #[test]
    fn command_keys_send_nothing() {
        assert_eq!(sent("w", None, Modifiers::command()), None);
    }

    #[test]
    fn clipboard_keys_follow_the_platform() {
        let control_shift = Modifiers {
            control: true,
            shift: true,
            ..Modifiers::none()
        };
        let copy = keystroke("c", None, control_shift);
        assert_eq!(clipboard_key(&copy, false), Some(ClipboardKey::Copy));
        assert_eq!(clipboard_key(&copy, true), None);
        let paste = keystroke("v", None, Modifiers::command());
        assert_eq!(clipboard_key(&paste, true), Some(ClipboardKey::Paste));
        assert_eq!(clipboard_key(&paste, false), None);
        let interrupt = keystroke("c", None, Modifiers::control());
        assert_eq!(
            clipboard_key(&interrupt, false),
            None,
            "Control+C is the program's"
        );
    }

    #[test]
    fn wheel_turns_count_whole_lines_and_keep_the_rest() {
        assert_eq!(wheel_lines(0., 40., 16.), (2, 8.));
        assert_eq!(wheel_lines(8., 10., 16.), (1, 2.));
        assert_eq!(wheel_lines(0., -20., 16.), (-1, -4.));
        assert_eq!(wheel_lines(0., 5., 16.), (0, 5.));
    }
}
