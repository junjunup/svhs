//! Terminal state, reduced to what a frame needs.
//!
//! Every distinct row is stored once and frames refer to rows by id, so a long
//! recording costs little more than the text that actually changed.

use avt::{Color, Terminal};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ink {
    /// The theme's foreground or background, depending on where it is used.
    Default,
    Foreground,
    Background,
    Cursor,
    Indexed(u8),
    Rgb(u8, u8, u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Style {
    pub fg: Ink,
    pub bg: Ink,
    pub bold: bool,
    pub faint: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
}

impl Default for Style {
    fn default() -> Self {
        Style {
            fg: Ink::Default,
            bg: Ink::Default,
            bold: false,
            faint: false,
            italic: false,
            underline: false,
            strike: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Cell {
    pub ch: char,
    /// Columns taken: 1 or 2.
    pub width: u8,
    pub style: Style,
}

impl Cell {
    fn is_blank(&self) -> bool {
        self.ch == ' ' && self.style.bg == Ink::Default && !self.style.underline && !self.style.strike
    }
}

pub type Row = Vec<Cell>;
pub type RowId = u32;

#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    /// When the frame appears, in ticks of the recording's frame rate.
    pub at: u64,
    pub rows: Vec<RowId>,
    /// The cursor, when it sits on an empty cell. Over text it is part of the row.
    pub cursor: Option<(usize, usize)>,
}

#[derive(Debug, Default)]
pub struct Rows {
    ids: HashMap<Row, RowId>,
    rows: Vec<Row>,
}

impl Rows {
    pub fn intern(&mut self, row: Row) -> RowId {
        if let Some(&id) = self.ids.get(&row) {
            return id;
        }
        let id = self.rows.len() as RowId;
        self.rows.push(row.clone());
        self.ids.insert(row, id);
        id
    }
    pub fn get(&self, id: RowId) -> &Row {
        &self.rows[id as usize]
    }
}

fn ink(c: Option<Color>) -> Ink {
    match c {
        None => Ink::Default,
        Some(Color::Indexed(i)) => Ink::Indexed(i),
        Some(Color::RGB(c)) => Ink::Rgb(c.r, c.g, c.b),
    }
}

fn style(pen: &avt::Pen) -> Style {
    let (mut fg, mut bg) = (ink(pen.foreground()), ink(pen.background()));
    // Like most terminals, draw bold text in the bright variant of its color.
    if let (true, Ink::Indexed(i @ 0..8)) = (pen.is_bold(), fg) {
        fg = Ink::Indexed(i + 8);
    }
    if pen.is_inverse() {
        let old = fg;
        fg = if bg == Ink::Default { Ink::Background } else { bg };
        bg = if old == Ink::Default { Ink::Foreground } else { old };
    }
    Style {
        fg,
        bg,
        bold: pen.is_bold(),
        faint: pen.is_faint(),
        italic: pen.is_italic(),
        underline: pen.is_underline(),
        strike: pen.is_strikethrough(),
    }
}

/// Reads what the terminal shows, `scrolled` rows up from the bottom.
pub fn capture(term: &Terminal, rows: &mut Rows, at: u64, scrolled: usize) -> Frame {
    let screen = term.screen();
    let height = term.size().1;
    let all: Vec<&avt::Row> = screen.all_rows().collect();
    let top = all.len().saturating_sub(height + scrolled);
    let mut cursor = term.cursor().position().filter(|_| scrolled == 0);
    let mut ids = Vec::with_capacity(height);
    for (y, row) in all[top..].iter().take(height).enumerate() {
        let mut cells: Row = Vec::with_capacity(row.len());
        let mut x = 0;
        for c in row.cells().iter().filter(|c| c.width() > 0) {
            let mut cell = Cell { ch: c.char(), width: c.width(), style: style(c.pen()) };
            let under = cursor.is_some_and(|(cx, cy)| cy == y && cx >= x && cx < x + c.width() as usize);
            if under && !cell.is_blank() {
                cell.style.fg = Ink::Background;
                cell.style.bg = Ink::Cursor;
                cursor = None;
            }
            // Color nobody can see would only make equal rows look different.
            if cell.ch == ' ' && !cell.style.underline && !cell.style.strike {
                cell.style = Style { bg: cell.style.bg, ..Style::default() };
            }
            x += c.width() as usize;
            cells.push(cell);
        }
        while cells.last().is_some_and(Cell::is_blank) {
            cells.pop();
        }
        ids.push(rows.intern(cells));
    }
    Frame { at, rows: ids, cursor }
}

/// The visible text, without trailing blanks.
pub fn text(term: &Terminal) -> Vec<String> {
    let mut out: Vec<String> =
        term.screen().visible_rows().map(|r| r.text().trim_end().to_string()).collect();
    while out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shot(cols: usize, rows: usize, input: &str) -> (Frame, Rows) {
        let mut t = Terminal::with_scrollback(cols, rows, None).unwrap();
        t.feed(input);
        let mut r = Rows::default();
        (capture(&t, &mut r, 0, 0), r)
    }

    #[test]
    fn trailing_blanks_and_equal_rows_collapse() {
        let (f, r) = shot(20, 3, "ab\x1b[31m  \x1b[0m\r\nab\x1b[?25l");
        assert_eq!(f.rows[0], f.rows[1]);
        assert_eq!(r.get(f.rows[0]).len(), 2);
        assert_ne!(f.rows[1], f.rows[2]);
    }

    #[test]
    fn cursor_over_text_is_baked_into_the_row() {
        let (f, r) = shot(10, 1, "abc\x1b[D");
        assert_eq!(f.cursor, None);
        assert_eq!(r.get(f.rows[0])[2].style.bg, Ink::Cursor);
        let (f, _) = shot(10, 1, "abc");
        assert_eq!(f.cursor, Some((3, 0)));
    }

    #[test]
    fn inverse_and_bright_bold() {
        let (f, r) = shot(10, 1, "\x1b[1;31ma\x1b[0;7mb\x1b[?25l");
        let row = r.get(f.rows[0]);
        assert_eq!(row[0].style.fg, Ink::Indexed(9));
        assert_eq!((row[1].style.fg, row[1].style.bg), (Ink::Background, Ink::Foreground));
    }

    #[test]
    fn wide_characters_take_two_columns() {
        let (f, r) = shot(10, 1, "界a\x1b[?25l");
        let row = r.get(f.rows[0]);
        assert_eq!((row[0].ch, row[0].width, row[1].ch), ('界', 2, 'a'));
    }

    #[test]
    fn scrolling_back_shows_history() {
        let mut t = Terminal::with_scrollback(5, 2, None).unwrap();
        t.feed("a\r\nb\r\nc");
        let mut r = Rows::default();
        let f = capture(&t, &mut r, 0, 1);
        assert_eq!(r.get(f.rows[0])[0].ch, 'a');
        assert_eq!(f.cursor, None);
    }
}
