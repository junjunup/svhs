//! What each key sends to the program.

use crate::tape::{Key, Mods};

/// `app` is the terminal's application cursor key mode.
pub fn encode(key: &Key, mods: Mods, app: bool) -> Vec<u8> {
    let modifier = 1 + mods.shift as u8 + 2 * mods.alt as u8 + 4 * mods.ctrl as u8;
    let cursor = |c: char| match (modifier, app) {
        (1, true) => format!("\x1bO{c}"),
        (1, false) => format!("\x1b[{c}"),
        (m, _) => format!("\x1b[1;{m}{c}"),
    };
    let tilde = |n: u8| match modifier {
        1 => format!("\x1b[{n}~"),
        m => format!("\x1b[{n};{m}~"),
    };
    let alt = |s: &str| if mods.alt { format!("\x1b{s}") } else { s.to_string() };
    match key {
        Key::Up => cursor('A'),
        Key::Down => cursor('B'),
        Key::Right => cursor('C'),
        Key::Left => cursor('D'),
        Key::Home => cursor('H'),
        Key::End => cursor('F'),
        Key::Insert => tilde(2),
        Key::Delete => tilde(3),
        Key::PageUp => tilde(5),
        Key::PageDown => tilde(6),
        Key::Enter => alt("\r"),
        Key::Escape => alt("\x1b"),
        Key::Tab if mods.shift => "\x1b[Z".into(),
        Key::Tab => alt("\t"),
        Key::Backspace => alt(if mods.ctrl { "\x08" } else { "\x7f" }),
        Key::Space => alt(if mods.ctrl { "\0" } else { " " }),
        Key::Char(c) => {
            let c = if mods.shift { c.to_ascii_uppercase() } else { *c };
            let c = match c.to_ascii_uppercase() {
                '@'..='_' if mods.ctrl => (c.to_ascii_uppercase() as u8 & 0x1f) as char,
                '-' if mods.ctrl => '\x1f',
                '?' if mods.ctrl => '\x7f',
                _ => c,
            };
            alt(&c.to_string())
        }
    }
    .into_bytes()
}

/// Characters inside `Type` that stand for keys, as in VHS.
pub fn typed(c: char) -> Option<Key> {
    Some(match c {
        '\n' | '\r' => Key::Enter,
        '\t' => Key::Tab,
        '\x08' => Key::Backspace,
        '\x1b' => Key::Escape,
        '←' => Key::Left,
        '↑' => Key::Up,
        '→' => Key::Right,
        '↓' => Key::Down,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodings() {
        let none = Mods::default();
        let ctrl = Mods { ctrl: true, ..none };
        let alt = Mods { alt: true, ..none };
        let shift = Mods { shift: true, ..none };
        for (key, mods, app, want) in [
            (Key::Up, none, false, "\x1b[A"),
            (Key::Up, none, true, "\x1bOA"),
            (Key::Left, ctrl, true, "\x1b[1;5D"),
            (Key::Delete, none, false, "\x1b[3~"),
            (Key::Char('C'), ctrl, false, "\x03"),
            (Key::Char('c'), ctrl, false, "\x03"),
            (Key::Char('\\'), ctrl, false, "\x1c"),
            (Key::Char('.'), alt, false, "\x1b."),
            (Key::Tab, shift, false, "\x1b[Z"),
            (Key::Enter, alt, false, "\x1b\r"),
        ] {
            assert_eq!(encode(&key, mods, app), want.as_bytes(), "{key:?} {mods:?}");
        }
    }
}
