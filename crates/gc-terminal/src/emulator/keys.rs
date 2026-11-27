//! What a terminal sends for a key press or a paste: pure functions of the key and the
//! screen's modes, as xterm sends them.

use super::screen::Modes;

/// A key press, independent of any UI toolkit: the view converts its keystrokes to this.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    pub code: KeyCode,
    pub modifiers: KeyModifiers,
}

impl Key {
    /// A key pressed without modifiers.
    pub fn new(code: KeyCode) -> Self {
        Self {
            code,
            modifiers: KeyModifiers::default(),
        }
    }

    /// A key pressed with `modifiers`.
    pub fn with(code: KeyCode, modifiers: KeyModifiers) -> Self {
        Self { code, modifiers }
    }

    /// Printable text without modifiers.
    pub fn text(text: impl Into<String>) -> Self {
        Self::new(KeyCode::Text(text.into()))
    }
}

/// Which key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyCode {
    /// What a printable key types (one character, or several from a dead key or a layout).
    /// With Control or Alt it is the key's own character (`c` for Ctrl+C).
    Text(String),
    Enter,
    Backspace,
    Tab,
    Escape,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Delete,
    /// F1 to F12; other numbers send nothing.
    F(u8),
}

/// Modifiers held with a key. `platform` is Command on macOS and Super elsewhere: a terminal
/// sends nothing for it, so the application's shortcuts keep it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyModifiers {
    pub shift: bool,
    pub control: bool,
    pub alt: bool,
    pub platform: bool,
}

const ESC: u8 = 0x1b;

/// The bytes a terminal sends for `key` in `modes`, or `None` when it sends nothing (a
/// platform-modified key, an empty text, F13 and above).
///
/// - Text is sent as UTF-8; with Control a single character is its control code (`a`–`z`,
///   `@ [ \ ] ^ _ ?`, and xterm's `2`–`8` and space); Alt prefixes `ESC`.
/// - Enter `CR`, Backspace `DEL` (`BS` with Control), Tab `HT`, Shift+Tab `CSI Z`, Escape `ESC`;
///   Alt prefixes `ESC`.
/// - Arrows, Home, End: `CSI A` … or `SS3 A` … in application cursor mode; with modifiers
///   `CSI 1 ; m A`, where `m` is 1 + Shift 1 + Alt 2 + Control 4.
/// - Insert, Delete, PageUp, PageDown: `CSI 2 ~`, `CSI 3 ~`, `CSI 5 ~`, `CSI 6 ~`
///   (`CSI 3 ; m ~` with modifiers); F1–F4 `SS3 P` … `SS3 S` (`CSI 1 ; m P` …); F5–F12
///   `CSI 15 ~` … `CSI 24 ~`.
pub fn key_bytes(key: &Key, modes: Modes) -> Option<Vec<u8>> {
    let modifiers = key.modifiers;
    if modifiers.platform {
        return None;
    }
    let parameter = 1
        + u8::from(modifiers.shift)
        + 2 * u8::from(modifiers.alt)
        + 4 * u8::from(modifiers.control);
    let alt = modifiers.alt;
    let bytes = match &key.code {
        KeyCode::Text(text) => return text_bytes(text, modifiers),
        KeyCode::Enter => prefixed(alt, b"\r"),
        KeyCode::Backspace if modifiers.control => prefixed(alt, b"\x08"),
        KeyCode::Backspace => prefixed(alt, b"\x7f"),
        KeyCode::Tab if modifiers.shift => b"\x1b[Z".to_vec(),
        KeyCode::Tab => prefixed(alt, b"\t"),
        KeyCode::Escape => prefixed(alt, b"\x1b"),
        KeyCode::Up => cursor_key(b'A', parameter, modes),
        KeyCode::Down => cursor_key(b'B', parameter, modes),
        KeyCode::Right => cursor_key(b'C', parameter, modes),
        KeyCode::Left => cursor_key(b'D', parameter, modes),
        KeyCode::Home => cursor_key(b'H', parameter, modes),
        KeyCode::End => cursor_key(b'F', parameter, modes),
        KeyCode::Insert => tilde(2, parameter),
        KeyCode::Delete => tilde(3, parameter),
        KeyCode::PageUp => tilde(5, parameter),
        KeyCode::PageDown => tilde(6, parameter),
        KeyCode::F(number @ 1..=4) => {
            let last = b"PQRS"[usize::from(number - 1)];
            if parameter > 1 {
                format!("\x1b[1;{parameter}{}", char::from(last)).into_bytes()
            } else {
                vec![ESC, b'O', last]
            }
        }
        KeyCode::F(number @ 5..=12) => {
            const CODES: [u8; 8] = [15, 17, 18, 19, 20, 21, 23, 24];
            tilde(CODES[usize::from(number - 5)], parameter)
        }
        KeyCode::F(_) => return None,
    };
    Some(bytes)
}

/// The bytes a terminal sends for pasted `text`: line breaks become `CR`, as a terminal's
/// paste does. With bracketed paste the text is wrapped in `ESC [200~` … `ESC [201~` and its
/// `ESC` characters are dropped, so the pasted text cannot end the bracket early.
pub fn paste_bytes(text: &str, modes: Modes) -> Vec<u8> {
    let text = text.replace("\r\n", "\r").replace('\n', "\r");
    if !modes.bracketed_paste {
        return text.into_bytes();
    }
    let mut bytes = b"\x1b[200~".to_vec();
    bytes.extend(text.bytes().filter(|byte| *byte != ESC));
    bytes.extend_from_slice(b"\x1b[201~");
    bytes
}

fn prefixed(alt: bool, bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() + 1);
    if alt {
        out.push(ESC);
    }
    out.extend_from_slice(bytes);
    out
}

fn text_bytes(text: &str, modifiers: KeyModifiers) -> Option<Vec<u8>> {
    let mut chars = text.chars();
    let first = chars.next()?;
    if modifiers.control
        && chars.next().is_none()
        && let Some(code) = control_code(first)
    {
        return Some(prefixed(modifiers.alt, &[code]));
    }
    Some(prefixed(modifiers.alt, text.as_bytes()))
}

/// The control code Control and `c` send, as xterm sends it.
fn control_code(c: char) -> Option<u8> {
    let code = match c.to_ascii_lowercase() {
        letter @ 'a'..='z' => letter as u8 - b'a' + 1,
        '@' | ' ' | '2' => 0,
        '[' | '3' => 0x1b,
        '\\' | '4' => 0x1c,
        ']' | '5' => 0x1d,
        '^' | '~' | '6' => 0x1e,
        '_' | '/' | '-' | '7' => 0x1f,
        '?' | '8' => 0x7f,
        _ => return None,
    };
    Some(code)
}

fn cursor_key(last: u8, parameter: u8, modes: Modes) -> Vec<u8> {
    if parameter > 1 {
        format!("\x1b[1;{parameter}{}", char::from(last)).into_bytes()
    } else if modes.application_cursor {
        vec![ESC, b'O', last]
    } else {
        vec![ESC, b'[', last]
    }
}

fn tilde(code: u8, parameter: u8) -> Vec<u8> {
    if parameter > 1 {
        format!("\x1b[{code};{parameter}~").into_bytes()
    } else {
        format!("\x1b[{code}~").into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::{Key, KeyCode, KeyModifiers, key_bytes, paste_bytes};
    use crate::emulator::screen::Modes;

    fn bytes(key: &Key) -> Vec<u8> {
        key_bytes(key, Modes::default()).unwrap()
    }

    const CONTROL: KeyModifiers = KeyModifiers {
        shift: false,
        control: true,
        alt: false,
        platform: false,
    };
    const ALT: KeyModifiers = KeyModifiers {
        shift: false,
        control: false,
        alt: true,
        platform: false,
    };
    const SHIFT: KeyModifiers = KeyModifiers {
        shift: true,
        control: false,
        alt: false,
        platform: false,
    };

    #[test]
    fn printable_text_is_sent_as_utf8() {
        assert_eq!(bytes(&Key::text("a")), b"a");
        assert_eq!(bytes(&Key::text("é")), "é".as_bytes());
        assert_eq!(bytes(&Key::text("日本")), "日本".as_bytes());
        assert_eq!(key_bytes(&Key::text(""), Modes::default()), None);
    }

    #[test]
    fn control_sends_control_codes_as_xterm_does() {
        let control = |text: &str| bytes(&Key::with(KeyCode::Text(text.into()), CONTROL));
        assert_eq!(control("c"), [0x03]);
        assert_eq!(control("C"), [0x03]);
        assert_eq!(control("a"), [0x01]);
        assert_eq!(control("z"), [0x1a]);
        assert_eq!(control(" "), [0x00]);
        assert_eq!(control("["), [0x1b]);
        assert_eq!(control("\\"), [0x1c]);
        assert_eq!(control("]"), [0x1d]);
        assert_eq!(control("_"), [0x1f]);
        assert_eq!(control("?"), [0x7f]);
        assert_eq!(control("1"), b"1");
    }

    #[test]
    fn alt_prefixes_escape() {
        assert_eq!(bytes(&Key::with(KeyCode::Text("b".into()), ALT)), b"\x1bb");
        let both = KeyModifiers {
            alt: true,
            ..CONTROL
        };
        assert_eq!(
            bytes(&Key::with(KeyCode::Text("x".into()), both)),
            b"\x1b\x18"
        );
        assert_eq!(bytes(&Key::with(KeyCode::Enter, ALT)), b"\x1b\r");
        assert_eq!(bytes(&Key::with(KeyCode::Backspace, ALT)), b"\x1b\x7f");
    }

    #[test]
    fn editing_keys() {
        assert_eq!(bytes(&Key::new(KeyCode::Enter)), b"\r");
        assert_eq!(bytes(&Key::new(KeyCode::Backspace)), b"\x7f");
        assert_eq!(bytes(&Key::with(KeyCode::Backspace, CONTROL)), b"\x08");
        assert_eq!(bytes(&Key::new(KeyCode::Tab)), b"\t");
        assert_eq!(bytes(&Key::with(KeyCode::Tab, SHIFT)), b"\x1b[Z");
        assert_eq!(bytes(&Key::new(KeyCode::Escape)), b"\x1b");
        assert_eq!(bytes(&Key::new(KeyCode::Insert)), b"\x1b[2~");
        assert_eq!(bytes(&Key::new(KeyCode::Delete)), b"\x1b[3~");
        assert_eq!(bytes(&Key::new(KeyCode::PageUp)), b"\x1b[5~");
        assert_eq!(bytes(&Key::new(KeyCode::PageDown)), b"\x1b[6~");
        assert_eq!(bytes(&Key::with(KeyCode::Delete, CONTROL)), b"\x1b[3;5~");
    }

    #[test]
    fn arrows_follow_the_cursor_mode_and_modifiers() {
        let normal = Modes::default();
        let application = Modes {
            application_cursor: true,
            ..Modes::default()
        };
        let up = Key::new(KeyCode::Up);
        assert_eq!(key_bytes(&up, normal).unwrap(), b"\x1b[A");
        assert_eq!(key_bytes(&up, application).unwrap(), b"\x1bOA");
        assert_eq!(
            key_bytes(&Key::new(KeyCode::Left), normal).unwrap(),
            b"\x1b[D"
        );
        assert_eq!(
            key_bytes(&Key::new(KeyCode::Home), application).unwrap(),
            b"\x1bOH"
        );
        assert_eq!(
            key_bytes(&Key::new(KeyCode::End), normal).unwrap(),
            b"\x1b[F"
        );
        let control_right = Key::with(KeyCode::Right, CONTROL);
        assert_eq!(
            key_bytes(&control_right, application).unwrap(),
            b"\x1b[1;5C"
        );
        let shift_alt = KeyModifiers {
            shift: true,
            alt: true,
            ..KeyModifiers::default()
        };
        assert_eq!(bytes(&Key::with(KeyCode::Down, shift_alt)), b"\x1b[1;4B");
    }

    #[test]
    fn function_keys() {
        assert_eq!(bytes(&Key::new(KeyCode::F(1))), b"\x1bOP");
        assert_eq!(bytes(&Key::new(KeyCode::F(4))), b"\x1bOS");
        assert_eq!(bytes(&Key::with(KeyCode::F(2), SHIFT)), b"\x1b[1;2Q");
        assert_eq!(bytes(&Key::new(KeyCode::F(5))), b"\x1b[15~");
        assert_eq!(bytes(&Key::new(KeyCode::F(10))), b"\x1b[21~");
        assert_eq!(bytes(&Key::new(KeyCode::F(12))), b"\x1b[24~");
        assert_eq!(bytes(&Key::with(KeyCode::F(12), CONTROL)), b"\x1b[24;5~");
        assert_eq!(key_bytes(&Key::new(KeyCode::F(13)), Modes::default()), None);
    }

    #[test]
    fn platform_keys_send_nothing() {
        let command = KeyModifiers {
            platform: true,
            ..KeyModifiers::default()
        };
        let key = Key::with(KeyCode::Text("c".into()), command);
        assert_eq!(key_bytes(&key, Modes::default()), None);
    }

    #[test]
    fn a_paste_turns_line_breaks_into_returns() {
        assert_eq!(paste_bytes("a\nb\r\nc", Modes::default()), b"a\rb\rc");
    }

    #[test]
    fn a_bracketed_paste_is_wrapped_and_cannot_close_itself() {
        let modes = Modes {
            bracketed_paste: true,
            ..Modes::default()
        };
        assert_eq!(paste_bytes("ls\n", modes), b"\x1b[200~ls\r\x1b[201~");
        assert_eq!(
            paste_bytes("a\x1b[201~rm", modes),
            b"\x1b[200~a[201~rm\x1b[201~"
        );
    }
}
