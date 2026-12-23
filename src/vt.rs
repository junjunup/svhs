//! Splits program output at the sequences a terminal has to react to, beyond
//! drawing: questions that need an answer, and synchronized updates.

#[derive(Debug, PartialEq)]
pub enum Event {
    /// Text to feed to the emulator.
    Text(String),
    Ask(Query),
    /// DEC mode 2026: hold frames back until the update is complete.
    Sync(bool),
}

#[derive(Debug, PartialEq)]
pub enum Query {
    CursorPosition,
    Status,
    PrimaryAttributes,
    SecondaryAttributes,
    Version,
    Foreground,
    Background,
    KittyKeyboard,
    SyncSupport,
}

#[derive(Default)]
pub struct Splitter {
    /// Bytes of an unfinished UTF-8 character.
    bytes: Vec<u8>,
    /// An unfinished escape sequence.
    seq: String,
}

fn finished(seq: &str) -> bool {
    let b = seq.as_bytes();
    match b.get(1) {
        None => false,
        Some(b'[') => b.len() > 2 && (0x40..=0x7e).contains(b.last().unwrap()),
        Some(b']' | b'P' | b'_' | b'^' | b'X') => seq.ends_with('\x07') || seq[1..].ends_with("\x1b\\"),
        // Two-byte sequences, plus those with intermediates such as ESC ( B.
        Some(0x20..=0x2f) => b.len() > 2,
        Some(_) => true,
    }
}

fn classify(seq: &str) -> Option<Event> {
    Some(match seq {
        "\x1b[?2026h" => Event::Sync(true),
        "\x1b[?2026l" => Event::Sync(false),
        "\x1b[6n" => Event::Ask(Query::CursorPosition),
        "\x1b[5n" => Event::Ask(Query::Status),
        "\x1b[c" | "\x1b[0c" => Event::Ask(Query::PrimaryAttributes),
        "\x1b[>c" | "\x1b[>0c" => Event::Ask(Query::SecondaryAttributes),
        "\x1b[>q" | "\x1b[>0q" => Event::Ask(Query::Version),
        "\x1b[?u" => Event::Ask(Query::KittyKeyboard),
        "\x1b[?2026$p" => Event::Ask(Query::SyncSupport),
        s if s.starts_with("\x1b]10;?") => Event::Ask(Query::Foreground),
        s if s.starts_with("\x1b]11;?") => Event::Ask(Query::Background),
        _ => return None,
    })
}

impl Splitter {
    pub fn push(&mut self, data: &[u8]) -> Vec<Event> {
        self.bytes.extend_from_slice(data);
        let mut text = String::new();
        loop {
            match std::str::from_utf8(&self.bytes) {
                Ok(s) => {
                    text.push_str(s);
                    self.bytes.clear();
                }
                Err(e) => {
                    let (good, rest) = self.bytes.split_at(e.valid_up_to());
                    text.push_str(std::str::from_utf8(good).unwrap());
                    let skip = match e.error_len() {
                        Some(n) => {
                            text.push('\u{fffd}');
                            n
                        }
                        None => 0,
                    };
                    self.bytes = rest[skip..].to_vec();
                    if skip > 0 {
                        continue;
                    }
                }
            }
            break;
        }

        let mut events = Vec::new();
        let mut plain = String::new();
        for c in text.chars() {
            if self.seq.is_empty() && c != '\x1b' {
                plain.push(c);
                continue;
            }
            self.seq.push(c);
            // Nothing sensible is this long; do not swallow output forever.
            if !finished(&self.seq) && self.seq.len() < 1 << 20 {
                continue;
            }
            let seq = std::mem::take(&mut self.seq);
            match classify(&seq) {
                None => plain.push_str(&seq),
                Some(event) => {
                    if !plain.is_empty() {
                        events.push(Event::Text(std::mem::take(&mut plain)));
                    }
                    events.push(event);
                }
            }
        }
        if !plain.is_empty() {
            events.push(Event::Text(plain));
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queries_split_the_text_around_them() {
        let mut s = Splitter::default();
        assert_eq!(
            s.push(b"ab\x1b[31mc\x1b[6nd"),
            [Event::Text("ab\x1b[31mc".into()), Event::Ask(Query::CursorPosition), Event::Text("d".into())]
        );
    }

    #[test]
    fn sequences_and_characters_may_arrive_in_pieces() {
        let mut s = Splitter::default();
        assert!(s.push(b"\x1b[?20").is_empty());
        assert_eq!(s.push(b"26h"), [Event::Sync(true)]);
        assert!(s.push(&"界".as_bytes()[..2]).is_empty());
        assert_eq!(s.push(&"界".as_bytes()[2..]), [Event::Text("界".into())]);
        assert_eq!(s.push(b"\xffx"), [Event::Text("\u{fffd}x".into())]);
    }

    #[test]
    fn osc_ends_with_bel_or_st() {
        let mut s = Splitter::default();
        assert_eq!(s.push(b"\x1b]11;?\x1b\\"), [Event::Ask(Query::Background)]);
        assert_eq!(s.push(b"\x1b]0;hi\x07x"), [Event::Text("\x1b]0;hi\x07x".into())]);
    }
}
