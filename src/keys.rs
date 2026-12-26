//! Terjemahkan tombol menjadi kode yang dibaca program konsol.

use eframe::egui::{Key, Modifiers};

/// Kode untuk tombol yang tidak menghasilkan huruf. `None` jika tidak ada.
pub fn encode(key: Key, m: Modifiers) -> Option<String> {
    let modifier = 1 + m.shift as u8 + 2 * m.alt as u8 + 4 * m.ctrl as u8;
    let arrow = |c: char| {
        if modifier == 1 { format!("\x1b[{c}") } else { format!("\x1b[1;{modifier}{c}") }
    };
    let tilde = |n: u8| {
        if modifier == 1 { format!("\x1b[{n}~") } else { format!("\x1b[{n};{modifier}~") }
    };
    let function = |c: char| {
        if modifier == 1 { format!("\x1bO{c}") } else { format!("\x1b[1;{modifier}{c}") }
    };
    Some(match key {
        Key::Enter => "\r".into(),
        Key::Backspace if m.ctrl => "\x08".into(),
        Key::Backspace => "\x7f".into(),
        Key::Tab if m.shift => "\x1b[Z".into(),
        Key::Tab => "\t".into(),
        Key::Escape => "\x1b".into(),
        Key::ArrowUp => arrow('A'),
        Key::ArrowDown => arrow('B'),
        Key::ArrowRight => arrow('C'),
        Key::ArrowLeft => arrow('D'),
        Key::Home => arrow('H'),
        Key::End => arrow('F'),
        Key::Insert => tilde(2),
        Key::Delete => tilde(3),
        Key::PageUp => tilde(5),
        Key::PageDown => tilde(6),
        Key::F1 => function('P'),
        Key::F2 => function('Q'),
        Key::F3 => function('R'),
        Key::F4 => function('S'),
        Key::F5 => tilde(15),
        Key::F6 => tilde(17),
        Key::F7 => tilde(18),
        Key::F8 => tilde(19),
        Key::F9 => tilde(20),
        Key::F10 => tilde(21),
        Key::F11 => tilde(23),
        Key::F12 => tilde(24),
        _ if m.ctrl && !m.alt => {
            let c = match key {
                Key::Space => 0,
                Key::OpenBracket => 0x1b,
                Key::Backslash => 0x1c,
                Key::CloseBracket => 0x1d,
                _ => match key.name().as_bytes() {
                    [c @ b'A'..=b'Z'] => c - b'A' + 1,
                    _ => return None,
                },
            };
            (c as char).to_string()
        }
        _ if m.alt && !m.ctrl => match key.name().as_bytes() {
            [c @ b'A'..=b'Z'] if m.shift => format!("\x1b{}", *c as char),
            [c @ (b'A'..=b'Z' | b'0'..=b'9')] => format!("\x1b{}", c.to_ascii_lowercase() as char),
            _ => return None,
        },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kode_tombol() {
        let ctrl = Modifiers { ctrl: true, command: true, ..Default::default() };
        assert_eq!(encode(Key::ArrowUp, Modifiers::NONE).as_deref(), Some("\x1b[A"));
        assert_eq!(encode(Key::ArrowLeft, ctrl).as_deref(), Some("\x1b[1;5D"));
        assert_eq!(encode(Key::Z, ctrl).as_deref(), Some("\x1a"));
        assert_eq!(encode(Key::A, Modifiers::NONE), None);
    }
}
